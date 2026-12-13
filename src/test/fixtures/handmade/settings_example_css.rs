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
    // The human mapping records five changed values `identical` (`16px` -> `24px`, `6px` -> `12px`,
    // `#444` -> `#333`, `2px` -> `4px`, `8px` -> `12px`) and their `color_value`'s declaration;
    // omnidiff's `MatchButNotIdentical` is right there.
    test::helper::human_mapping::assert_matches_human_mapping_within_limit(
        "settings-example-css",
        6,
        5,
    )
}

#[test]
fn painting() -> Result<()> {
    assert_matches_human_painting_within_limit("settings-example-css", 16.23)
}

#[test]
fn invariants() -> Result<()> {
    assert_ground_truth_invariants("settings-example-css")
}
