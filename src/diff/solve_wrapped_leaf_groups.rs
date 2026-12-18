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
use crate::code::ASTMetadata;
use crate::diff::PassCtx;
use crate::diff::{ASTDiff, ASTMapping, ASTMappingOperation, ASTMappingReason};

/// A leaf that the grammar re-spelled as a small wrapper around another leaf: `int` became
/// `long` (`primitive_type` against `sized_type_specifier` wrapping `long`, settings-example-c),
/// `var` became `int` (`implicit_type` wrapping `var` against `predefined_type`,
/// settings-example-csharp), `@lengths` became `@$lengths` (`varname` against a `varname` wrapping
/// a `scalar` wrapping a `varname`, settings-example-perl). One-to-one matching pairs the two
/// leaves and leaves the wrapper deleted/inserted; the ground truth records an all-to-all
/// group of the leaf with the wrapper. This pass forms that group when it sees the shape: a
/// matched pair of leaves whose one side has a nearby unmapped, kind-compatible ancestor that is
/// a pure wrapper around the other leaf.
///
/// Kinds are compatible when they are equal (two `varname`s) or both name a type
/// (`primitive_type`/`sized_type_specifier`, `implicit_type`/`predefined_type`).
///
/// How far above a leaf a wrapper may sit: `@$lengths` nests the matched leaf two levels down.
const MAX_WRAPPER_DEPTH: usize = 3;
/// Largest wrapper subtree, so a big unmapped block is not mistaken for a wrapper.
const MAX_WRAPPER_SIZE: usize = 6;

pub fn solve(ctx: &PassCtx, diff: &mut ASTDiff) {
    let before_meta = ctx.before_metadata();
    let after_meta = ctx.after_metadata();

    let mut pairs: Vec<(usize, usize)> = diff
        .mapping
        .keys()
        .filter(|&&(b, a)| b != 0 && a != 0)
        .copied()
        .collect();
    pairs.sort_by_key(|&(b, a)| {
        (
            before_meta
                .node_info
                .get(&b)
                .map(|i| i.preorder_index)
                .unwrap_or(usize::MAX),
            after_meta
                .node_info
                .get(&a)
                .map(|i| i.preorder_index)
                .unwrap_or(usize::MAX),
        )
    });

    for (b, a) in pairs {
        if diff.before_group(b).is_some() || diff.after_group(a).is_some() {
            continue;
        }
        if !before_meta.is_leaf(b) || !after_meta.is_leaf(a) {
            continue;
        }
        let b_kind = before_meta.node_info[&b].kind.clone();
        let a_kind = after_meta.node_info[&a].kind.clone();

        // The wrapper must sit in the same slot the leaf's own parent occupies: the leaf's parent
        // and the wrapper's parent must be the same kind. Otherwise the leaf was paired across
        // slots (a deleted `var` statement's leaf reaching an `array_type`'s inner
        // `predefined_type`, settings-example-csharp).
        let slot_matches =
            |leaf_meta: &ASTMetadata, leaf: usize, wrap_meta: &ASTMetadata, p: usize| {
                let kind_of_parent = |meta: &ASTMetadata, id: usize| {
                    meta.node_to_parent
                        .get(&id)
                        .and_then(|&par| meta.node_info.get(&par))
                        .map(|i| i.kind.clone())
                };
                match (
                    kind_of_parent(leaf_meta, leaf),
                    kind_of_parent(wrap_meta, p),
                ) {
                    (Some(l), Some(w)) => l == w,
                    _ => false,
                }
            };

        // Forward: an unmapped wrapper around the after leaf joins the before leaf's group.
        if let Some(p) = find_wrapper(after_meta, diff, a, &b_kind, Side::After)
            && slot_matches(before_meta, b, after_meta, p)
        {
            let op = mapping_for(
                &before_meta.node_info[&b].text,
                &after_meta.node_info[&p].text,
                &b_kind,
                &after_meta.node_info[&p].kind,
            );
            if diff.after_node_map.get(&p) == Some(&0) {
                diff.remove_insert_mapping(p);
            }
            // The leaf pairs first (its representative stays in the node map, as the older
            // 1:1 pairings and unit tests expect); the wrapper is the surplus group member.
            diff.add_group(&[b], &[a, p], op);
            continue;
        }

        // Reverse: an unmapped wrapper around the before leaf joins the after leaf's group. Only
        // an implicit type (`var`, whose keyword is the whole payload) is grouped all-to-all; a
        // placeholder type (`auto` -> `int`, settings-example-cpp) keeps the one-to-one pair and
        // deletes the wrapper, which is what that ground truth records.
        if let Some(p) = find_wrapper(before_meta, diff, b, &a_kind, Side::Before)
            && before_meta.node_info[&p].kind.contains("implicit")
            && slot_matches(after_meta, a, before_meta, p)
        {
            let op = mapping_for(
                &before_meta.node_info[&p].text,
                &after_meta.node_info[&a].text,
                &before_meta.node_info[&p].kind,
                &a_kind,
            );
            if diff.before_node_map.get(&p) == Some(&0) {
                diff.remove_delete_mapping(p);
            }
            let mut before = vec![p, b];
            before.sort_by_key(|&id| before_meta.node_info[&id].preorder_index);
            diff.add_group(&before, &[a], op);
        }
    }
}

