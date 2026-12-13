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

//! Phase 9b, after `solve_surviving_values`: the separator between two values that survived a
//! rewrite survives with them. `List.of(3, 4)` -> `{3, 4}` (`settings-example-java`) keeps `3` and
//! `4`, paired by `solve_surviving_values` across the new construct, but the `,` between them
//! belonged to the call's argument list and is left deleted and inserted.
//!
//! An unpaired separator (`,`, `;` or `:`) whose previous and next siblings are paired with two siblings that
//! have exactly one node between them, an unpaired leaf reading the same, is paired with it.

use crate::diff::{ASTDiff, ASTMapping, ASTMappingReason, PassCtx};

/// A list's separators. Not `.`: between a receiver and a member it was kept together with, it is
/// as often part of a statement inserted around them (`csharp-jellyfin-jellyfin-add-and-move`).
const SEPARATORS: &[&str] = &[",", ";", ":"];

pub fn solve(ctx: &PassCtx, diff: &mut ASTDiff) {
    let (before, after) = (ctx.before_metadata(), ctx.after_metadata());
    let unpaired =
        |map: &rustc_hash::FxHashMap<usize, usize>, id: usize| map.get(&id).is_none_or(|&p| p == 0);
    let mut pairs = Vec::new();
    for info in before.node_info.values() {
        for window in info.children.windows(3) {
            let [prev_b, sep_b, next_b] = window else {
                continue;
            };
            let Some(sep) = before.node_info.get(sep_b) else {
                continue;
            };
            if !SEPARATORS.contains(&sep.text.as_str())
                || !sep.children.is_empty()
                || !unpaired(&diff.before_node_map, *sep_b)
            {
                continue;
            }
            let (Some(&prev_a), Some(&next_a)) = (
                diff.before_node_map.get(prev_b),
                diff.before_node_map.get(next_b),
            ) else {
                continue;
            };
            if prev_a == 0 || next_a == 0 {
                continue;
            }
            let Some(&parent_a) = after.node_to_parent.get(&prev_a) else {
                continue;
            };
            if after.node_to_parent.get(&next_a) != Some(&parent_a) {
                continue;
            }
            let Some(siblings) = after.node_info.get(&parent_a).map(|i| &i.children) else {
                continue;
            };
            let position = siblings.iter().position(|&c| c == prev_a);
            let Some(position) = position else {
                continue;
            };
            if siblings.get(position + 2) != Some(&next_a) {
                continue;
            }
            let sep_a = siblings[position + 1];
            if !unpaired(&diff.after_node_map, sep_a)
                || after
                    .node_info
                    .get(&sep_a)
                    .is_none_or(|i| i.text != sep.text)
            {
                continue;
            }
            pairs.push((*sep_b, sep_a));
        }
    }
    for (b, a) in pairs {
        if diff.before_node_map.get(&b) == Some(&0) {
            diff.remove_delete_mapping(b);
        }
        if diff.after_node_map.get(&a) == Some(&0) {
            diff.remove_insert_mapping(a);
        }
        diff.add_mapping(b, a, ASTMapping::identical(ASTMappingReason::KeptSeparator));
    }
}

#[cfg(test)]
mod tests {
    use crate::code::{Code, Language};
    use crate::diff::diff_code;

    /// `settings-example-java`, minimized.
    #[test]
    fn the_comma_between_two_surviving_values_survives() {
        let before = Code::from_string(
            "class A {\n  void m() {\n    List<Integer> size = List.of(3, 4);\n  }\n}\n",
            &Language::Java,
        );
        let after = Code::from_string(
            "class A {\n  void m() {\n    int[] size = {3, 4};\n  }\n}\n",
            &Language::Java,
        );
        let diff = diff_code(&before, &after).ast.unwrap();
        let comma = |code: &Code| {
            let start = code.contents.find(", 4").unwrap();
            let mut stack = vec![code.ast.as_ref().unwrap().root_node()];
            while let Some(node) = stack.pop() {
                if node.kind() == "," && node.start_byte() == start {
                    return node.id();
                }
                let mut cursor = node.walk();
                stack.extend(node.children(&mut cursor));
            }
            panic!("no comma");
        };
        assert_eq!(
            diff.before_node_map.get(&comma(&before)),
            Some(&comma(&after))
        );
    }
}
