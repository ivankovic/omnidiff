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
    test::helper::human_mapping::assert_matches_human_mapping(
        "shellscript-pi-hole-pi-hole-sql-code-in-string-constant",
    )
}

#[test]
fn invariants() -> Result<()> {
    // The 6 recorded invariant-30 violations (the space before the moved `no`/`yes` on before
    // rows 1072/1076/1080, inside the SQL string constant) were already repaired at this
    // branch's HEAD - the fixture breaks 0 invariants there too.
    assert_ground_truth_invariants("shellscript-pi-hole-pi-hole-sql-code-in-string-constant")
}

#[test]
fn painting() -> Result<()> {
    assert_matches_human_painting_within_limit(
        "shellscript-pi-hole-pi-hole-sql-code-in-string-constant",
        0.06,
    )
}
