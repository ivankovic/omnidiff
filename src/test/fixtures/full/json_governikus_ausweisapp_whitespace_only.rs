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
    test::helper::human_mapping::assert_matches_human_mapping(
        "json-governikus-ausweisapp-whitespace-only",
    )
}

#[test]
fn invariants() -> Result<()> {
    // Invariant 31, Extended: row 2 paints only the differing letters of
    // `SimulatorReaderManagerPlugIn` -> `SimulatorReaderManagerPlugin`, not the whole word. (A JSON
    // string, so not invariant 16's: that one judges names, not prose.)
    assert_ground_truth_invariants_with_known_violations(
        "json-governikus-ausweisapp-whitespace-only",
        2,
    )
}

#[test]
fn painting() -> Result<()> {
    // 7.47 -> 32.84: `whole_word_updates` paints `PlugIn` -> `Plugin` whole; the painting marks
    // only the camelCase hump.
    assert_matches_human_painting_within_limit("json-governikus-ausweisapp-whitespace-only", 32.84)
}
