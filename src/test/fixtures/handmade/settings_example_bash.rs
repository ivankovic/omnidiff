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
use crate::test::helper::human_mapping::invariants::assert_ground_truth_invariants_with_known_violations;

#[test]
fn mapping() -> Result<()> {
    // Recorded as found, not examined.
    test::helper::human_mapping::assert_matches_human_mapping_within_limit(
        "settings-example-bash",
        2,
        0,
    )
}

#[test]
fn painting() -> Result<()> {
    assert_matches_human_painting_within_limit("settings-example-bash", 9.88)
}

#[test]
fn invariants() -> Result<()> {
    // Invariant 5: before row 12 (`    count "$2"` deleted, indent 4 -> 2) leaves cols 2..4
    // unpainted between the painted indent (0..2) and the painted `count` (4..9). Invariant 30
    // demands exactly that split at a row start (changed indent painted from column 0,
    // unchanged indent unpainted), so the two rules conflict on a re-indented deleted first
    // token; the painting follows 30.
    assert_ground_truth_invariants_with_known_violations("settings-example-bash", 1)
}
