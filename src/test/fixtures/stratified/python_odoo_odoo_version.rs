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
    test::helper::human_mapping::assert_matches_human_mapping("python-odoo-odoo-version")
}

#[test]
fn painting() -> Result<()> {
    // One word changes inside a `\`-continued triple-quoted string, whose content is split
    // across several gaps; the `own_content_span` guard in `classify_node` descends instead of
    // painting the string whole.
    assert_matches_human_painting_within_limit("python-odoo-odoo-version", 0.0)
}

#[test]
fn invariants() -> Result<()> {
    // Invariant 31, 2 time(s): a changed part painted narrow (awaiting a repaint, review_queue.tsv):
    //   before row 8: leaves 1 of the 2 byte(s) of `20` unpainted, which becomes `22`
    //   after row 8: leaves 1 of the 2 byte(s) of `22` unpainted, which becomes `20`
    assert_ground_truth_invariants_with_known_violations("python-odoo-odoo-version", 2)
}
