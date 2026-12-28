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
use crate::test;
use crate::test::helper::human_mapping::assert_matches_human_painting_within_limit;
use crate::test::helper::human_mapping::invariants::assert_ground_truth_invariants_with_known_violations;
use anyhow::Result;

#[test]
fn mapping() -> Result<()> {
    // Re-clamped after the ground truth was re-mapped in ea0d87d5: 145/87 -> 147/89.
    test::helper::human_mapping::assert_matches_human_mapping_within_limit(
        "cpp-ladybird-refactor-variables-if-changes",
        141,
        89,
    )
}

#[test]
fn invariants() -> Result<()> {
    // Invariant 25, twice (both presets): the deleted `auto active_view_box = ...;` declaration
    // on before row 207 starts delete, but its `;` moves on with the init value into the new
    // `active_view_box = ...;` assignment on after row 209.
    assert_ground_truth_invariants_with_known_violations(
        "cpp-ladybird-refactor-variables-if-changes",
        2,
    )
}

#[test]
fn painting() -> Result<()> {
    assert_matches_human_painting_within_limit("cpp-ladybird-refactor-variables-if-changes", 1.78)
}
