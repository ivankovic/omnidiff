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

//! Phase 9b: a one-child wrapper follows its child. Rust wraps a loop and an `if` alike in an
//! `expression_statement`, so `for ..` wrapped into a new `if cfg!(..) { for .. }`
//! (`settings-example-rust`) pairs the old statement with the new `if`'s by position and slot,
//! while the loop inside it goes to its copy in the `if`'s block. A reader sees the loop's
//! statement moved in with it and the `if`'s statement new.
//!
//! A paired wrapper whose only child, with no tokens beside it, is paired into another wrapper of
//! the same kind and shape, itself unpaired, is re-paired with that one; its old partner, whose
//! own child is unpaired, is left to be inserted (or deleted, the mirror image).

use crate::code::ASTMetadata;
use crate::diff::{ASTDiff, PassCtx};
use rustc_hash::FxHashMap;

/// `id`'s only child, when it has exactly one child of any kind.
fn only_child(meta: &ASTMetadata, id: usize) -> Option<usize> {
    match meta.node_info.get(&id)?.children.as_slice() {
        [child] => Some(*child),
        _ => None,
    }
}

/// The re-pairings for wrappers on the `from` side: `(wrapper, old partner, new partner)`.
fn rehomed(
    from: &ASTMetadata,
    to: &ASTMetadata,
    map: &FxHashMap<usize, usize>,
    back: &FxHashMap<usize, usize>,
) -> Vec<(usize, usize, usize)> {
    let partner =
        |map: &FxHashMap<usize, usize>, id: usize| map.get(&id).copied().filter(|&p| p != 0);
    let mut out = Vec::new();
    for (&wrapper, info) in &from.node_info {
        let Some(child) = only_child(from, wrapper) else {
            continue;
        };
        let (Some(old), Some(child_partner)) = (partner(map, wrapper), partner(map, child)) else {
            continue;
        };
        let Some(&new) = to.node_to_parent.get(&child_partner) else {
            continue;
        };
        if new == old
            || partner(back, new).is_some()
            || only_child(to, new) != Some(child_partner)
            || to.node_info.get(&new).is_none_or(|n| n.kind != info.kind)
            // The old partner wraps something new: the construct the child moved into.
            || only_child(to, old).is_none_or(|c| partner(back, c).is_some())
        {
            continue;
        }
        out.push((wrapper, old, new));
    }
    out
}

/// The wrapper's pairing reads as its child's does: `Identical` beside an identical child.
fn follows_child(
    diff: &ASTDiff,
    mapping: crate::diff::ASTMapping,
    before: &ASTMetadata,
    wrapper: usize,
) -> crate::diff::ASTMapping {
    let child = only_child(before, wrapper).expect("a wrapper has one child");
    let child_mapping = diff
        .before_node_map
        .get(&child)
        .and_then(|&partner| diff.mapping.get(&(child, partner)));
    let identical =
        child_mapping.is_some_and(|m| m.operation == crate::diff::ASTMappingOperation::Identical);
    // A loop `solve_wrap_growth` tagged as re-indented into a new `if` keeps the tag on its
    // statement, the node the painting walks first.
    let reason = match child_mapping.map(|m| m.reason) {
        Some(reason @ crate::diff::ASTMappingReason::WrapGrowth) => reason,
        _ => mapping.reason,
    };
    crate::diff::ASTMapping {
        operation: if identical {
            crate::diff::ASTMappingOperation::Identical
        } else {
            mapping.operation
        },
        reason,
        ..mapping
    }
}

pub fn solve(ctx: &PassCtx, diff: &mut ASTDiff) {
    let (before, after) = (ctx.before_metadata(), ctx.after_metadata());
    for (b, old_a, new_a) in rehomed(before, after, &diff.before_node_map, &diff.after_node_map) {
        let Some(mapping) = diff.mapping.remove(&(b, old_a)) else {
            continue;
        };
        diff.after_node_map.remove(&old_a);
        if diff.after_node_map.get(&new_a) == Some(&0) {
            diff.remove_insert_mapping(new_a);
        }
        let mapping = follows_child(diff, mapping, before, b);
        diff.add_mapping(b, new_a, mapping);
    }
    for (a, old_b, new_b) in rehomed(after, before, &diff.after_node_map, &diff.before_node_map) {
        let Some(mapping) = diff.mapping.remove(&(old_b, a)) else {
            continue;
        };
        diff.before_node_map.remove(&old_b);
        if diff.before_node_map.get(&new_b) == Some(&0) {
            diff.remove_delete_mapping(new_b);
        }
        let mapping = follows_child(diff, mapping, before, new_b);
        diff.add_mapping(new_b, a, mapping);
    }
    follow_contents_into_copies(before, after, diff);
}

/// How far below its partner a copy may sit: a wrapper is a call and its argument list, or a few
/// such levels.
const MAX_WRAPPER_DEPTH: usize = 8;

/// Every node of `root`'s subtree, `root` included.
fn subtree(meta: &ASTMetadata, root: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        out.push(id);
        if let Some(info) = meta.node_info.get(&id) {
            stack.extend(info.children.iter().copied());
        }
    }
    out
}

