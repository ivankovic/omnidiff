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

//! Phase 9b, after `solve_permuted_leaves`: two keyed entries that swapped places and changed
//! their values are paired by key. `font-size: 1.25rem; font-weight: bold;` becoming
//! `font-weight: bolder; font-size: 1.5rem;` (`settings-example-css`) leaves no subtree
//! identical, so the tree edit distance pairs the two declarations by position and renames each
//! property into the other; the reader sees each property kept, moved, its value edited.
//!
//! An entry's key is its first named child when that is a leaf: a CSS `property_name`, a JSON or
//! YAML key, a keyword argument's name. Under one pair of paired parents, two same-kind children
//! paired crosswise - each one's key is the other one's partner's key, and differs from its own
//! partner's - are re-paired with the partners their keys name, when each key occurs once among
//! the children on each side and the two re-paired entries have the same shape
//! (`node_to_structural_hash`): their nodes then pair one to one by position, a leaf `Identical`
//! or `Update` by its text, an inner node `Identical` or `MatchButNotIdentical` by its subtree's.
//! Both entries' subtrees must be paired only inside the two pairs being undone.

use crate::code::ASTMetadata;
use crate::diff::{ASTDiff, ASTMapping, ASTMappingReason, PassCtx};
use rustc_hash::{FxHashMap, FxHashSet};

/// The text of `id`'s first named child, when that child is a leaf: the entry's key.
fn key(meta: &ASTMetadata, id: usize) -> Option<&str> {
    let info = meta.node_info.get(&id)?;
    let first = info
        .children
        .iter()
        .find(|&&child| meta.node_info.get(&child).is_some_and(|c| c.is_named))?;
    let first = meta.node_info.get(first)?;
    (first.children.is_empty() && !first.text.is_empty()).then_some(first.text.as_str())
}

/// Every node of `root`'s subtree, `root` included, in preorder.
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

