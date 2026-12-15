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
    // Recorded as found, not examined.
    test::helper::human_mapping::assert_matches_human_mapping_within_limit(
        "settings-example-yaml",
        2,
        0,
    )
}

#[test]
fn painting() -> Result<()> {
    assert_matches_human_painting_within_limit("settings-example-yaml", 4.33)
}

#[test]
fn invariants() -> Result<()> {
    // Five, awaiting a repaint: 16 twice (`<<: *defaults` -> `*job_defaults`, row 27, paints `job_`
    // inserted where the anchor's rename on row 7 is painted whole), 28 (the `block_mapping` on after
    // row 17 is inserted but holds only nodes paired with before row 15's), 30 and 32 (rows that
    // gained indentation under `matrix:` do not paint it).
    assert_ground_truth_invariants_with_known_violations("settings-example-yaml", 5)
}
