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
    // A 1:2 group of `varname`s the tree edit distance pairs one to one.
    test::helper::human_mapping::assert_matches_human_mapping_within_limit(
        "settings-example-perl",
        1,
        1,
    )
}

#[test]
fn painting() -> Result<()> {
    assert_matches_human_painting_within_limit("settings-example-perl", 2.75)
}

#[test]
fn invariants() -> Result<()> {
    // Invariants 35 and 27 (awaiting a repaint): `(180, 240)` -> `[180, 240]` reads `(` -> `[` Update
    // under Minimal and Delete/Insert under Extended.
    assert_ground_truth_invariants_with_known_violations("settings-example-perl", 2)
}
