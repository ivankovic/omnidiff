#!/usr/bin/env python3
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

"""Renders packaging/rpm/omnidiff.spec.in into a spec rpmbuild can build.

The only placeholder is {{VERSION}}, filled from Cargo.toml - the same source of truth
`make deploy-github` tags and release.yml builds - so the spec never carries a version number
that can go stale against it, unlike the AUR, Gentoo and Nix recipes that repeat the number by
hand (see scripts/check_version_sync.py, which therefore does not need to know about this one).
scripts/build_rpm.sh runs this before rpmbuild, in the EL 10 container and locally alike.

A pre-release version (`0.9.0-rc1`, what `make deploy-github` tags for a dry run of the release
workflow) cannot go into `Version:` as is: rpm refuses a `-` there, since it separates Version
from Release in a package's name. Its hyphen becomes `~`, which rpm sorts *before* the bare
version (`0.9.0~rc1` < `0.9.0`), the same order SemVer gives - and what cargo-deb does for the
.deb.

Usage:  python3 scripts/render_rpm_spec.py --out target/rpm/omnidiff.spec
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
TEMPLATE = REPO_ROOT / "packaging" / "rpm" / "omnidiff.spec.in"
CARGO_TOML = REPO_ROOT / "Cargo.toml"

PLACEHOLDER = re.compile(r"\{\{VERSION\}\}")
LEFTOVER = re.compile(r"\{\{[^}]*\}\}")


def cargo_version() -> str:
    """The `[package]` version: the first `version = "..."` line, as check_version_sync.py reads it."""
    match = re.search(r'^version = "([^"]+)"', CARGO_TOML.read_text(), re.MULTILINE)
    if match is None:
        sys.exit("render_rpm_spec: could not find version in Cargo.toml")
    return match.group(1)


def rpm_version(version: str) -> str:
    """Cargo's SemVer version as an rpm `Version:`. The `-` that opens a pre-release becomes
    `~`, and any later one (`1.0.0-alpha-1`) `.`; SemVer build metadata (`+...`), which carries no
    order and would only confuse rpm's, is refused."""
    if "+" in version:
        sys.exit(f"render_rpm_spec: build metadata in {version!r} has no rpm equivalent")
    return version.replace("-", "~", 1).replace("-", ".")


def render(template: str, version: str) -> str:
    """The spec with {{VERSION}} filled; refuses to leave any other placeholder behind."""
    spec = PLACEHOLDER.sub(rpm_version(version), template)
    leftover = LEFTOVER.search(spec)
    if leftover is not None:
        sys.exit(f"render_rpm_spec: unreplaced placeholder {leftover.group(0)} in the spec")
    return spec


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()

    version = cargo_version()
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(render(TEMPLATE.read_text(), version))
    print(f"wrote {args.out} for omnidiff {version}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
