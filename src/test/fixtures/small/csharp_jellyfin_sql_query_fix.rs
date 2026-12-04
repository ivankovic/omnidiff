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
    // Recorded as found, not examined.
    // Re-measured after the ground truth was re-mapped in f3f13bbf.
    test::helper::human_mapping::assert_matches_human_mapping_within_limit(
        "csharp-jellyfin-sql-query-fix",
        2,
        2,
    )
}

#[test]
fn invariants() -> Result<()> {
    // The recorded invariant-32 violation (before row 61 -> after row 61 gaining 16 bytes of
    // indentation, unpainted) is repaired by the repainted Minimal painting in the working
    // tree - the fixture breaks 0 invariants with or without the invariant-30 change.
    assert_ground_truth_invariants("csharp-jellyfin-sql-query-fix")
}

#[test]
fn painting() -> Result<()> {
    assert_matches_human_painting_within_limit("csharp-jellyfin-sql-query-fix", 4.41)
}
