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
use crate::test::helper::human_mapping::invariants::assert_ground_truth_invariants;
use anyhow::Result;

#[test]
fn mapping() -> Result<()> {
    test::helper::human_mapping::assert_matches_human_mapping(
        "go-ollama-ollama-surround-block-with-if-and-function-call",
    )
}

#[test]
fn invariants() -> Result<()> {
    // The recorded invariant-32 violation (before 295-301 -> after 299-305 gaining 1 byte of
    // indentation, unpainted) is repaired by the repainted ground truth in ef3f00a7 - the
    // fixture breaks 0 invariants now.
    assert_ground_truth_invariants("go-ollama-ollama-surround-block-with-if-and-function-call")
}

#[test]
fn painting() -> Result<()> {
    assert_matches_human_painting_within_limit(
        "go-ollama-ollama-surround-block-with-if-and-function-call",
        0.04,
    )
}
