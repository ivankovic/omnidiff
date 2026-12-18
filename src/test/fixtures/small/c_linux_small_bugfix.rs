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
    // The added `if` can map either way (inner or outer), expressed as two multi-map groups. What
    // is left is the N:M floor: a group pairs one `P(SNOOP, HITM)` before with two after, and a
    // one-to-one output keeps only one of them.
    test::helper::human_mapping::assert_matches_human_mapping_within_limit(
        "c-linux-small-bugfix",
        8,
        6,
    )
}

#[test]
fn invariants() -> Result<()> {
    // Invariants 4 and 30 no longer fire here: 4 excuses the kept `\t\t` indentation a wholly
    // inserted line shares with the row it displaced, and 30 excuses the unchanged tab indentation
    // painted with an inserted first token (`\t\telse `).
    assert_ground_truth_invariants("c-linux-small-bugfix")
}

#[test]
fn painting() -> Result<()> {
    assert_matches_human_painting_within_limit("c-linux-small-bugfix", 0.07)
}
