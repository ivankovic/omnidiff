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
    test::helper::human_mapping::assert_matches_human_mapping("lua-awesomewm-awesome-comment-only")
}

#[test]
fn painting() -> Result<()> {
    // 0.0 -> 2.13: `whole_word_updates` paints a changed word or number whole under
    // `Extended` (invariant 31, lone paintings included since 2026-12-05).
    assert_matches_human_painting_within_limit("lua-awesomewm-awesome-comment-only", 2.13)
}

#[test]
fn invariants() -> Result<()> {
    // Invariant 31, 4 time(s): a changed part painted narrow (awaiting a repaint, review_queue.tsv):
    //   before row 4: leaves 7 of the 7 byte(s) of `request` unpainted, which becomes `requests`
    //   after row 4: leaves 7 of the 8 byte(s) of `requests` unpainted, which becomes `request`
    //   before row 5: leaves 5 of the 5 byte(s) of `futur` unpainted, which becomes `future`
    //   after row 5: leaves 5 of the 6 byte(s) of `future` unpainted, which becomes `futur`
    assert_ground_truth_invariants_with_known_violations("lua-awesomewm-awesome-comment-only", 4)
}
