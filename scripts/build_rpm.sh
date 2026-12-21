#!/usr/bin/env bash
#
#  This file is part of the OmniDiff code diffing tool.
#
#  Copyright (C) 2026 Marko Ivankovic
#
#  This program is free software: you can redistribute it and/or modify
#  it under the terms of the GNU Affero General Public License as published
#  by the Free Software Foundation, version 3 of the License.
#
#  This program is distributed in the hope that it will be useful,
#  but WITHOUT ANY WARRANTY; without even the implied warranty of
#  MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
#  GNU Affero General Public License for more details.
#
#  You should have received a copy of the GNU Affero General Public License
#  along with this program.  If not, see <https://www.gnu.org/licenses/>.

# Builds the EL 10 RPM (RHEL 10 / Rocky Linux 10 / AlmaLinux 10) and verifies it end to end.
#
# This script runs INSIDE a Rocky Linux 10 container: release.yml's rpm job sets
# `container: docker.io/rockylinux:10`, and `make rpm` runs the same command under podman
# locally. The container is the point, not a convenience: rpmbuild stamps its automatic
# Requires off the linked ELF, so a binary linked on EL 10 gets a floor of EL 10's own glibc
# (2.39), while one linked on a newer-glibc host would demand a glibc no EL 10 machine has.
# The verify step below fails the build when any required GLIBC symbol version is newer than
# 2.39, so running this script outside the container fails loudly instead of shipping a
# package that will not install.
#
# Steps: install the toolset (dnf), install Rust when cargo is missing or update the one a
# previous local run installed (the local path; CI installs it with dtolnay/rust-toolchain
# first), `cargo build --release --locked`, generate the man page and completions from the
# built binary, render the spec from Cargo.toml's version, rpmbuild, then verify: package
# contents, architecture, Requires (glibc floor), and a real `dnf install` + run of the
# installed binary.
#
# Environment:
#   ARCH              architecture for rpmbuild --target (default: uname -m)
#   CARGO_TARGET_DIR  cargo's target dir (default: <repo>/target; `make rpm` points it into
#                     its persistent container volume so host and container artifacts never
#                     share a target dir)
#
# The finished package lands in <repo>/target/rpm-dist/, which release.yml uploads.

set -euo pipefail

export PATH="$HOME/.cargo/bin:$PATH"

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

ARCH="${ARCH:-$(uname -m)}"
TARGET_DIR="${CARGO_TARGET_DIR:-$REPO_ROOT/target}"
DIST_DIR="$TARGET_DIR/dist"
RPM_TOP="$TARGET_DIR/rpm/topdir"
OUT_DIR="$REPO_ROOT/target/rpm-dist"
RPM_PATH=""

# EL 10's glibc; the package must not require a newer symbol version than this.
EL10_GLIBC="2.39"

log() { printf '==> %s\n' "$*"; }
fail() { printf 'error: %s\n' "$*" >&2; exit 1; }

install_deps() {
    log "installing the build toolset"
    local mgr
    if command -v dnf >/dev/null 2>&1; then
        mgr=dnf
    elif command -v microdnf >/dev/null 2>&1; then
        mgr=microdnf
    else
        fail "neither dnf nor microdnf found - run inside a Rocky Linux 10 (or similar) container"
    fi
    # curl, tar and python3 ship in the rockylinux:10 image but are listed so the script also
    # works on leaner EL 10 images. redhat-rpm-config provides the %{dist} macro (.el10) and
    # the standard buildroot policies (man-page compression). git is for actions/checkout in
    # CI, which installs it before the checkout; harmless here.
    "$mgr" install -y gcc glibc-devel make curl tar gzip git python3 rpm-build redhat-rpm-config
}

install_rust() {
    if command -v cargo >/dev/null 2>&1; then
        # A toolchain this script installed earlier persists in `make rpm`'s volume and would
        # otherwise stay at whatever stable was on the first run, until Cargo.toml's
        # rust-version passes it. CI's toolchain is fresh from dtolnay/rust-toolchain each run.
        if [ -z "${CI:-}" ] && command -v rustup >/dev/null 2>&1; then
            log "updating the persisted Rust toolchain (stable)"
            rustup update stable --no-self-update
        fi
        return
    fi
    # The local path (`make rpm`): CI installs Rust with dtolnay/rust-toolchain before this
    # script runs, so this only fires outside CI. The toolchain lands in $HOME, which
    # `make rpm` persists in a podman volume between runs.
    log "installing Rust (stable, minimal profile) via rustup"
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
        | sh -s -- -y --profile minimal --default-toolchain stable
    export PATH="$HOME/.cargo/bin:$PATH"
}

