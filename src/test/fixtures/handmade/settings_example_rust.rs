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
    test::helper::human_mapping::assert_matches_human_mapping("settings-example-rust")
}

#[test]
fn painting() -> Result<()> {
    // Extended, 18 bytes: `hash_map(` / `"name", name,` / `"age", age` / `)` -> `Person(name,
    // age)` joins the arguments onto one row; the painting leaves them in place, the walk paints
    // them moved. Keeping a joined argument list in place takes "Moves through rewritten code"'s
    // example away in 13 languages (AGENT_LOG 2026-12-14).
    assert_matches_human_painting_within_limit("settings-example-rust", 0.45)
}

#[test]
fn invariants() -> Result<()> {
    assert_ground_truth_invariants("settings-example-rust")
}
