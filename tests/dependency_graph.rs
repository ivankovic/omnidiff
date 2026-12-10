/*  This file is part of the OmniDiff code diffing tool.
 *
 *  Copyright (C) 2026 Marko Ivankovic
 *
 *  This program is free software: you can redistribute it and/or modify
 *  it under the terms of the GNU Affero General Public License as published
 *  by the Free Software Foundation, version 3 of the License.
 *
 *  This program is distributed in the hope that it will be useful,
 *  but WITHOUT ANY WARRANTY; without even the implied warranty of
 *  MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
 *  GNU Affero General Public License for more details.
 *
 *  You should have received a copy of the GNU Affero General Public License
 *  along with this program. If not, see <https://www.gnu.org/licenses/>.
 */

//! The lock file carries no crate that probes for a system C library (issue #136).
//!
//! The Nix package vendors straight from `Cargo.lock`, and its build sandbox supplies a C
//! compiler but no pkg-config and no system libraries. A crate like `onig_sys`, which compiles
//! oniguruma from source and needs its headers and `.pc` file, therefore fails the Linux build
//! there while aarch64-darwin finds the headers on its own - exactly what happened when syntect
//! was declared with its default features (`default-onig`) alongside `default-fancy`.
//!
//! The dependency policy (see the comments in Cargo.toml) is pure Rust or bundled C only. Crates
//! that compile C with `cc` alone - the tree-sitter grammars, libsqlite3-sys with `bundled` -
//! are fine, because a Rust toolchain always brings a C compiler. This test fails if a crate
//! whose build script needs pkg-config and a system library ever enters the lock file again.

use std::fs;
use std::path::Path;

/// Crates whose build scripts probe for a system library and fail the build without it.
/// Bundled-C crates (libsqlite3-sys and friends) are deliberately absent from this list.
const SYSTEM_C_LIB_CRATES: &[&str] = &[
    "onig_sys",    // oniguruma; the crate that broke the Nix build (#136)
    "openssl-sys", // system OpenSSL
    "libssh2-sys", // system libssh2
    "libgit2-sys", // system libgit2
    "libz-sys",    // system zlib rather than the bundled/miniz path
    "zstd-sys",    // system zstd
    "bzip2-sys",   // system bzip2 rather than libbz2-rs
];

#[test]
fn lock_file_has_no_system_c_library_crates() {
    let lock = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.lock");
    let contents = fs::read_to_string(&lock).unwrap();

    let banned: Vec<&str> = SYSTEM_C_LIB_CRATES
        .iter()
        .copied()
        .filter(|name| {
            contents
                .lines()
                .any(|line| line == format!("name = \"{name}\""))
        })
        .collect();

    assert!(
        banned.is_empty(),
        "Cargo.lock contains crates that need a system C library and pkg-config, which the Nix \
         build sandbox does not provide (issue #136): {banned:?}. Use the dependency's `bundled` \
         feature or drop it - see the dependency comments in Cargo.toml."
    );
}
