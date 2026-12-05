/*  This file is part of the OmniDiff code diffing tool.
 *
 *  Copyright (C) 2026 Marko Ivankovic
 *
 *  This program is free software: you can redistribute it and/or modify
 *  it under the terms of the GNU Affero General Public License as published
 *  by the Free Software Foundation, either version 3 of the License, or
 *  (at your option) any later version.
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
    test::helper::human_mapping::assert_matches_human_mapping(
        "json-tauri-apps-tauri-version-change",
    )
}

#[test]
fn painting() -> Result<()> {
    // 0.0 -> 1.20: `whole_word_updates` paints a changed word or number whole under
    // `Extended` (invariant 31, lone paintings included since 2026-12-05).
    assert_matches_human_painting_within_limit("json-tauri-apps-tauri-version-change", 1.20)
}

#[test]
fn invariants() -> Result<()> {
    // Invariant 31, 4 time(s): a changed part painted narrow (awaiting a repaint, review_queue.tsv):
    //   before row 3: leaves 1 of the 2 byte(s) of `17` unpainted, which becomes `18`
    //   after row 3: leaves 1 of the 2 byte(s) of `18` unpainted, which becomes `17`
    //   before row 6: leaves 1 of the 2 byte(s) of `16` unpainted, which becomes `17`
    //   after row 6: leaves 1 of the 2 byte(s) of `17` unpainted, which becomes `16`
    assert_ground_truth_invariants_with_known_violations("json-tauri-apps-tauri-version-change", 4)
}
