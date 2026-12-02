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
    // A 3:3 any-one-to-one group of `binary_expression`s where omnidiff realizes two pairs, an
    // under-match rather than an N:M floor; plus an inserted `parenthesized_expression`. Invisible.
    test::helper::human_mapping::assert_matches_human_mapping_within_limit(
        "java-defects4j-closure-67-analyzeprototypeproperties",
        3,
        0,
    )
}

#[test]
fn painting() -> Result<()> {
    assert_matches_human_painting_within_limit(
        "java-defects4j-closure-67-analyzeprototypeproperties",
        0.00,
    )
}

#[test]
fn invariants() -> Result<()> {
    // Invariant 28, once: the `binary_expression` on after row 316 is inserted, but it is made of
    // the children of the `binary_expression` on before row 316, which is in a multi-map group this
    // one is left out of.
    assert_ground_truth_invariants_with_known_violations(
        "java-defects4j-closure-67-analyzeprototypeproperties",
        1,
    )
}
