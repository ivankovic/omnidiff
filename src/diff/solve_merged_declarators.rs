/*  This file is part of the OmniDiff code diffing tool.
 *
 *  Copyright (C) 2026 Marko Ivankovic
 *
 *  This program is free software: you can redistribute it and/or modify
 *  it under the terms of the GNU Affero General Public License as published by
 *  the Free Software Foundation, either version 3 of the License, or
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

/// Several declarators merged into one: `int width = 3, height = 4;` -> `int size[] = {3, 4};`
/// (settings-example-c). Ordered 1:1 matching cannot express that both before declarators
/// correspond to the single after one, so it deletes both and inserts the new one; the ground
/// truth records all-to-all groups (the declarators, their identifiers, their `=` signs) and the
/// declaration's type slot likewise (`int` against `long` plus its specifier). This pass forms
/// those groups when it sees the shape: a matched `declaration` pair whose before side has at
/// least two `init_declarator` children, all decided deleted, and whose after side has fewer, all
/// inserted.
pub fn solve(ctx: &PassCtx, diff: &mut ASTDiff) {
    let before_meta = ctx.before_metadata();
    let after_meta = ctx.after_metadata();

    // Matched `declaration` pairs, in preorder for determinism.
    let mut declarations: Vec<(usize, usize)> = diff
        .mapping
        .keys()
        .filter(|&&(b, a)| {
            b != 0
                && a != 0
                && before_meta
                    .node_info
                    .get(&b)
                    .is_some_and(|i| i.kind == "declaration")
        })
        .copied()
        .collect();
    declarations.sort_by_key(|&(b, _)| {
        before_meta
            .node_info
            .get(&b)
            .map(|i| i.preorder_index)
            .unwrap_or(usize::MAX)
    });

    for (before_decl, after_decl) in declarations {
        let (Some(before_info), Some(after_info)) = (
            before_meta.node_info.get(&before_decl),
            after_meta.node_info.get(&after_decl),
        ) else {
            continue;
        };
        let children_of_kind =
            |info: &crate::code::ASTNodeMetadata, meta: &ASTMetadata, kind: &str| -> Vec<usize> {
                info.children
                    .iter()
                    .copied()
                    .filter(|&c| meta.node_info.get(&c).is_some_and(|ci| ci.kind == kind))
                    .collect()
            };
        let before_declarators = children_of_kind(before_info, before_meta, "init_declarator");
        let after_declarators = children_of_kind(after_info, after_meta, "init_declarator");

        // The type slot, only for a merge (see below): the declarations' first named child that
        // is not an init_declarator (`primitive_type` against `sized_type_specifier`).
        let type_child = |info: &crate::code::ASTNodeMetadata, meta: &ASTMetadata| {
            info.children.iter().copied().find(|&c| {
                meta.node_info
                    .get(&c)
                    .is_some_and(|ci| ci.kind != "init_declarator" && ci.kind != ";")
            })
        };
        let is_merge = before_declarators.len() >= 2
            && !after_declarators.is_empty()
            && before_declarators.len() > after_declarators.len()
            && before_declarators
                .iter()
                .all(|&b| diff.before_node_map.get(&b) == Some(&0))
            && after_declarators
                .iter()
                .all(|&a| diff.after_node_map.get(&a) == Some(&0));
        if is_merge
            && let (Some(before_type), Some(after_type)) = (
                type_child(before_info, before_meta),
                type_child(after_info, after_meta),
            )
        {
            // The after type's whole subtree joins the group, all of it inserted.
            let mut after_type_members = vec![after_type];
            let mut stack = vec![after_type];
            while let Some(id) = stack.pop() {
                if let Some(info) = after_meta.node_info.get(&id) {
                    after_type_members.extend(info.children.iter().copied());
                    stack.extend(info.children.iter().copied());
                }
            }
            // Only when the before type is deleted or undecided - re-pairing an already-matched
            // type slot regresses C/C++ fixtures whose ground truth keeps the 1:1 pair
            // (cpp-add-const-correctness, mongo-use-auto). And only a real replacement: some
            // after member is genuinely inserted (an unchanged `int` -> `int` slot has none).
            if after_type_members
                .iter()
                .any(|&a| diff.after_node_map.get(&a) == Some(&0))
                && matches!(diff.before_node_map.get(&before_type), None | Some(&0))
            {
                if diff.before_node_map.get(&before_type) == Some(&0) {
                    diff.remove_delete_mapping(before_type);
                }
                for &a in &after_type_members {
                    if diff.after_node_map.get(&a) == Some(&0) {
                        diff.remove_insert_mapping(a);
                    }
                }
                diff.add_group(
                    &[before_type],
                    &after_type_members,
                    ASTMapping {
                        cost: 0,
                        operation: ASTMappingOperation::MatchButNotIdentical,
                        reason: ASTMappingReason::ReplacedAtom,
                    },
                );
            }
        }

        if !is_merge {
            continue;
        }

        // Un-decide the declarators and their identifier / `=` children, then group them.
        let mut before_ids: Vec<usize> = Vec::new();
        let mut after_ids: Vec<usize> = Vec::new();
        let mut before_eqs: Vec<usize> = Vec::new();
        let mut after_eqs: Vec<usize> = Vec::new();
        for &b in &before_declarators {
            collect_declarator_parts(before_meta, b, &mut before_ids, &mut before_eqs);
            diff.remove_delete_mapping(b);
        }
        for &a in &after_declarators {
            collect_declarator_parts(after_meta, a, &mut after_ids, &mut after_eqs);
            diff.remove_insert_mapping(a);
        }
        for &id in before_ids.iter().chain(before_eqs.iter()) {
            if diff.before_node_map.get(&id) == Some(&0) {
                diff.remove_delete_mapping(id);
            } else if let Some(&a) = diff.before_node_map.get(&id)
                && a != 0
            {
                diff.remove_match_mapping(id, a);
            }
        }
        for &id in after_ids.iter().chain(after_eqs.iter()) {
            if diff.after_node_map.get(&id) == Some(&0) {
                diff.remove_insert_mapping(id);
            } else if let Some(&b) = diff.after_node_map.get(&id)
                && b != 0
            {
                diff.remove_match_mapping(b, id);
            }
        }
        diff.add_group(
            &before_declarators,
            &after_declarators,
            ASTMapping {
                cost: 0,
                operation: ASTMappingOperation::MatchButNotIdentical,
                reason: ASTMappingReason::MultiMap,
            },
        );
        if !before_ids.is_empty() && !after_ids.is_empty() {
            diff.add_group(
                &before_ids,
                &after_ids,
                ASTMapping {
                    cost: 0,
                    operation: ASTMappingOperation::MatchButNotIdentical,
                    reason: ASTMappingReason::MultiMap,
                },
            );
        }
        if before_eqs.len() > 1 && !after_eqs.is_empty() {
            diff.add_group(
                &before_eqs,
                &after_eqs,
                ASTMapping::identical(ASTMappingReason::MultiMap),
            );
        }
    }
}

/// Collects `declarator`'s identifier leaves (descending through an `array_declarator` if present)
/// into `ids` and its `=` children into `eqs`.
fn collect_declarator_parts(
    meta: &ASTMetadata,
    declarator: usize,
    ids: &mut Vec<usize>,
    eqs: &mut Vec<usize>,
) {
    let mut stack = vec![declarator];
    while let Some(id) = stack.pop() {
        let Some(info) = meta.node_info.get(&id) else {
            continue;
        };
        if info.kind == "=" {
            eqs.push(id);
            continue;
        }
        if info.children.is_empty() {
            if crate::diff::nodes::is_identifier_kind(&info.kind) {
                ids.push(id);
            }
            continue;
        }
        stack.extend(info.children.iter().copied());
    }
}
