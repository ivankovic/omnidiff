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
    // `[Protocol; 3]` -> `[Protocol; 4]`: the array length must be an `Update`. Pins
    // `COST_LITERAL_UPDATE` < `COST_DELETE + COST_INSERT`; at equality APTED resolves the tie as
    // Delete+Insert.
    test::helper::human_mapping::assert_matches_human_mapping("rust-sniffnet-protocol")
}

#[test]
fn painting() -> Result<()> {
    assert_matches_human_painting_within_limit("rust-sniffnet-protocol", 4.23)
}

#[test]
fn invariants() -> Result<()> {
    // Invariant 37, 1 time(s): visible kept text left unpainted between two edits on a row,
    // which the settings examples paint moved (painted before that standard).
    assert_ground_truth_invariants_with_known_violations("rust-sniffnet-protocol", 1)
}
