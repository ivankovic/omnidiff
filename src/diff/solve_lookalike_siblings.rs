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

//! Phase 9b, first: an element that changed keeps its pairing when a look-alike is inserted in
//! front of it. `new Rectangle(size.get(0), size.get(1))` becoming `new Rectangle(1, 1),
//! new Rectangle(size[0], size[1])` (`settings-example-java`) prices the same under the tree edit
//! distance whether the old element pairs with the new one or its rewrite, and the distance
//! settles it by leaving both elements unpaired and lending the old one's `new Rectangle` to the
//! first. The reader sees `(1, 1)` added and `size.get(0)` become `size[0]`.
//!
//! Under one pair of paired parents, a before child and an after child of the same kind, both
//! unpaired, are paired when each is the other's unique best look-alike among the unpaired
//! same-kind children - by the multiset of their leaves' texts - sharing at least two thirds of
//! the smaller one's leaves, at most [`MAX_LEAVES`] of them. Their pairing must have been lent
//! out: some descendant of one is paired into another unpaired same-kind child (or a leaf child of
//! the other parent, its punctuation), and every descendant's partner lies there or in the other
//! of the two. Every text lent out must occur in the other of the two as well, so the re-pairing
//! only changes where `new Rectangle` comes from; a statement whose call went into a new variable
//! (`python-nvbn-thefuck-extract-function-to-local-var`) or a condition inlined from a removed
//! `let` (`rust-rustdesk-...-io-loop-...`) lent to a sibling of another kind, or lent a text the
//! look-alike lacks, and keeps its pairing. Without these two conditions the pass measured 19
//! better / 41 worse; with them 6 better / 1 worse.
//!
//! Two that lent only to each other are paired too: `return { ... }` becoming
//! `return setmetatable({ ... }, Item)` in a function renamed from `record` to `item`
//! (`settings-example-lua`) pins the table by its hash before the tree edit distance runs, one
//! level deeper than it was, and the distance then deletes one function and inserts the other
//! around it. Only when the content lent changed depth, as hash pinning leaves it; when neither
//! holds an unpaired node of their kind, which would be the real counterpart inside a wrapper;
//! and up to [`MAX_LEAVES_LENT_WITHIN`] leaves (2026-12-16: painting 4 fixtures better, none worse,
//! -691 bytes; mapping 7866 -> 7773 mismatches).
//!
//! The pairs inside the two are undone, the two are resolved by a tree edit distance of their own,
//! and whatever they had lent out is inserted or deleted.

use crate::code::ASTMetadata;
use crate::diff::apted::{self, Algorithm};
use crate::diff::{ASTDiff, PassCtx};
use rustc_hash::{FxHashMap, FxHashSet};

const SOURCE: &str = "lookalike_sibling";

/// Past this many leaves a tree edit distance of the two alone, without the hash and name
/// pre-matching the pipeline runs first, pairs worse than the pipeline did
/// (`html-berndporr-iir1-a-lot-of-new-functionality`, 2206 leaves).
const MAX_LEAVES: usize = 1000;

/// The most leaves the smaller of two look-alikes that lent only to each other may have. A
/// function split in two (`impl ModuleType` giving `parse` and `into_effect` in a new impl,
/// `rust-turbopack-module-rule`) lends its parts into one look-alike too, and is no rename; the
/// renamed functions this is for are small (`settings-example-lua`: 10 leaves,
/// `c-openssl-openssl-a-few-changes` under 200).
const MAX_LEAVES_LENT_WITHIN: usize = 200;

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

/// The texts of `root`'s leaves, counted.
fn leaf_texts(meta: &ASTMetadata, root: usize) -> FxHashMap<&str, usize> {
    let mut counts = FxHashMap::default();
    for id in subtree(meta, root) {
        if let Some(info) = meta.node_info.get(&id)
            && info.children.is_empty()
            && !info.text.is_empty()
        {
            *counts.entry(info.text.as_str()).or_insert(0) += 1;
        }
    }
    counts
}

fn overlap(a: &FxHashMap<&str, usize>, b: &FxHashMap<&str, usize>) -> usize {
    a.iter()
        .map(|(text, &n)| n.min(b.get(text).copied().unwrap_or(0)))
        .sum()
}

/// The texts of the leaves in `partners` (own node, partner) whose partner is not in `inside`.
fn lent_texts<'m>(
    meta: &'m ASTMetadata,
    partners: &[(usize, usize)],
    inside: &FxHashSet<usize>,
) -> FxHashMap<&'m str, usize> {
    let mut counts = FxHashMap::default();
    for &(own, partner) in partners {
        if !inside.contains(&partner)
            && let Some(info) = meta.node_info.get(&own)
            && info.children.is_empty()
        {
            *counts.entry(info.text.as_str()).or_insert(0) += 1;
        }
    }
    counts
}

