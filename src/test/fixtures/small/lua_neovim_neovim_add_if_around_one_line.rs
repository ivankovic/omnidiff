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
    // `assert(session):stop()` gets wrapped in a new `if`. The old function-body `block` pairs with
    // the inner if-block (both hold just that call) and the wrapper is inserted, invariant 28's
    // convention.
    test::helper::human_mapping::assert_matches_human_mapping(
        "lua-neovim-neovim-add-if-around-one-line",
    )
}

#[test]
fn invariants() -> Result<()> {
    // The recorded invariant-32 violation (before row 323 -> after row 324 gaining 2 bytes of
    // indentation, unpainted) is already repaired at this branch's HEAD - the fixture breaks 0
    // invariants with or without the invariant-6 string exemption.
    assert_ground_truth_invariants("lua-neovim-neovim-add-if-around-one-line")
}

#[test]
fn painting() -> Result<()> {
    assert_matches_human_painting_within_limit("lua-neovim-neovim-add-if-around-one-line", 0.01)
}
