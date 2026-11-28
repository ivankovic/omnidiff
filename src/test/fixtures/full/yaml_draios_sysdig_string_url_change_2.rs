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
    // Recorded as found, not examined.
    test::helper::human_mapping::assert_matches_human_mapping_within_limit(
        "yaml-draios-sysdig-string-url-change-2",
        5,
        4,
    )
}

#[test]
fn invariants() -> Result<()> {
    // Invariant 34, mapping and painting: in the reordered `kernelurls` list on row 8, the URL
    // that was last moves up and the one that becomes last loses its comma. Rule (c) pairs that
    // comma with the moved URL's new one; the mapping deletes one and inserts the other, and the
    // painting paints them so.
    assert_ground_truth_invariants_with_known_violations(
        "yaml-draios-sysdig-string-url-change-2",
        2,
    )
}

#[test]
fn painting() -> Result<()> {
    assert_matches_human_painting_within_limit("yaml-draios-sysdig-string-url-change-2", 72.33)
}
