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

//! Phase 9b: an unchanged piece stays in its own construct when a new construct holds a copy of
//! it. `static int perimeter(const struct rect *r)` added before `describe(const struct rect *r,
//! ..)` (`settings-example-c`) gives three identical `struct rect`s after against two before, and
//! the identical-hash match hands `describe`'s to `perimeter`, though `describe` is paired with
//! `describe`. The reader sees `describe`'s parameter type deleted and re-inserted.
//!
//! An identical pair `(b, a)` whose subtree is the same text is moved to `a2` when `b`'s nearest
//! paired ancestor (not the root) is paired with a node that does not contain `a` but holds
//! exactly one copy of `b` - same full hash, every node of it unpaired - and `a`'s nearest paired
//! ancestor is paired with a node that contains `b`, so `a` sits in an inserted construct and its
//! own side has no claim on `b`. `a`'s subtree is then inserted.

use crate::code::ASTMetadata;
use crate::diff::{ASTDiff, ASTMapping, ASTMappingOperation, ASTMappingReason, PassCtx};
use rustc_hash::FxHashSet;

fn subtree(meta: &ASTMetadata, root: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        out.push(id);
        if let Some(info) = meta.node_info.get(&id) {
            stack.extend(info.children.iter().rev().copied());
        }
    }
    out
}

/// The nearest strict ancestor of `id` that `map` pairs, and its partner.
fn paired_ancestor(
    meta: &ASTMetadata,
    map: &rustc_hash::FxHashMap<usize, usize>,
    id: usize,
) -> Option<(usize, usize)> {
    let mut current = *meta.node_to_parent.get(&id)?;
    loop {
        if let Some(&partner) = map.get(&current)
            && partner != 0
        {
            return Some((current, partner));
        }
        current = *meta.node_to_parent.get(&current)?;
    }
}

fn contains(meta: &ASTMetadata, ancestor: usize, mut id: usize) -> bool {
    loop {
        if id == ancestor {
            return true;
        }
        match meta.node_to_parent.get(&id) {
            Some(&parent) => id = parent,
            None => return false,
        }
    }
}

pub fn solve(ctx: &PassCtx, diff: &mut ASTDiff) {
    let (before, after) = (ctx.before_metadata(), ctx.after_metadata());
    let before_root = ctx.before.ast.as_ref().map(|t| t.root_node().id());
    let mut roots: Vec<(usize, usize, usize)> = diff
        .before_node_map
        .iter()
        .filter(|&(_, &a)| a != 0)
        .filter(|&(&b, &a)| {
            // The top of an identical subtree: identical, its parent not paired with `a`'s.
            diff.mapping
                .get(&(b, a))
                .is_some_and(|m| m.operation == ASTMappingOperation::Identical)
                && before
                    .node_info
                    .get(&b)
                    .is_some_and(|i| !i.children.is_empty())
                && before.node_to_full_hash.get(&b) == after.node_to_full_hash.get(&a)
                && before
                    .node_to_parent
                    .get(&b)
                    .and_then(|p| diff.before_node_map.get(p))
                    != after.node_to_parent.get(&a)
        })
        .filter_map(|(&b, &a)| Some((before.node_info.get(&b)?.preorder_index, b, a)))
        .collect();
    roots.sort_unstable();

    let mut claimed: FxHashSet<usize> = FxHashSet::default();
    let mut moves: Vec<(usize, usize, usize)> = Vec::new();
    for (_, b, a) in roots {
        let Some((anchor_b, anchor_a)) = paired_ancestor(before, &diff.before_node_map, b) else {
            continue;
        };
        if Some(anchor_b) == before_root || contains(after, anchor_a, a) {
            continue;
        }
        let Some((_, a_side_partner)) = paired_ancestor(after, &diff.after_node_map, a) else {
            continue;
        };
        if !contains(before, a_side_partner, b) {
            continue;
        }
        let hash = before.node_to_full_hash.get(&b);
        let copies: Vec<usize> = subtree(after, anchor_a)
            .into_iter()
            .filter(|&id| after.node_to_full_hash.get(&id) == hash)
            .filter(|&id| {
                subtree(after, id).iter().all(|n| {
                    diff.after_node_map.get(n).is_none_or(|&p| p == 0) && !claimed.contains(n)
                })
            })
            .collect();
        let [a2] = copies[..] else {
            continue;
        };
        claimed.extend(subtree(after, a2));
        moves.push((b, a, a2));
    }

    for (b, a, a2) in moves {
        let (nodes_b, nodes_a, nodes_a2) =
            (subtree(before, b), subtree(after, a), subtree(after, a2));
        if nodes_b.len() != nodes_a.len() || nodes_b.len() != nodes_a2.len() {
            continue;
        }
        for (&nb, &na) in nodes_b.iter().zip(&nodes_a) {
            if diff.before_node_map.get(&nb) == Some(&na) {
                diff.remove_match_mapping(nb, na);
            }
        }
        for &na2 in &nodes_a2 {
            if diff.after_node_map.get(&na2) == Some(&0) {
                diff.remove_insert_mapping(na2);
            }
        }
        for (&nb, &na2) in nodes_b.iter().zip(&nodes_a2) {
            if diff.before_node_map.contains_key(&nb) || diff.after_node_map.contains_key(&na2) {
                continue;
            }
            diff.add_mapping(
                nb,
                na2,
                ASTMapping::identical(ASTMappingReason::StrayedCopy),
            );
        }
        crate::diff::apted::add_insert_mappings(a, after, "strayed_copy", diff);
    }
}

#[cfg(test)]
mod tests {
    use crate::diff::diff_code;
    use crate::test::helper::handmade_test_code_pair;

    /// `settings-example-c`: `describe`'s `struct rect` stays with `describe`, not the new
    /// `perimeter` added before it.
    #[test]
    fn a_parameter_type_stays_in_its_function_past_a_new_copy() {
        let pair = handmade_test_code_pair("settings-example-c").unwrap();
        let (before, after) = (&pair.0, &pair.1);
        let diff = diff_code(before, after).ast.unwrap();
        let struct_in = |code: &crate::code::Code, function: &str| {
            let start = code.contents.find(function).unwrap();
            let mut stack = vec![code.ast.as_ref().unwrap().root_node()];
            let mut found = Vec::new();
            while let Some(node) = stack.pop() {
                if node.kind() == "struct_specifier" && node.start_byte() > start {
                    found.push((node.start_byte(), node.id()));
                }
                let mut cursor = node.walk();
                stack.extend(node.children(&mut cursor));
            }
            found.sort_unstable();
            found[0].1
        };
        assert_eq!(
            diff.before_node_map
                .get(&struct_in(before, "static void describe")),
            Some(&struct_in(after, "static void describe"))
        );
    }
}
