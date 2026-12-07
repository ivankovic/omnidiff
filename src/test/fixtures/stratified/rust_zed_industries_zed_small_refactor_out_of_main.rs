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
use anyhow::Result;

use crate::test;
use crate::test::helper::human_mapping::assert_matches_human_painting_within_limit;
use crate::test::helper::human_mapping::invariants::assert_ground_truth_invariants;

#[test]
fn mapping() -> Result<()> {
    // Recorded as found, not examined.
    test::helper::human_mapping::assert_matches_human_mapping_within_limit(
        "rust-zed-industries-zed-small-refactor-out-of-main",
        18,
        12,
    )
}

#[test]
fn painting() -> Result<()> {
    // 16.58 -> 23.57: the human maps `fn main` to the renamed `fn run_example` and paints its body,
    // which kept every row, moved; `later_rows_read_the_same` leaves a body that kept its rows and
    // its parent unpainted.
    assert_matches_human_painting_within_limit(
        "rust-zed-industries-zed-small-refactor-out-of-main",
        23.57,
    )
}

#[test]
fn invariants() -> Result<()> {
    assert_ground_truth_invariants("rust-zed-industries-zed-small-refactor-out-of-main")
}