pub fn solve(ctx: &PassCtx, diff: &mut ASTDiff) {
    let (before, after) = (ctx.before_metadata(), ctx.after_metadata());
    let mut parents: Vec<(usize, usize, usize)> = diff
        .before_node_map
        .iter()
        .filter(|&(_, &partner)| partner != 0)
        .filter_map(|(&b, &a)| Some((before.node_info.get(&b)?.preorder_index, b, a)))
        .filter(|&(_, b, a)| {
            before
                .node_info
                .get(&b)
                .is_some_and(|i| i.children.len() > 1)
                && after
                    .node_info
                    .get(&a)
                    .is_some_and(|i| i.children.len() > 1)
        })
        .collect();
    parents.sort_unstable();

    let mut swaps: Vec<[(usize, usize); 2]> = Vec::new();
    let mut used: FxHashSet<usize> = FxHashSet::default();
    for (_, parent_b, parent_a) in parents {
        let (Some(info_b), Some(info_a)) = (
            before.node_info.get(&parent_b),
            after.node_info.get(&parent_a),
        ) else {
            continue;
        };
        // Each side's children by key, keys occurring once only.
        let by_key = |meta: &'_ ASTMetadata, children: &[usize]| {
            let mut seen: FxHashMap<String, Option<usize>> = FxHashMap::default();
            for &child in children {
                if let Some(k) = key(meta, child) {
                    seen.entry(k.to_string())
                        .and_modify(|slot| *slot = None)
                        .or_insert(Some(child));
                }
            }
            seen
        };
        let (keys_b, keys_a) = (
            by_key(before, &info_b.children),
            by_key(after, &info_a.children),
        );
        for &x_b in &info_b.children {
            let Some(&x_a) = diff.before_node_map.get(&x_b) else {
                continue;
            };
            if x_a == 0 || used.contains(&x_b) {
                continue;
            }
            let (Some(kx_b), Some(kx_a)) = (key(before, x_b), key(after, x_a)) else {
                continue;
            };
            if kx_b == kx_a {
                continue;
            }
            // `y_a`: the after child keyed like `x_b`; `y_b`: its before partner, keyed like `x_a`.
            let (Some(Some(y_a)), Some(Some(y_b_by_key))) = (keys_a.get(kx_b), keys_b.get(kx_a))
            else {
                continue;
            };
            let (y_a, y_b) = (*y_a, *y_b_by_key);
            if diff.after_node_map.get(&y_a) != Some(&y_b)
                || keys_b.get(kx_b) != Some(&Some(x_b))
                || keys_a.get(kx_a) != Some(&Some(x_a))
                || used.contains(&y_b)
            {
                continue;
            }
            let shape = |meta: &ASTMetadata, id| meta.node_to_structural_hash.get(&id).copied();
            let kind = |meta: &'_ ASTMetadata, id| meta.node_info.get(&id).map(|i| i.kind.clone());
            if shape(before, x_b) != shape(after, y_a)
                || shape(before, y_b) != shape(after, x_a)
                || kind(before, x_b) != kind(before, y_b)
            {
                continue;
            }
            // Both pairs' subtrees are paired only among themselves.
            let after_side: FxHashSet<usize> = subtree(after, x_a)
                .into_iter()
                .chain(subtree(after, y_a))
                .collect();
            let contained = subtree(before, x_b)
                .into_iter()
                .chain(subtree(before, y_b))
                .all(|id| {
                    diff.before_node_map
                        .get(&id)
                        .is_none_or(|&p| p == 0 || after_side.contains(&p))
                });
            if !contained {
                continue;
            }
            used.insert(x_b);
            used.insert(y_b);
            swaps.push([(x_b, y_a), (y_b, x_a)]);
        }
    }

    for swap in swaps {
        for (b, _) in swap {
            for id in subtree(before, b) {
                match diff.before_node_map.get(&id).copied() {
                    Some(0) => diff.remove_delete_mapping(id),
                    Some(partner) => diff.remove_match_mapping(id, partner),
                    None => {}
                }
            }
        }
        for (_, a) in swap {
            for id in subtree(after, a) {
                if diff.after_node_map.get(&id) == Some(&0) {
                    diff.remove_insert_mapping(id);
                }
            }
        }
        for (b, a) in swap {
            for (nb, na) in subtree(before, b).into_iter().zip(subtree(after, a)) {
                let (Some(ib), Some(ia)) = (before.node_info.get(&nb), after.node_info.get(&na))
                else {
                    continue;
                };
                let mapping = if ib.children.is_empty() {
                    if ib.text == ia.text {
                        ASTMapping::identical(ASTMappingReason::KeyedSwap)
                    } else {
                        ASTMapping::updated(ASTMappingReason::KeyedSwap)
                    }
                } else if before.node_to_full_hash.get(&nb) == after.node_to_full_hash.get(&na) {
                    ASTMapping::identical(ASTMappingReason::KeyedSwap)
                } else {
                    ASTMapping::matched_not_identical(ASTMappingReason::KeyedSwap)
                };
                diff.add_mapping(nb, na, mapping);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::code::{Code, Language};
    use crate::diff::diff_code;

    /// The ids of the leaves reading `text`, in document order.
    fn leaves(code: &Code, text: &str) -> Vec<usize> {
        let mut found = Vec::new();
        let mut stack = vec![code.ast.as_ref().unwrap().root_node()];
        while let Some(node) = stack.pop() {
            if node.child_count() == 0 && code.contents.get(node.byte_range()) == Some(text) {
                found.push((node.start_byte(), node.id()));
            }
            let mut cursor = node.walk();
            stack.extend(node.children(&mut cursor));
        }
        found.sort_unstable();
        found.into_iter().map(|(_, id)| id).collect()
    }

    /// `settings-example-css`, minimized: two declarations swapped and edited pair by property.
    #[test]
    fn swapped_declarations_pair_by_property() {
        let before = Code::from_string(
            "h2 {\n  margin: 0;\n  font-size: 1.25rem;\n  font-weight: bold;\n}\n",
            &Language::CSS,
        );
        let after = Code::from_string(
            "h2 {\n  margin: 0;\n  font-weight: bolder;\n  font-size: 1.5rem;\n}\n",
            &Language::CSS,
        );
        let diff = diff_code(&before, &after).ast.unwrap();
        for property in ["font-size", "font-weight"] {
            assert_eq!(
                diff.before_node_map.get(&leaves(&before, property)[0]),
                Some(&leaves(&after, property)[0]),
                "{property}"
            );
        }
    }
}
