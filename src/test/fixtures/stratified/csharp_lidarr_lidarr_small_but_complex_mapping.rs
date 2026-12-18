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
    // Recorded as found, not examined.
    test::helper::human_mapping::assert_matches_human_mapping_within_limit(
        "csharp-lidarr-lidarr-small-but-complex-mapping",
        20,
        12,
    )
}

#[test]
fn painting() -> Result<()> {
    assert_matches_human_painting_within_limit(
        "csharp-lidarr-lidarr-small-but-complex-mapping",
        1.31,
    )
}

#[test]
fn invariants() -> Result<()> {
    // Invariant 16 no longer fires here: `FindByProviderId` <-> `DeleteByProviderId` (row 154) and
    // `Delete` -> `DeleteByProviderId` (before row 158, after row 154) are members of a multi-map
    // group (2 nodes becoming 1), not 1:1 renames, so the preset-granularity rule leaves them to
    // invariant 12.
    assert_ground_truth_invariants("csharp-lidarr-lidarr-small-but-complex-mapping")
}