fn unpaired(map: &FxHashMap<usize, usize>, id: usize) -> bool {
    map.get(&id).is_none_or(|&p| p == 0)
}

pub fn solve(ctx: &PassCtx, diff: &mut ASTDiff) {
    let (before, after) = (ctx.before_metadata(), ctx.after_metadata());
    let mut parents: Vec<(usize, usize, usize)> = diff
        .before_node_map
        .iter()
        .filter(|&(_, &partner)| partner != 0)
        .filter_map(|(&b, &a)| Some((before.node_info.get(&b)?.preorder_index, b, a)))
        .collect();
    parents.sort_unstable();

    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for (_, parent_b, parent_a) in parents {
        let (Some(info_b), Some(info_a)) = (
            before.node_info.get(&parent_b),
            after.node_info.get(&parent_a),
        ) else {
            continue;
        };
        let open = |meta: &ASTMetadata, map: &FxHashMap<usize, usize>, children: &[usize]| {
            children
                .iter()
                .copied()
                .filter(|&c| {
                    unpaired(map, c)
                        && meta
                            .node_info
                            .get(&c)
                            .is_some_and(|i| !i.children.is_empty())
                })
                .collect::<Vec<_>>()
        };
        let open_b = open(before, &diff.before_node_map, &info_b.children);
        let open_a = open(after, &diff.after_node_map, &info_a.children);
        if open_b.is_empty() || open_a.is_empty() {
            continue;
        }
        let texts_b: Vec<_> = open_b.iter().map(|&c| leaf_texts(before, c)).collect();
        let texts_a: Vec<_> = open_a.iter().map(|&c| leaf_texts(after, c)).collect();
        fn kind(meta: &ASTMetadata, id: usize) -> Option<&str> {
            meta.node_info.get(&id).map(|i| i.kind.as_str())
        }
        let score = |i: usize, j: usize| {
            if kind(before, open_b[i]) == kind(after, open_a[j]) {
                overlap(&texts_b[i], &texts_a[j])
            } else {
                0
            }
        };
        // Where the distance may have lent a node of a child of kind `kind`: a same-kind unpaired
        // sibling's subtree (the look-alike), or a leaf child (the parent's own punctuation).
        let lendable = |meta: &ASTMetadata, open: &[usize], children: &[usize], kind_of: &str| {
            open.iter()
                .filter(|&&c| meta.node_info.get(&c).is_some_and(|i| i.kind == kind_of))
                .flat_map(|&c| subtree(meta, c))
                .chain(
                    children
                        .iter()
                        .copied()
                        .filter(|c| meta.node_info.get(c).is_some_and(|i| i.children.is_empty())),
                )
                .collect::<FxHashSet<usize>>()
        };
        for i in 0..open_b.len() {
            let Some(j) = (0..open_a.len()).max_by_key(|&j| score(i, j)) else {
                continue;
            };
            let best = score(i, j);
            let smaller = texts_b[i]
                .values()
                .sum::<usize>()
                .min(texts_a[j].values().sum());
            if best == 0 || 3 * best < 2 * smaller || smaller > MAX_LEAVES {
                continue;
            }
            let unique_for_b = (0..open_a.len()).all(|k| k == j || score(i, k) < best);
            let unique_for_a = (0..open_b.len()).all(|k| k == i || score(k, j) < best);
            if !unique_for_b || !unique_for_a {
                continue;
            }
            // Lent out only within the two parents, and at least once to another child.
            let partners = |meta: &ASTMetadata, map: &FxHashMap<usize, usize>, root: usize| {
                subtree(meta, root)
                    .into_iter()
                    .filter_map(|id| map.get(&id).copied().filter(|&p| p != 0).map(|p| (id, p)))
                    .collect::<Vec<_>>()
            };
            let (partners_b, partners_a) = (
                partners(before, &diff.before_node_map, open_b[i]),
                partners(after, &diff.after_node_map, open_a[j]),
            );
            let child_kind = kind(before, open_b[i]).unwrap_or_default();
            let lent_a = lendable(after, &open_a, &info_a.children, child_kind);
            let lent_b = lendable(before, &open_b, &info_b.children, child_kind);
            let local_b = partners_b.iter().all(|(_, p)| lent_a.contains(p));
            let local_a = partners_a.iter().all(|(_, p)| lent_b.contains(p));
            let inside_a: FxHashSet<usize> = subtree(after, open_a[j]).into_iter().collect();
            let inside_b: FxHashSet<usize> = subtree(before, open_b[i]).into_iter().collect();
            // What each lent elsewhere, by text: the look-alike must hold all of it, so the
            // re-pairing only swaps where those texts come from (an inserted `new Rectangle`, not
            // a call extracted to a variable of its own).
            let lent_by_b = lent_texts(before, &partners_b, &inside_a);
            let lent_by_a = lent_texts(after, &partners_a, &inside_b);
            let covered = |lent: &FxHashMap<&str, usize>, other: &FxHashMap<&str, usize>| {
                lent.iter()
                    .all(|(text, &n)| other.get(text).copied().unwrap_or(0) >= n)
            };
            let lent_elsewhere = partners_b.iter().any(|&(_, p)| !inside_a.contains(&p))
                || partners_a.iter().any(|&(_, p)| !inside_b.contains(&p));
            let lent_elsewhere = lent_elsewhere
                && covered(&lent_by_b, &texts_a[j])
                && covered(&lent_by_a, &texts_b[i]);
            // Or lent only to each other, below where the distance would have paired them: a
            // subtree pinned by its hash before the distance ran keeps its new depth, and the
            // distance then replaces the two around it (`settings-example-lua`).
            let depth_in = |meta: &ASTMetadata, id: usize, root: usize| {
                meta.node_to_depth.get(&id).copied().unwrap_or(0)
                    - meta.node_to_depth.get(&root).copied().unwrap_or(0)
            };
            let deepened = partners_b.iter().any(|&(own, partner)| {
                depth_in(before, own, open_b[i]) != depth_in(after, partner, open_a[j])
            });
            // Not when one of the two holds an unpaired node of their kind: that node is the
            // look-alike's counterpart, and the other a wrapper added or removed around it (`<li>`
            // around a `<button>`, `html-mozilla-firefox-firefox-remove-li-around-button`).
            let wraps_its_kind =
                |meta: &ASTMetadata, map: &FxHashMap<usize, usize>, root: usize| {
                    subtree(meta, root)
                        .into_iter()
                        .any(|d| d != root && kind(meta, d) == Some(child_kind) && unpaired(map, d))
                };
            let lent_within = deepened
                && smaller <= MAX_LEAVES_LENT_WITHIN
                && !wraps_its_kind(before, &diff.before_node_map, open_b[i])
                && !wraps_its_kind(after, &diff.after_node_map, open_a[j])
                && (!partners_b.is_empty() || !partners_a.is_empty())
                && partners_b.iter().all(|&(_, p)| inside_a.contains(&p))
                && partners_a.iter().all(|&(_, p)| inside_b.contains(&p));
            if local_b && local_a && (lent_elsewhere || lent_within) {
                pairs.push((open_b[i], open_a[j]));
            }
        }
    }

    for (b, a) in pairs {
        let mut freed_a = Vec::new();
        let mut freed_b = Vec::new();
        for id in subtree(before, b) {
            match diff.before_node_map.get(&id).copied() {
                Some(0) => diff.remove_delete_mapping(id),
                Some(partner) => {
                    diff.remove_match_mapping(id, partner);
                    freed_a.push(partner);
                }
                None => {}
            }
        }
        for id in subtree(after, a) {
            match diff.after_node_map.get(&id).copied() {
                Some(0) => diff.remove_insert_mapping(id),
                Some(partner) => {
                    diff.remove_match_mapping(partner, id);
                    freed_b.push(partner);
                }
                None => {}
            }
        }
        apted::for_nodes(
            before,
            after,
            vec![b],
            vec![a],
            Algorithm::Apted,
            SOURCE,
            diff,
        );
        for id in freed_a {
            apted::add_insert_mappings(id, after, SOURCE, diff);
        }
        for id in freed_b {
            apted::add_delete_mappings(id, before, SOURCE, diff);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::code::{Code, Language};
    use crate::diff::diff_code;

    fn node_at(code: &Code, text: &str, kind: &str) -> usize {
        let start = code.contents.find(text).unwrap();
        let mut stack = vec![code.ast.as_ref().unwrap().root_node()];
        while let Some(node) = stack.pop() {
            if node.kind() == kind && node.start_byte() == start {
                return node.id();
            }
            let mut cursor = node.walk();
            stack.extend(node.children(&mut cursor));
        }
        panic!("no {kind} at {text}");
    }

    /// `settings-example-java`, minimized.
    #[test]
    fn an_element_keeps_its_pairing_past_an_inserted_look_alike() {
        let before = Code::from_string(
            "class A {\n  void m() {\n    List<Rectangle> shapes = List.of(\n      new Rectangle(size.get(0), size.get(1)),\n      new Rectangle(5, 2));\n  }\n}\n",
            &Language::Java,
        );
        let after = Code::from_string(
            "class A {\n  void m() {\n    List<Rectangle> shapes = List.of(\n      new Rectangle(1, 1),\n      new Rectangle(size[0], size[1]),\n      new Rectangle(5, 2));\n  }\n}\n",
            &Language::Java,
        );
        let diff = diff_code(&before, &after).ast.unwrap();
        let old = node_at(&before, "new Rectangle(size", "object_creation_expression");
        let new = node_at(&after, "new Rectangle(size", "object_creation_expression");
        assert_eq!(diff.before_node_map.get(&old), Some(&new));
    }
}
