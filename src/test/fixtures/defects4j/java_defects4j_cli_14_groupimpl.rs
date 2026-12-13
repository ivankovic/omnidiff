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
    // An `if_statement` inserted ahead of an existing one: `solve_lookalike_siblings` pairs the old
    // one with its look-alike. Left: one identifier the human calls deleted and inserted is paired.
    test::helper::human_mapping::assert_matches_human_mapping_within_limit(
        "java-defects4j-cli-14-groupimpl",
        2,
        2,
    )
}

#[test]
fn painting() -> Result<()> {
    // Raised from 0.75 by `solve_lookalike_siblings`, which brought the mapping from 19 visible
    // mismatches to 2: the human mapping itself renders 140 bytes off the Minimal painting (the
    // moved `if (validate)` block is left unpainted), so the earlier, closer painting came from a
    // wrong mapping. What is left is the renderer's.
    assert_matches_human_painting_within_limit("java-defects4j-cli-14-groupimpl", 0.83)
}

#[test]
fn invariants() -> Result<()> {
    assert_ground_truth_invariants("java-defects4j-cli-14-groupimpl")
}
