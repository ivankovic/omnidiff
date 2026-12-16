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

//! Phase 9b, beside `solve_lookalike_siblings`: a leaf heading a group follows the group. In a
//! macro's token tree an element is no node of its own: `vec![Rectangle { .. }, ..]` is the
//! leaf `Rectangle` and the group `{ .. }` side by side. A look-alike inserted in front
//! (`Rectangle { width: 1, height: 1 }` before `Rectangle { width: size.0, .. }`,
//! `settings-example-rust`) leaves the group paired with its rewrite but lends the leaf to the
//! newcomer, which `solve_lookalike_siblings` cannot see without a node around the two.
//!
//! Only an identifier directly in a token tree: elsewhere a leaf in front of a node is a keyword
//! or a separator, not the node's head (measured 9 better / 69 worse over every node). It is
//! re-paired when its next sibling is a group (a node with children) paired with a node
//! whose previous sibling is an unpaired leaf of the same kind and text, while the leaf's own
//! partner heads no group paired with anything: it stands in front of an inserted group.

use crate::code::ASTMetadata;
use crate::diff::{ASTDiff, ASTMapping, ASTMappingReason, PassCtx};
use rustc_hash::FxHashMap;

/// `id`'s next sibling and previous sibling, as `meta` orders its parent's children.
fn neighbours(meta: &ASTMetadata, id: usize) -> (Option<usize>, Option<usize>) {
    let Some(siblings) = meta
        .node_to_parent
        .get(&id)
        .and_then(|parent| meta.node_info.get(parent))
        .map(|info| &info.children)
    else {
        return (None, None);
    };
    let Some(index) = siblings.iter().position(|&child| child == id) else {
        return (None, None);
    };
    (
        siblings.get(index + 1).copied(),
        index.checked_sub(1).map(|i| siblings[i]),
    )
}

/// Whether `id` sits directly in a macro's token tree, where nothing groups a name with its body.
fn in_token_tree(meta: &ASTMetadata, id: usize) -> bool {
    meta.node_to_parent
        .get(&id)
        .and_then(|parent| meta.node_info.get(parent))
        .is_some_and(|info| info.kind == "token_tree")
}

pub fn solve(ctx: &PassCtx, diff: &mut ASTDiff) {
    let (before, after) = (ctx.before_metadata(), ctx.after_metadata());
    let partner =
        |map: &FxHashMap<usize, usize>, id: usize| map.get(&id).copied().filter(|&p| p != 0);
    let leaf = |meta: &ASTMetadata, id: usize| {
        meta.node_info
            .get(&id)
            .filter(|info| info.children.is_empty())
            .map(|info| (info.kind.clone(), info.text.clone()))
    };
    let group = |meta: &ASTMetadata, id: usize| {
        meta.node_info
            .get(&id)
            .is_some_and(|info| !info.children.is_empty())
    };

    let mut moves = Vec::new();
    for &leaf_b in before.node_info.keys() {
        let Some(spelled) = leaf(before, leaf_b) else {
            continue;
        };
        if !in_token_tree(before, leaf_b) || spelled.0 != "identifier" {
            continue;
        }
        let Some(old_a) = partner(&diff.before_node_map, leaf_b) else {
            continue;
        };
        let (Some(group_b), _) = neighbours(before, leaf_b) else {
            continue;
        };
        if !group(before, group_b) {
            continue;
        }
        let Some(group_a) = partner(&diff.before_node_map, group_b) else {
            continue;
        };
        let (_, Some(new_a)) = neighbours(after, group_a) else {
            continue;
        };
        if new_a == old_a
            || !in_token_tree(after, new_a)
            || partner(&diff.after_node_map, new_a).is_some()
            || leaf(after, new_a).as_ref() != Some(&spelled)
        {
            continue;
        }
        // The old partner heads a group nobody kept: it came with that group.
        let (old_next, _) = neighbours(after, old_a);
        if old_next
            .is_none_or(|next| !group(after, next) || partner(&diff.after_node_map, next).is_some())
        {
            continue;
        }
        moves.push((leaf_b, old_a, new_a));
    }
    for (leaf_b, old_a, new_a) in moves {
        let Some(mapping) = diff.mapping.remove(&(leaf_b, old_a)) else {
            continue;
        };
        diff.after_node_map.remove(&old_a);
        if diff.after_node_map.get(&new_a) == Some(&0) {
            diff.remove_insert_mapping(new_a);
        }
        diff.add_mapping(
            leaf_b,
            new_a,
            ASTMapping {
                reason: ASTMappingReason::GroupHead,
                ..mapping
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::code::{Code, Language};
    use crate::diff::diff_code;

    /// `settings-example-rust`, minimized.
    #[test]
    fn a_leaf_heading_a_group_follows_it_past_an_inserted_look_alike() {
        let before = Code::from_string(
            "fn f() {\n    let s = vec![\n        R { w: s.0 },\n        R { w: 5 },\n    ];\n}\n",
            &Language::Rust,
        );
        let after = Code::from_string(
            "fn f() {\n    let s = vec![\n        R { w: 1 },\n        R { w: s[0] },\n        R { w: 5 },\n    ];\n}\n",
            &Language::Rust,
        );
        let diff = diff_code(&before, &after).ast.unwrap();
        let identifier = |code: &Code, at: &str| {
            let start = code.contents.find(at).unwrap();
            let mut stack = vec![code.ast.as_ref().unwrap().root_node()];
            while let Some(node) = stack.pop() {
                if node.kind() == "identifier" && node.start_byte() == start {
                    return node.id();
                }
                let mut cursor = node.walk();
                stack.extend(node.children(&mut cursor));
            }
            panic!("no identifier at {at}");
        };
        assert_eq!(
            diff.before_node_map.get(&identifier(&before, "R { w: s.0")),
            Some(&identifier(&after, "R { w: s[0]"))
        );
    }
}
