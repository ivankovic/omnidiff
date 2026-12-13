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
    // The `,` of `make_pair(3, 4)` -> `{3, 4}` is deleted; a `<<` pairs with the wrong one of a
    // lengthened chain (2); `int` -> `long` is a 1:2 group, its `sized_type_specifier` inserted.
    test::helper::human_mapping::assert_matches_human_mapping_within_limit(
        "settings-example-cpp",
        5,
        3,
    )
}

#[test]
fn painting() -> Result<()> {
    assert_matches_human_painting_within_limit("settings-example-cpp", 5.82)
}

#[test]
fn invariants() -> Result<()> {
    assert_ground_truth_invariants("settings-example-cpp")
}
