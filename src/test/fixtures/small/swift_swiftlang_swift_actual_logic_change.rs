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
    // A call moves from a closure into a new if branch - the cross-boundary move gap - plus two
    // multi-map group pairings omnidiff does not realize.
    test::helper::human_mapping::assert_matches_human_mapping_within_limit(
        "swift-swiftlang-swift-actual-logic-change",
        36,
        19,
    )
}

#[test]
fn invariants() -> Result<()> {
    // Invariant 41, 2 time(s): painted before the settings-example standard (awaiting a repaint):
    //   before and after row 87: `.symbol(` -> `.symbols(` paints the `.` with the update though
    //     nothing earlier on the row is painted
    assert_ground_truth_invariants_with_known_violations(
        "swift-swiftlang-swift-actual-logic-change",
        2,
    )
}

#[test]
fn painting() -> Result<()> {
    assert_matches_human_painting_within_limit("swift-swiftlang-swift-actual-logic-change", 1.77)
}
