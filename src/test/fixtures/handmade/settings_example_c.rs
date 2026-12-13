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
    // A new prototype's `struct shape` paired with the old one by identical hash (4 visible + 2);
    // `int width = 3, height = 4;` -> `int size[] = {3, 4};` is a 2:1 group (4 visible + 3); `int` ->
    // `long` is a 1:2 group; `int` pairs with `long`, the `sized_type_specifier` stays inserted.
    test::helper::human_mapping::assert_matches_human_mapping_within_limit(
        "settings-example-c",
        14,
        8,
    )
}

#[test]
fn painting() -> Result<()> {
    assert_matches_human_painting_within_limit("settings-example-c", 8.98)
}

#[test]
fn invariants() -> Result<()> {
    // Invariant 31: the Extended painting of after row 34 paints the unchanged `,` beside the
    // changed `1` insert. Recorded as found in the human painting; not edited here.
    assert_ground_truth_invariants_with_known_violations("settings-example-c", 1)
}