/// A node follows its contents into an identical copy of itself inside its partner: `list(...)`
/// becoming `structure(list(...), class = "item")` (`settings-example-r`) costs the tree edit
/// distance the same whether the old call pairs with the new outer call or with the copy inside it,
/// and it pairs the outer one while the old call's contents go to the copy. A reader sees the call
/// kept and `structure(` and `, class = "item")` added around it. The mirror image, a wrapper
/// removed, follows likewise.
///
/// A paired node is re-paired with the one unpaired node below its partner that has its kind and
/// its whole text, when every paired node below it is paired inside that copy (2026-12-16: painting
/// 6 fixtures better, 1 worse, -192/+16 bytes).
fn follow_contents_into_copies(before: &ASTMetadata, after: &ASTMetadata, diff: &mut ASTDiff) {
    // Each side's unpaired interior nodes by their whole-text hash: a copy is looked up, not
    // searched for below every pair, which a deeply nested file would make quadratic.
    let unpaired_by_hash = |meta: &ASTMetadata, map: &FxHashMap<usize, usize>| {
        let mut index: FxHashMap<u64, Vec<usize>> = FxHashMap::default();
        for (&id, info) in &meta.node_info {
            if !info.children.is_empty()
                && map.get(&id).is_none_or(|&p| p == 0)
                && let Some(&hash) = meta.node_to_full_hash.get(&id)
            {
                index.entry(hash).or_default().push(id);
            }
        }
        index
    };
    let after_index = unpaired_by_hash(after, &diff.after_node_map);
    let before_index = unpaired_by_hash(before, &diff.before_node_map);
    // Whether `ancestor` is a proper ancestor of `id`, within a wrapper's few levels.
    let below = |meta: &ASTMetadata, id: usize, ancestor: usize| {
        let mut current = id;
        for _ in 0..MAX_WRAPPER_DEPTH {
            match meta.node_to_parent.get(&current) {
                Some(&parent) if parent == ancestor => return true,
                Some(&parent) => current = parent,
                None => return false,
            }
        }
        false
    };
    let mut pairs: Vec<(usize, usize)> = diff
        .mapping
        .iter()
        .filter(|&(&(b, a), m)| {
            b != 0 && a != 0 && m.operation != crate::diff::ASTMappingOperation::Identical
        })
        .map(|(&pair, _)| pair)
        .collect();
    pairs.sort_unstable();
    for (b, a) in pairs {
        // `true`: the copy is below the after partner (a wrapper added); `false`: below the before
        // one (a wrapper removed).
        for copy_after in [true, false] {
            let (own_meta, other_meta, own, other, index) = if copy_after {
                (before, after, b, a, &after_index)
            } else {
                (after, before, a, b, &before_index)
            };
            let (own_map, other_map) = if copy_after {
                (&diff.before_node_map, &diff.after_node_map)
            } else {
                (&diff.after_node_map, &diff.before_node_map)
            };
            let (Some(own_info), Some(own_hash)) = (
                own_meta.node_info.get(&own),
                own_meta.node_to_full_hash.get(&own),
            ) else {
                continue;
            };
            if own_info.children.is_empty() {
                continue;
            }
            let copies: Vec<usize> = index
                .get(own_hash)
                .into_iter()
                .flatten()
                .copied()
                .filter(|&d| {
                    other_map.get(&d).is_none_or(|&p| p == 0)
                        && other_meta
                            .node_info
                            .get(&d)
                            .is_some_and(|i| i.kind == own_info.kind)
                        && below(other_meta, d, other)
                })
                .collect();
            let [copy] = copies[..] else {
                continue;
            };
            let inside: rustc_hash::FxHashSet<usize> =
                subtree(other_meta, copy).into_iter().collect();
            let partners: Vec<usize> = subtree(own_meta, own)
                .into_iter()
                .filter(|&d| d != own)
                .filter_map(|d| own_map.get(&d).copied().filter(|&p| p != 0))
                .collect();
            if partners.is_empty() || !partners.iter().all(|p| inside.contains(p)) {
                continue;
            }
            let Some(mut mapping) = diff.mapping.get(&(b, a)).cloned() else {
                continue;
            };
            mapping.operation = crate::diff::ASTMappingOperation::Identical;
            mapping.cost = 0;
            diff.remove_match_mapping(b, a);
            if copy_after {
                diff.remove_insert_mapping(copy);
                diff.add_mapping(b, copy, mapping);
            } else {
                diff.remove_delete_mapping(copy);
                diff.add_mapping(copy, a, mapping);
            }
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::code::{Code, Language};
    use crate::diff::diff_code;

    /// `settings-example-rust`, minimized: the loop's statement goes into the new `if` with it.
    #[test]
    fn a_wrapped_loop_keeps_its_statement() {
        let before = Code::from_string(
            "fn f() {\n    for s in v {\n        g(s);\n    }\n}\n",
            &Language::Rust,
        );
        let after = Code::from_string(
            "fn f() {\n    if c {\n        for s in v {\n            g(s);\n        }\n    }\n}\n",
            &Language::Rust,
        );
        let diff = diff_code(&before, &after).ast.unwrap();
        let statement = |code: &Code, at: &str| {
            let start = code.contents.find(at).unwrap();
            let mut stack = vec![code.ast.as_ref().unwrap().root_node()];
            while let Some(node) = stack.pop() {
                if node.kind() == "expression_statement" && node.start_byte() == start {
                    return node.id();
                }
                let mut cursor = node.walk();
                stack.extend(node.children(&mut cursor));
            }
            panic!("no statement at {at}");
        };
        assert_eq!(
            diff.before_node_map.get(&statement(&before, "for")),
            Some(&statement(&after, "for"))
        );
        assert_eq!(diff.after_node_map.get(&statement(&after, "if")), Some(&0));
    }
}
