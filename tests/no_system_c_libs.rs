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

//! The built binary links no system C library (issue #136).
//!
//! Companion to `dependency_graph.rs`: that test guards the lock file, this one guards what the
//! linker actually did. `ldd` on the real binary must resolve every dependency and must not name
//! a library like libonig that exists only where oniguruma is installed - the packaged binary has
//! to run on a machine that has never heard of it. Linux only: macOS has no `ldd`.
#![cfg(target_os = "linux")]

use std::process::Command;

/// Shared-library stems that must never appear among the binary's dynamic dependencies.
const SYSTEM_C_LIBS: &[&str] = &[
    "libonig",
    "libssl",
    "libcrypto",
    "libssh2",
    "libgit2",
    "libz",
    "libzstd",
    "libbz2",
];

#[test]
fn binary_links_no_system_c_libraries() {
    let binary = env!("CARGO_BIN_EXE_omnidiff");
    let output = match Command::new("ldd").arg(binary).output() {
        Ok(output) => output,
        // No ldd on this Linux (a minimal shell): the lock-file guard in dependency_graph.rs
        // still applies.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
        Err(e) => panic!("ldd {binary}: {e}"),
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if stdout.contains("not a dynamic executable")
        || stdout.contains("statically linked")
        || stderr.contains("not a dynamic executable")
        || stderr.contains("statically linked")
    {
        return; // no dynamic dependencies at all
    }
    // Any other failure leaves stdout empty, and an empty listing would pass every check below.
    assert!(
        output.status.success(),
        "ldd {binary} failed ({}):\nstdout: {stdout}\nstderr: {stderr}",
        output.status
    );

    assert!(
        !stdout.contains("not found"),
        "ldd {binary} leaves libraries unresolved:\n{stdout}"
    );

    let banned: Vec<&str> = SYSTEM_C_LIBS
        .iter()
        .copied()
        .filter(|stem| {
            let prefix = format!("{stem}.so");
            stdout
                .lines()
                .filter_map(|line| line.split_whitespace().next())
                .any(|lib| lib.starts_with(&prefix))
        })
        .collect();

    assert!(
        banned.is_empty(),
        "{binary} links system C libraries {banned:?}, which a machine without them cannot run \
         (issue #136). Link them statically or drop the dependency."
    );
}
