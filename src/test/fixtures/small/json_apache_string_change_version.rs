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
    test::helper::human_mapping::assert_matches_human_mapping("json-apache-string-change-version")
}

#[test]
fn invariants() -> Result<()> {
    // Invariant 31, 4 time(s): a changed part painted narrow (awaiting a repaint, review_queue.tsv):
    //   before row 391: paints the unchanged `.` beside the changed `3` update - Extended stops at
    //     the separator
    //   before row 391: paints the unchanged `.` beside the changed `2` update - Extended stops at
    //     the separator
    //   after row 391: paints the unchanged `.` beside the changed `4` update - Extended stops at
    //     the separator
    //   after row 391: paints the unchanged `.` beside the changed `0` update - Extended stops at
    //     the separator
    assert_ground_truth_invariants_with_known_violations("json-apache-string-change-version", 4)
}

#[test]
fn painting() -> Result<()> {
    assert_matches_human_painting_within_limit("json-apache-string-change-version", 0.02)
}
