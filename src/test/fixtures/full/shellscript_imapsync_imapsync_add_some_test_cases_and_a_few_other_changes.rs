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
    test::helper::human_mapping::assert_matches_human_mapping(
        "shellscript-imapsync-imapsync-add-some-test-cases-and-a-few-other-changes",
    )
}

#[test]
fn invariants() -> Result<()> {
    // Invariant 31: in the `$Id:` comment on row 3, `2022/04/06 10:07:32` -> `2022/09/15
    // 08:43:20`, Extended paints each time `:` as a move, but a time's `:` goes with the number
    // on its right (an update). 4 violations (both sides, both colons), recorded as found.
    // Invariant 1: after row 5659 gained a trailing space against before row 5639 and the
    // Extended painting leaves it unpainted.
    assert_ground_truth_invariants_with_known_violations(
        "shellscript-imapsync-imapsync-add-some-test-cases-and-a-few-other-changes",
        5,
    )
}

#[test]
fn painting() -> Result<()> {
    assert_matches_human_painting_within_limit(
        "shellscript-imapsync-imapsync-add-some-test-cases-and-a-few-other-changes",
        0.01,
    )
}
