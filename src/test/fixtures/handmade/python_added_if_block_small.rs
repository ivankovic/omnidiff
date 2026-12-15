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
    test::helper::human_mapping::assert_matches_human_mapping("python-added-if-block-small")
}

#[test]
fn painting() -> Result<()> {
    assert_matches_human_painting_within_limit("python-added-if-block-small", 7.1)
}

#[test]
fn invariants() -> Result<()> {
    // Awaiting a repaint, both Minimal (Python indentation is syntax): invariant 32, before row 3
    // -> after row 4 gains 2 bytes, unpainted; invariant 36, the new `if` at after row 3 opens
    // that block, its 4 bytes of indentation unpainted.
    assert_ground_truth_invariants_with_known_violations("python-added-if-block-small", 2)
}
