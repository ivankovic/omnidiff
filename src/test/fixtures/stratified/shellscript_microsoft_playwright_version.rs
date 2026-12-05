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
    test::helper::human_mapping::assert_matches_human_mapping(
        "shellscript-microsoft-playwright-version",
    )
}

#[test]
fn painting() -> Result<()> {
    // 0.0 -> 1.59: `whole_word_updates` paints a changed word or number whole under
    // `Extended` (invariant 31, lone paintings included since 2026-12-05).
    assert_matches_human_painting_within_limit("shellscript-microsoft-playwright-version", 1.59)
}

#[test]
fn invariants() -> Result<()> {
    // Invariant 31, 2 time(s): a changed part painted narrow (awaiting a repaint, review_queue.tsv):
    //   before row 3: leaves 2 of the 40 byte(s) of `486de399887bc8fa8a69e2f194ebc9476589a08a`
    //     unpainted, which becomes `482d54b279fd6147a45aaa122242f2ac315f46df`
    //   after row 3: leaves 2 of the 40 byte(s) of `482d54b279fd6147a45aaa122242f2ac315f46df`
    //     unpainted, which becomes `486de399887bc8fa8a69e2f194ebc9476589a08a`
    assert_ground_truth_invariants_with_known_violations(
        "shellscript-microsoft-playwright-version",
        2,
    )
}
