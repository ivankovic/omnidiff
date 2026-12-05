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
    // Pins `apted::prematch_unique_named_locals`: `group="${args[4]}"` shifts to `${args[5]}` under
    // an inserted line and is pre-matched by name before `final_pass` pairs by position.
    test::helper::human_mapping::assert_matches_human_mapping(
        "shellscript-ansible-ansible-add-variable-and-string-expansion",
    )
}

#[test]
fn invariants() -> Result<()> {
    // Invariant 31, 1 time(s): a changed part painted narrow (awaiting a repaint, review_queue.tsv):
    //   after row 88: inserts `},powershell=${powershell` inside a sequence, painted otherwise -
    //     an inserted part takes the separator on its left
    assert_ground_truth_invariants_with_known_violations(
        "shellscript-ansible-ansible-add-variable-and-string-expansion",
        1,
    )
}

#[test]
fn painting() -> Result<()> {
    assert_matches_human_painting_within_limit(
        "shellscript-ansible-ansible-add-variable-and-string-expansion",
        0.00,
    )
}
