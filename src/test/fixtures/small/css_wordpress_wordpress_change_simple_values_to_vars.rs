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
    // `35px` becomes `var(--x, 35px)`: kind, depth and container all change at once, too much for
    // APTED to bridge, so the old value is deleted.
    test::helper::human_mapping::assert_matches_human_mapping(
        "css-wordpress-wordpress-change-simple-values-to-vars",
    )
}

#[test]
fn invariants() -> Result<()> {
    // Invariant 42, 1 time(s): painted before the settings-example standard (awaiting a repaint):
    //   before row 316: `#2271b1` -> `#3858e9` paints the `#` with the digits (`#444` -> `#333`
    //     updates `444` alone)
    assert_ground_truth_invariants_with_known_violations(
        "css-wordpress-wordpress-change-simple-values-to-vars",
        1,
    )
}

#[test]
fn painting() -> Result<()> {
    assert_matches_human_painting_within_limit(
        "css-wordpress-wordpress-change-simple-values-to-vars",
        0.06,
    )
}