enum Side {
    Before,
    After,
}

/// The nearest ancestor of `leaf`, within [`MAX_WRAPPER_DEPTH`], that is unmapped and whose kind
/// is compatible with `other_kind`, and whose subtree holds no matched node but `leaf` - a pure
/// wrapper around the matched leaf.
fn find_wrapper(
    meta: &ASTMetadata,
    diff: &ASTDiff,
    leaf: usize,
    other_kind: &str,
    side: Side,
) -> Option<usize> {
    let mut current = leaf;
    for depth in 1..=MAX_WRAPPER_DEPTH {
        current = *meta.node_to_parent.get(&current)?;
        let info = meta.node_info.get(&current)?;
        let mapped = match side {
            Side::Before => diff.before_node_map.get(&current).copied(),
            Side::After => diff.after_node_map.get(&current).copied(),
        };
        let in_group = match side {
            Side::Before => diff.before_group(current).is_some(),
            Side::After => diff.after_group(current).is_some(),
        };
        if in_group || (mapped.is_some() && mapped != Some(0)) {
            return None;
        }
        if !kinds_compatible(&info.kind, other_kind) {
            continue;
        }
        // The both-kinds-name-a-type case only fires in a declaration's type slot
        // (`int` -> `long` under a `declaration`, settings-example-c): elsewhere the ground
        // truth keeps the wrapper deleted (a `field_declaration`'s `sized_type_specifier` in
        // c-ffmpeg-added-typedef-to-enum). Equal kinds (two `varname`s) only fire when the wrapper
        // is not the leaf's direct parent: `@$lengths` nests the matched `varname` two levels
        // down (settings-example-perl), while a directly nested same-kind node is plain nesting,
        // not a re-spelling (vimscript's `pattern` in `pattern`).
        if info.kind != other_kind {
            let parent_kind = meta
                .node_to_parent
                .get(&current)
                .and_then(|&par| meta.node_info.get(&par))
                .map(|i| i.kind.as_str());
            if !matches!(
                parent_kind,
                Some("declaration") | Some("variable_declaration")
            ) {
                return None;
            }
        } else if depth < 2 {
            continue;
        }
        if subtree_size(meta, current) > MAX_WRAPPER_SIZE {
            return None;
        }
        if !only_matched_descendant(meta, diff, current, leaf, &side) {
            return None;
        }
        // The wrapper's own parent must be matched: a wrapper inside a wholly deleted (or
        // inserted) statement is not a re-spelling, it is a removal (settings-example-csharp's
        // `var size = (3, 4);` line, deleted whole).
        let parent_matched = meta
            .node_to_parent
            .get(&current)
            .and_then(|&parent| match side {
                Side::Before => diff.before_node_map.get(&parent).copied(),
                Side::After => diff.after_node_map.get(&parent).copied(),
            })
            .is_some_and(|p| p != 0);
        if !parent_matched {
            return None;
        }
        return Some(current);
    }
    None
}

fn kinds_compatible(wrapper: &str, leaf: &str) -> bool {
    wrapper == leaf || (wrapper.contains("type") && leaf.contains("type"))
}

fn subtree_size(meta: &ASTMetadata, root: usize) -> usize {
    meta.node_to_subtree_size.get(&root).copied().unwrap_or(1)
}

/// Whether the only node inside `wrapper`'s subtree matched to the other side is `leaf`.
fn only_matched_descendant(
    meta: &ASTMetadata,
    diff: &ASTDiff,
    wrapper: usize,
    leaf: usize,
    side: &Side,
) -> bool {
    let mut stack = vec![wrapper];
    while let Some(id) = stack.pop() {
        if id != wrapper
            && let Some(info) = meta.node_info.get(&id)
        {
            if id != leaf {
                let mapped = match side {
                    Side::Before => diff.before_node_map.get(&id).copied(),
                    Side::After => diff.after_node_map.get(&id).copied(),
                };
                if mapped.is_some_and(|p| p != 0) {
                    return false;
                }
            }
            stack.extend(info.children.iter().copied());
        }
    }
    true
}

fn mapping_for(
    before_text: &str,
    after_text: &str,
    before_kind: &str,
    after_kind: &str,
) -> ASTMapping {
    // Cross-kind pairs (`primitive_type` against `sized_type_specifier`) need a reason
    // `ASTDiff::is_valid` accepts across kinds.
    let reason = if before_kind == after_kind {
        ASTMappingReason::MultiMap
    } else {
        ASTMappingReason::ReplacedAtom
    };
    if before_text == after_text {
        ASTMapping::identical(reason)
    } else {
        ASTMapping {
            cost: 0,
            operation: ASTMappingOperation::MatchButNotIdentical,
            reason,
        }
    }
}
