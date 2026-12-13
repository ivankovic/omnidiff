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
    // `[` -> `[[` and `]` -> `]]` of a test command are left deleted and inserted (2 visible); two
    // `command`s pair across a new command substitution (2 invisible).
    test::helper::human_mapping::assert_matches_human_mapping_within_limit(
        "settings-example-bash",
        4,
        2,
    )
}

#[test]
fn painting() -> Result<()> {
    assert_matches_human_painting_within_limit("settings-example-bash", 9.01)
}

#[test]
fn invariants() -> Result<()> {
    // Invariant 30: before row 12 (`    count "$2"` deleted, indent 4 -> 2) paints all 4 indent
    // bytes delete; only the 2 changed bytes (cols 0..2) should be painted at a row start.
    // Recorded as found in the human painting; the mapping is the user's and is not edited here.
    assert_ground_truth_invariants_with_known_violations("settings-example-bash", 1)
}