build() {
    log "cargo build --release --locked --bin omnidiff"
    cargo build --release --locked --bin omnidiff

    # The man page and completions are generated, never hand-written: they come from running
    # the binary this package ships, so they track the real flag list (same as the deb job).
    log "generating the man page and completions"
    mkdir -p "$DIST_DIR"
    "$TARGET_DIR/release/omnidiff" util man >"$DIST_DIR/omnidiff.1"
    "$TARGET_DIR/release/omnidiff" util completions bash >"$DIST_DIR/omnidiff.bash"
    "$TARGET_DIR/release/omnidiff" util completions zsh >"$DIST_DIR/_omnidiff"
    "$TARGET_DIR/release/omnidiff" util completions fish >"$DIST_DIR/omnidiff.fish"
}

package() {
    # A fresh topdir each run: under `make rpm` it lives in the persistent volume, where the
    # previous version's package (or a killed run's partial one) would otherwise sit next to
    # this one and fail the exactly-one check below.
    log "rendering the spec (version from Cargo.toml)"
    rm -rf "$RPM_TOP"
    mkdir -p "$RPM_TOP"/{BUILD,RPMS,SOURCES,SPECS,SRPMS}
    python3 scripts/render_rpm_spec.py --out "$RPM_TOP/SPECS/omnidiff.spec"

    log "rpmbuild --target=$ARCH"
    rpmbuild -bb "$RPM_TOP/SPECS/omnidiff.spec" \
        --target="$ARCH" \
        --define "_topdir $RPM_TOP" \
        --define "omnidiff_srcdir $REPO_ROOT" \
        --define "omnidiff_target_dir $TARGET_DIR"

    # nullglob, so that no package at all counts as 0 rather than as the unmatched pattern.
    local rpms
    shopt -s nullglob
    rpms=("$RPM_TOP/RPMS/$ARCH/"*.rpm)
    shopt -u nullglob
    [ "${#rpms[@]}" -eq 1 ] \
        || fail "expected exactly one rpm in $RPM_TOP/RPMS/$ARCH, found ${#rpms[@]}"
    mkdir -p "$OUT_DIR"
    cp "${rpms[0]}" "$OUT_DIR/"
    RPM_PATH="$OUT_DIR/$(basename "${rpms[0]}")"
    log "wrote $RPM_PATH"
}

verify() {
    log "verifying $RPM_PATH"

    local contents
    contents="$(rpm -qpl "$RPM_PATH")"
    printf '%s\n' "$contents"
    local path
    for path in /usr/bin/omnidiff \
        /usr/share/bash-completion/completions/omnidiff \
        /usr/share/zsh/site-functions/_omnidiff \
        /usr/share/fish/vendor_completions.d/omnidiff.fish \
        /usr/share/licenses/omnidiff/LICENSE \
        /usr/share/licenses/omnidiff/THIRD-PARTY-NOTICES.md; do
        grep -qx "$path" <<<"$contents" || fail "missing $path in the package"
    done
    grep -qE '/usr/share/man/man1/omnidiff\.1(\.gz)?$' <<<"$contents" \
        || fail "missing the man page in the package"
    grep -qx /usr/share/doc/omnidiff/README.md <<<"$contents" \
        || fail "missing the README in the package"

    local got_arch
    got_arch="$(rpm -qp --qf '%{ARCH}' "$RPM_PATH")"
    [ "$got_arch" = "$ARCH" ] \
        || fail "package declares arch $got_arch, expected $ARCH"

    local requires
    requires="$(rpm -qp --requires "$RPM_PATH")"
    log "requires:"
    printf '%s\n' "$requires"
    grep -q 'libc\.so\.6' <<<"$requires" \
        || fail "no libc requirement - automatic Requires did not run"

    # The floor this package stamps must be installable on EL 10: no required GLIBC symbol
    # version newer than EL 10's own glibc. Building outside the EL 10 container (on a
    # newer-glibc host) trips this on purpose.
    local newest floor
    newest="$(grep -oE 'GLIBC_[0-9.]+' <<<"$requires" | sed 's/^GLIBC_//' | sort -V | tail -n 1)"
    [ -n "$newest" ] \
        || fail "no GLIBC symbol versions in Requires - automatic Requires did not run"
    floor="$(printf '%s\n' "$EL10_GLIBC" "$newest" | sort -V | tail -n 1)"
    [ "$floor" = "$EL10_GLIBC" ] \
        || fail "requires GLIBC_$newest, newer than EL 10's glibc $EL10_GLIBC - build inside the EL 10 container (make rpm)"

    # A real install on EL 10: dnf resolving the package proves its Requires are satisfiable
    # there, and running the installed binary proves the package is complete.
    log "installing the package with dnf and running the installed binary"
    dnf install -y "$RPM_PATH"
    command -v omnidiff >/dev/null 2>&1 || fail "omnidiff not on PATH after install"
    omnidiff --version
    local before after
    before="$(mktemp)"
    after="$(mktemp)"
    printf 'one\ntwo\n' >"$before"
    printf 'one\nthree\n' >"$after"
    omnidiff --headless "$before" "$after" | grep -q 'three' \
        || fail "the installed binary produced no diff for a known change"
    rm -f "$before" "$after"
    log "verify passed"
}

install_deps
install_rust
build
package
verify
