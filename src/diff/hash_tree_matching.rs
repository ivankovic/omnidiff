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
//! Phase 1's hash descent ([`solve_with_hash_map`]): largest-first, each still-unmatched node
//! paired with a same-hash partner and its subtree mapped in lockstep.
//!
//! A bucket of `k` identical subtrees (generated tables, a file of copied functions) is visited
//! once per member, so the free members of a bucket are kept as [`FreeBuckets`], built on the
//! bucket's first visit and shrunk as pairs are mapped, rather than re-filtered from the whole
//! bucket on every visit: O(k²) became O(k log k). Their orders reproduce the filtered lists'
//! exactly (a member's index in the bucket breaks every tie), so the choices are unchanged. Small
//! buckets, nearly all of them, are still filtered per visit, which costs less than the lists.

use std::cell::OnceCell;
use std::collections::BTreeMap;

use rustc_hash::FxHashMap;

use crate::code::metadata::metadata_of;
use crate::code::{ASTMetadata, Code};
use crate::diff::apted::{SEGMENT_SIMILARITY_MAX_CELLS, entry_similarity};
use crate::diff::nodes::is_reference;
use crate::diff::{ASTDiff, ASTMapping, ASTMappingOperation, ASTMappingReason, NodeCache};

/// Which nodes are hash-matching candidates: reference nodes, plus any node meeting both
/// thresholds.
#[derive(Debug, Clone)]
pub struct NodeSelectionConfig {
    pub min_depth: usize,
    pub min_subtree_size: usize,
}

impl Default for NodeSelectionConfig {
    fn default() -> Self {
        Self {
            // Tuned against the benchmark corpus.
            min_depth: 0,
            min_subtree_size: 45,
        }
    }
}

impl NodeSelectionConfig {
    /// [`build_extended_node_list`] as a selector for `solve_with_hash_map`.
    pub fn to_node_list_selector(&self) -> impl Fn(&ASTMetadata) -> Vec<usize> + '_ {
        move |metadata: &ASTMetadata| build_extended_node_list(metadata, self)
    }
}

/// The candidates `config` selects, largest subtree first, ties by start byte.
pub fn build_extended_node_list(
    metadata: &ASTMetadata,
    config: &NodeSelectionConfig,
) -> Vec<usize> {
    let language = metadata.language;
    let mut nodes_with_info: Vec<(usize, usize, usize)> = Vec::new(); // (id, size, start_byte)

    for (&node_id, info) in &metadata.node_info {
        let subtree_size = metadata
            .node_to_subtree_size
            .get(&node_id)
            .copied()
            .unwrap_or(0);
        let depth = metadata.node_to_depth.get(&node_id).copied().unwrap_or(0);
        let start_byte = info.start_byte;

        // A keyword token can share its statement's kind string (Kotlin `import`); unnamed, it
        // would pair with an arbitrary same keyword elsewhere.
        let is_reference_node = info.is_named && is_reference(&info.kind, &language);
        let is_big_enough = depth >= config.min_depth && subtree_size >= config.min_subtree_size;

        if is_reference_node || is_big_enough {
            nodes_with_info.push((node_id, subtree_size, start_byte));
        }
    }

    // Ties by `start_byte`; see `ASTNodeMetadata::start_byte`.
    nodes_with_info.sort_by(|a, b| b.1.cmp(&a.1).then(a.2.cmp(&b.2)));
    nodes_with_info
        .into_iter()
        .map(|(node_id, _, _)| node_id)
        .collect()
}

/// Where the after side sits relative to the before side, learnt from matched roots: a before
/// byte offset (a root's start or end) to the after offset minus it. Shared by the two tiers of
/// phase 1, so the kind-only tier reads the shifts the kind-and-value tier found.
pub(crate) type ShiftAnchors = std::collections::BTreeMap<usize, i64>;

/// The shift at `byte`: that of the nearest anchor at or before it, or 0 above the first one, as
/// the two files start together. An anchor above, because only an edit above a node moves it: an
/// anchor below can carry the size of new code inserted between the two
/// (`go-kubernetes-kubernetes-add-unit-test-cases`: new test functions after the edited one).
fn shift_at(anchors: &ShiftAnchors, byte: usize) -> i64 {
    anchors
        .range(..=byte)
        .next_back()
        .map_or(0, |(_, &shift)| shift)
}

/// The node of `kind` in `index` whose start is nearest `byte`, the
/// earlier on a tie.
fn nearest_of_kind(index: &KindIndex, kind: &str, byte: i64) -> Option<usize> {
    let same_kind = index.get(kind)?;
    let byte = byte.max(0) as usize;
    let earlier = same_kind.range(..(byte, usize::MAX)).next_back();
    let later = same_kind.range((byte, usize::MAX)..).next();
    match (earlier, later) {
        (Some((&(e, _), &e_id)), Some((&(l, _), &l_id))) => {
            Some(if byte - e <= l - byte { e_id } else { l_id })
        }
        (Some((_, &id)), None) | (None, Some((_, &id))) => Some(id),
        (None, None) => None,
    }
}

/// Whether an edit lies among `nodes`, as the anchors see it: not all at the same shift.
fn shifts_differ(nodes: &[tree_sitter::Node], anchors: &ShiftAnchors) -> bool {
    let mut shifts = nodes.iter().map(|n| shift_at(anchors, n.start_byte()));
    let first = shifts.next();
    shifts.any(|shift| Some(shift) != first)
}

/// Matches each selected, still-unmatched before node to an unmatched after node with the same
/// value in the caller's hash, then maps both subtrees in lockstep. The caller picks the hash;
/// whether a pair is identical is always decided by `node_to_kind_and_value_hash`.
///
/// A single candidate is taken. Among several, the whole bucket - every selected, unmatched before
/// node and every unmatched after node with that hash - is paired at once, in document order
/// ([`ordered_assignment`]), at the least total distance between each after node and where its
/// before node lands under the shift of the matched roots above it ([`shift_at`]). Picking per
/// before node by raw byte distance was one-sided, and an edit above a run of twins shifts every
/// offset, so a twin one line down could be nearer than the node's own counterpart
/// (`javascript-microsoft-typescript-broken-js-remove-string-fragment`, `cpp-cgdb-cgdb-struct-to-
/// pointer`).
///
/// Content comes before position. A shape-only hash matches subtrees whose leaves differ, and the
/// candidates are ranked by what the lockstep descent from each pair would cost (`descent_cost`):
/// the cheapest pairs are taken first, in document order, then the next cost, and so on. Shape
/// alone paired image-map `<area>`s by position, href and alt aside
/// (`html-berndporr-iir1-a-lot-of-new-functionality`). Byte-identical candidates all cost 0, so
/// the kind-and-value tier is ranked by position alone.
///
/// A shape-only pair is refused outright when either node's positional counterpart - the
/// same-kind node nearest where it lands under the shift - is free and more alike in content
/// (`entry_similarity`): an edit took the counterpart's shape, and a far twin with the old shape
/// stands in for it. The refused nodes stay for the later passes.
///
/// The per-node pick stays for buckets of more than [`SEGMENT_SIMILARITY_MAX_CELLS`] pairs, and
/// for buckets with more before nodes than after nodes when neither content nor position tells
/// them apart - every pair costs the same and the before nodes all sit at one shift. Then
/// nothing locates which twin went, and the shift is only as good as the anchors above it: an
/// edit below the last one moves the after twins without the anchors seeing it
/// (`c-genymobile-scrcpy-big-change`: new `#include`s above three identical parameters).
// Every parameter is distinct context; a params struct would only relocate them.
#[allow(clippy::too_many_arguments)]
pub(crate) fn solve_with_hash_map(
    before: &Code,
    after: &Code,
    node_cache: &NodeCache,
    diff: &mut ASTDiff,
    before_hash: &rustc_hash::FxHashMap<usize, u64>,
    after_hash_to_nodes: &rustc_hash::FxHashMap<u64, Vec<usize>>,
    root_reason: ASTMappingReason,
    descendant_reason: ASTMappingReason,
    node_list_selector: impl Fn(&ASTMetadata) -> Vec<usize>,
    anchors: &mut ShiftAnchors,
) {
    let before_metadata = metadata_of(before);
    let after_metadata = metadata_of(after);
    let descent = HashDescent {
        before_metadata: &before_metadata,
        after_metadata: &after_metadata,
        root_reason,
        descendant_reason,
        before_by_kind: OnceCell::new(),
        after_by_kind: OnceCell::new(),
    };

    let before_node_ids = node_list_selector(&before_metadata);
    // A bucket's members share a hash, hence a size: they sit together in the largest-first order,
    // and nothing processed between them can match inside one.
    let mut bucket_of: rustc_hash::FxHashMap<u64, Vec<usize>> = rustc_hash::FxHashMap::default();
    for &id in &before_node_ids {
        if let Some(&hash) = before_hash.get(&id) {
            bucket_of.entry(hash).or_default().push(id);
        }
    }

    let mut free = FreeBuckets::default();
    let mut mapped: Vec<(usize, usize)> = Vec::new();
    for &before_node_id in &before_node_ids {
        if diff.before_node_map.contains_key(&before_node_id) {
            continue;
        }
        let Some(&before_node) = node_cache.before.get(&before_node_id) else {
            continue;
        };
        let Some(before_hash_value) = before_hash.get(&before_node_id) else {
            continue;
        };
        let Some(after_candidates) = after_hash_to_nodes.get(before_hash_value) else {
            continue;
        };
        let before_bucket = bucket_of
            .get(before_hash_value)
            .map_or(&[][..], Vec::as_slice);
        // Small buckets, nearly all of them, are filtered per visit: cheaper than keeping lists.
        let small = after_candidates.len() < FREE_BUCKETS_MIN_SIZE
            && before_bucket.len() < FREE_BUCKETS_MIN_SIZE;
        let (free_before, free_after, use_assignment) = if small {
            filtered_bucket(after_candidates, before_bucket, node_cache, diff)
        } else {
            free.listed_for_assignment(
                *before_hash_value,
                after_candidates,
                &bucket_of,
                node_cache,
                diff,
            )
        };

        let assigned = use_assignment
            .then(|| descent.assign(free_before.clone(), free_after.clone(), anchors))
            .flatten();
        let pairs = match assigned {
            Some(pairs) => pairs,
            None => {
                // Proximity in the file, not discovery order, tells true duplicates from
                // coincidences.
                let nearest = if small {
                    free_after
                        .iter()
                        .min_by_key(|n| n.start_byte().abs_diff(before_node.start_byte()))
                        .copied()
                } else {
                    free.nearest_after(*before_hash_value, before_node.start_byte())
                };
                let Some(after_node) = nearest else {
                    continue;
                };
                vec![(before_node, after_node)]
            }
        };

        for (b, a) in pairs {
            if descent.vetoed(diff, anchors, b, a) {
                continue;
            }
            descent.map_pair(diff, &mut mapped, b, a);
            if free.is_empty() {
                mapped.clear();
            }
            for (before_id, after_id) in mapped.drain(..) {
                free.remove(before_id, after_id);
            }
            record_anchors(anchors, b, a);
        }
    }
}

/// A small bucket's free members, filtered from the whole bucket on this visit, and whether to pair
/// them all at once. The before side is listed only when there is a choice of after node.
fn filtered_bucket<'t>(
    after_candidates: &[usize],
    before_bucket: &[usize],
    node_cache: &NodeCache<'t>,
    diff: &ASTDiff,
) -> (Vec<tree_sitter::Node<'t>>, Vec<tree_sitter::Node<'t>>, bool) {
    let free_after: Vec<tree_sitter::Node> = after_candidates
        .iter()
        .filter(|&&id| !diff.after_node_map.contains_key(&id))
        .filter_map(|id| node_cache.after.get(id).copied())
        .collect();
    let free_before: Vec<tree_sitter::Node> = if free_after.len() > 1 {
        before_bucket
            .iter()
            .filter(|&&id| !diff.before_node_map.contains_key(&id))
            .filter_map(|id| node_cache.before.get(id).copied())
            .collect()
    } else {
        Vec::new()
    };
    let use_assignment = free_after.len() > 1
        && free_before.len() * free_after.len() <= SEGMENT_SIMILARITY_MAX_CELLS;
    (free_before, free_after, use_assignment)
}

/// The shift a matched pair shows at its start and its end, unless an anchor is already there.
fn record_anchors(anchors: &mut ShiftAnchors, before: tree_sitter::Node, after: tree_sitter::Node) {
    for (before_byte, after_byte) in [
        (before.start_byte(), after.start_byte()),
        (before.end_byte(), after.end_byte()),
    ] {
        anchors
            .entry(before_byte)
            .or_insert(after_byte as i64 - before_byte as i64);
    }
}

/// Nodes by kind, then `(start byte, preorder index)`, of one side.
type KindIndex = FxHashMap<String, BTreeMap<(usize, usize), usize>>;

fn kind_index(meta: &ASTMetadata) -> KindIndex {
    let mut index = KindIndex::default();
    for (&id, info) in &meta.node_info {
        index
            .entry(info.kind.clone())
            .or_default()
            .insert((info.start_byte, info.preorder_index), id);
    }
    index
}

fn preorder_index(meta: &ASTMetadata, id: usize) -> usize {
    meta.node_info
        .get(&id)
        .map_or(usize::MAX, |info| info.preorder_index)
}

/// What one [`solve_with_hash_map`] run reads of the two trees as it maps pairs.
struct HashDescent<'m> {
    before_metadata: &'m ASTMetadata,
    after_metadata: &'m ASTMetadata,
    /// The reason recorded on a matched root, and on the descendants mapped in lockstep under it.
    root_reason: ASTMappingReason,
    descendant_reason: ASTMappingReason,
    /// For [`Self::vetoed`]'s positional counterparts, built on first use.
    before_by_kind: OnceCell<KindIndex>,
    after_by_kind: OnceCell<KindIndex>,
}

impl HashDescent<'_> {
    /// Whether the two subtrees are the same by kind and value.
    fn is_identical(&self, before_id: usize, after_id: usize) -> bool {
        self.before_metadata
            .node_to_kind_and_value_hash
            .get(&before_id)
            .is_some_and(|hash| {
                self.after_metadata
                    .node_to_kind_and_value_hash
                    .get(&after_id)
                    == Some(hash)
            })
    }

    /// The operation and cost of mapping `before_id` to `after_id` on their own, descendants aside.
    fn classify(&self, before_id: usize, after_id: usize) -> (ASTMappingOperation, u64) {
        if self.is_identical(before_id, after_id) {
            return (ASTMappingOperation::Identical, 0);
        }
        // As in `apted::common::classify_match`, `Update` is a leaf's own value. An interior node
        // differs only through descendants that carry their own cost; labelling it `Update` would
        // turn one renamed leaf into a mismatch at every ancestor.
        if self.before_metadata.is_leaf(before_id) && self.after_metadata.is_leaf(after_id) {
            return (ASTMappingOperation::Update, crate::diff::COST_UPDATE);
        }
        let owned_text = |meta: &ASTMetadata, id: usize| {
            meta.node_info.get(&id).map(|info| info.owned_text_hash)
        };
        if owned_text(self.before_metadata, before_id) != owned_text(self.after_metadata, after_id)
        {
            // Its own gap text differs, which no descendant entry carries (see `operation_cost`).
            (
                ASTMappingOperation::MatchButNotIdentical,
                crate::diff::COST_UPDATE,
            )
        } else {
            (ASTMappingOperation::MatchButNotIdentical, 0)
        }
    }

    /// The operation of a *descendant* of a hash-matched pair, where equal hashes can still hide a
    /// whitespace-only leaf text difference (the hashes skip all-whitespace gaps - XML
    /// `CharData`): such a leaf is an `Update`, and an internal node whose subtree contains one is
    /// `MatchButNotIdentical` (settings-example-xml). Anything else stays `Identical`.
    fn classify_descendant(
        &self,
        before_id: usize,
        after_id: usize,
        memo: &mut rustc_hash::FxHashMap<usize, bool>,
    ) -> (ASTMappingOperation, u64) {
        // The downgrade below applies only to kind-and-value-identical pairs (the first hash
        // run, where equal hashes can still hide a whitespace-only leaf text difference). A
        // kind-only pair (the second run) keeps the plain classification: there the value differs
        // visibly and the old labels are the corpus convention.
        if !self.is_identical(before_id, after_id) {
            return self.classify(before_id, after_id);
        }
        let (Some(b), Some(a)) = (
            self.before_metadata.node_info.get(&before_id),
            self.after_metadata.node_info.get(&after_id),
        ) else {
            return self.classify(before_id, after_id);
        };
        if b.children.is_empty() && a.children.is_empty() {
            return if b.text == a.text {
                (ASTMappingOperation::Identical, 0)
            } else {
                (ASTMappingOperation::Update, crate::diff::COST_UPDATE)
            };
        }
        if crate::diff::nodes::subtree_leaf_text_differs(
            before_id,
            after_id,
            self.before_metadata,
            self.after_metadata,
            memo,
        ) {
            (ASTMappingOperation::MatchButNotIdentical, 0)
        } else {
            (ASTMappingOperation::Identical, 0)
        }
    }

    /// Maps `before_node` to `after_node` and their subtrees in lockstep. Every pair it maps, root
    /// and descendants, goes into `mapped` for `FreeBuckets::remove`.
    fn map_pair(
        &self,
        diff: &mut ASTDiff,
        mapped: &mut Vec<(usize, usize)>,
        before_node: tree_sitter::Node,
        after_node: tree_sitter::Node,
    ) {
        let (operation, cost) = self.classify(before_node.id(), after_node.id());
        mapped.push((before_node.id(), after_node.id()));
        diff.add_mapping(
            before_node.id(),
            after_node.id(),
            ASTMapping {
                cost,
                operation,
                reason: self.root_reason,
            },
        );

        // Nodes whose own children were reordered; their ancestors are downgraded afterwards.
        let mut reordered_ids: Vec<usize> = Vec::new();
        let mut memo = rustc_hash::FxHashMap::default();
        let mut stack = vec![(before_node, after_node)];
        while let Some((before_parent, after_parent)) = stack.pop() {
            let (pairs, reordered) = pair_children_for_descent(
                before_parent,
                after_parent,
                self.before_metadata,
                self.after_metadata,
            );

            // The parent's mapping is already recorded, so patch it. A pure reorder is not a no-op:
            // the ground truth records it as `MatchButNotIdentical` at `COST_UPDATE`.
            if reordered {
                if let Some(mapping) = diff
                    .mapping
                    .get_mut(&(before_parent.id(), after_parent.id()))
                {
                    mapping.reason = ASTMappingReason::FullyMappingSubtrees;
                    mapping.operation = ASTMappingOperation::MatchButNotIdentical;
                    mapping.cost = crate::diff::COST_UPDATE;
                }
                reordered_ids.push(before_parent.id());
            }

            for (before_child, after_child) in pairs {
                // Either side may already be decided: the kind-only run descends through subtrees
                // the kind-and-value run already matched inside, and `add_mapping` would silently
                // overwrite the earlier partner.
                if diff.before_node_map.contains_key(&before_child.id())
                    || diff.after_node_map.contains_key(&after_child.id())
                {
                    continue;
                }
                let (operation, cost) =
                    self.classify_descendant(before_child.id(), after_child.id(), &mut memo);
                mapped.push((before_child.id(), after_child.id()));
                diff.add_mapping(
                    before_child.id(),
                    after_child.id(),
                    ASTMapping {
                        cost,
                        operation,
                        reason: self.descendant_reason,
                    },
                );
                stack.push((before_child, after_child));
            }
        }

        for reordered_id in reordered_ids {
            self.mark_ancestors_changed(diff, reordered_id, before_node.id());
        }
    }

    /// A container is not a no-op if anything inside it was reordered: every `Identical` ancestor
    /// of `reordered_id`, up to `root_id`, becomes `MatchButNotIdentical`. The ancestors keep their
    /// reason: only the reordered container itself reordered.
    fn mark_ancestors_changed(&self, diff: &mut ASTDiff, reordered_id: usize, root_id: usize) {
        let mut current = reordered_id;
        while let Some(&parent_id) = self.before_metadata.node_to_parent.get(&current) {
            let Some(&after_parent_id) = diff.before_node_map.get(&parent_id) else {
                break;
            };
            if let Some(mapping) = diff.mapping.get_mut(&(parent_id, after_parent_id))
                && mapping.operation == ASTMappingOperation::Identical
            {
                mapping.operation = ASTMappingOperation::MatchButNotIdentical;
                mapping.cost = crate::diff::COST_UPDATE;
            }
            if parent_id == root_id {
                break;
            }
            current = parent_id;
        }
    }

    /// What the lockstep descent from a root pair would cost ([`Self::classify`] over every pair
    /// `pair_children_for_descent` makes): how far two same-shaped subtrees differ in content.
    fn descent_cost(&self, before_node: tree_sitter::Node, after_node: tree_sitter::Node) -> u64 {
        if self.is_identical(before_node.id(), after_node.id()) {
            return 0;
        }
        let mut total = self.classify(before_node.id(), after_node.id()).1;
        let mut stack = vec![(before_node, after_node)];
        while let Some((before_parent, after_parent)) = stack.pop() {
            let (pairs, _) = pair_children_for_descent(
                before_parent,
                after_parent,
                self.before_metadata,
                self.after_metadata,
            );
            for (before_child, after_child) in pairs {
                total += self.classify(before_child.id(), after_child.id()).1;
                stack.push((before_child, after_child));
            }
        }
        total
    }

    /// Whether a shape-only pair is refused: on either side, the same-kind node where the other one
    /// lands under the shift is free and more alike in content. Its own counterpart lost its shape
    /// to an edit, and a far twin of the old shape took its place
    /// (`css-madmaxms-theme-obsidian-2-add-gnome-44-and-a-few-changes`: a rule that gained a
    /// selector, and a new rule 400 lines down with the old one's shape).
    fn vetoed(
        &self,
        diff: &ASTDiff,
        anchors: &ShiftAnchors,
        before_node: tree_sitter::Node,
        after_node: tree_sitter::Node,
    ) -> bool {
        if self.is_identical(before_node.id(), after_node.id()) {
            return false;
        }
        let similarity = |before_id: usize, after_id: usize| {
            entry_similarity(
                self.before_metadata,
                before_id,
                self.after_metadata,
                after_id,
            )
        };
        let pair = similarity(before_node.id(), after_node.id());

        // Where the before node lands on the after side.
        let after_byte =
            before_node.start_byte() as i64 + shift_at(anchors, before_node.start_byte());
        let after_index = self
            .after_by_kind
            .get_or_init(|| kind_index(self.after_metadata));
        if let Some(counterpart) = nearest_of_kind(after_index, before_node.kind(), after_byte)
            && counterpart != after_node.id()
            && !diff.after_node_map.contains_key(&counterpart)
            && similarity(before_node.id(), counterpart) > pair
        {
            return true;
        }

        // Where the after node comes from on the before side: the inverse of the shift of the
        // last anchor that lands above it.
        let inverse = anchors
            .iter()
            .rev()
            .find(|&(&byte, &shift)| byte as i64 + shift <= after_node.start_byte() as i64)
            .map_or(0, |(_, &shift)| shift);
        let before_byte = after_node.start_byte() as i64 - inverse;
        let before_index = self
            .before_by_kind
            .get_or_init(|| kind_index(self.before_metadata));
        nearest_of_kind(before_index, after_node.kind(), before_byte).is_some_and(|counterpart| {
            counterpart != before_node.id()
                && !diff.before_node_map.contains_key(&counterpart)
                && similarity(counterpart, after_node.id()) > pair
        })
    }

    /// Pairs a bucket's free members all at once: cheapest content ([`Self::descent_cost`]) first;
    /// within one cost, in document order at the least distance from where each before node lands
    /// under the shift ([`ordered_assignment`]), and again for pairs that cross the ones taken (two
    /// same-shaped functions swapped). `None` when there are more before nodes than after nodes and
    /// neither content nor position tells them apart: the caller then picks per node.
    fn assign<'t>(
        &self,
        mut free_before: Vec<tree_sitter::Node<'t>>,
        mut free_after: Vec<tree_sitter::Node<'t>>,
        anchors: &ShiftAnchors,
    ) -> Option<Vec<(tree_sitter::Node<'t>, tree_sitter::Node<'t>)>> {
        free_before.sort_by_key(|n| preorder_index(self.before_metadata, n.id()));
        free_after.sort_by_key(|n| preorder_index(self.after_metadata, n.id()));
        let distance: Vec<Vec<u64>> = free_before
            .iter()
            .map(|b| {
                let expected = b.start_byte() as i64 + shift_at(anchors, b.start_byte());
                free_after
                    .iter()
                    .map(|a| (a.start_byte() as i64).abs_diff(expected))
                    .collect()
            })
            .collect();
        let content: Vec<Vec<u64>> = free_before
            .iter()
            .map(|&b| {
                free_after
                    .iter()
                    .map(|&a| self.descent_cost(b, a))
                    .collect()
            })
            .collect();
        let mut levels: Vec<u64> = content.iter().flatten().copied().collect();
        levels.sort_unstable();
        levels.dedup();
        if free_before.len() > free_after.len()
            && levels.len() == 1
            && !shifts_differ(&free_before, anchors)
        {
            return None;
        }

        let mut used_before = vec![false; free_before.len()];
        let mut used_after = vec![false; free_after.len()];
        let mut pairs = Vec::new();
        for level in levels {
            loop {
                let cell = |bi: usize, ai: usize| {
                    (!used_before[bi] && !used_after[ai] && content[bi][ai] == level)
                        .then_some(distance[bi][ai])
                };
                let cells: Vec<Vec<Option<u64>>> = (0..free_before.len())
                    .map(|bi| (0..free_after.len()).map(|ai| cell(bi, ai)).collect())
                    .collect();
                let round = ordered_assignment(&cells);
                if round.is_empty() {
                    break;
                }
                for (bi, ai) in round {
                    used_before[bi] = true;
                    used_after[ai] = true;
                    pairs.push((free_before[bi], free_after[ai]));
                }
            }
        }
        Some(pairs)
    }
}

/// The still-unmatched members of the buckets [`solve_with_hash_map`] has visited, per side and
/// hash. Each is built on its bucket's first visit by the filter the per-visit lists used (not in
/// the diff, in the node cache), keeping each member's index in the bucket, and loses a member when
/// `map_pair` maps it; nothing else maps a node there, and nothing unmaps one.
#[derive(Default)]
struct FreeBuckets<'t> {
    /// Free after members by `(start byte, index in after_hash_to_nodes' list)`.
    after: rustc_hash::FxHashMap<u64, BTreeMap<(usize, usize), tree_sitter::Node<'t>>>,
    after_key_of: rustc_hash::FxHashMap<usize, (u64, (usize, usize))>,
    /// Free before members by index in `bucket_of`'s list.
    before: rustc_hash::FxHashMap<u64, BTreeMap<usize, tree_sitter::Node<'t>>>,
    before_key_of: rustc_hash::FxHashMap<usize, (u64, usize)>,
}

/// Bucket size (either side) from which [`solve_with_hash_map`] keeps [`FreeBuckets`] rather than
/// filtering the bucket on each visit.
const FREE_BUCKETS_MIN_SIZE: usize = 16;

impl<'t> FreeBuckets<'t> {
    /// A large bucket's free members, and whether to pair them all at once. Listed only for that
    /// assignment, which `SEGMENT_SIMILARITY_MAX_CELLS` keeps small; otherwise both are empty and
    /// the caller picks with [`Self::nearest_after`].
    fn listed_for_assignment(
        &mut self,
        hash: u64,
        after_candidates: &[usize],
        bucket_of: &rustc_hash::FxHashMap<u64, Vec<usize>>,
        node_cache: &NodeCache<'t>,
        diff: &ASTDiff,
    ) -> (Vec<tree_sitter::Node<'t>>, Vec<tree_sitter::Node<'t>>, bool) {
        let free_after_count = self
            .after_bucket(hash, after_candidates, node_cache, diff)
            .len();
        let free_before_count = if free_after_count > 1 {
            self.before_bucket(hash, bucket_of, node_cache, diff).len()
        } else {
            0
        };
        let use_assignment = free_after_count > 1
            && free_before_count * free_after_count <= SEGMENT_SIMILARITY_MAX_CELLS;
        if use_assignment {
            (
                self.before[&hash].values().copied().collect(),
                self.after_in_bucket_order(hash),
                true,
            )
        } else {
            (Vec::new(), Vec::new(), false)
        }
    }

    /// No bucket kept yet, so nothing to tell about a mapping.
    fn is_empty(&self) -> bool {
        self.after.is_empty() && self.before.is_empty()
    }

    fn after_bucket(
        &mut self,
        hash: u64,
        candidates: &[usize],
        node_cache: &NodeCache<'t>,
        diff: &ASTDiff,
    ) -> &BTreeMap<(usize, usize), tree_sitter::Node<'t>> {
        let key_of = &mut self.after_key_of;
        self.after.entry(hash).or_insert_with(|| {
            let mut bucket = BTreeMap::new();
            for (index, id) in candidates.iter().enumerate() {
                if diff.after_node_map.contains_key(id) {
                    continue;
                }
                if let Some(&node) = node_cache.after.get(id) {
                    let key = (node.start_byte(), index);
                    bucket.insert(key, node);
                    key_of.insert(*id, (hash, key));
                }
            }
            bucket
        })
    }

    fn before_bucket(
        &mut self,
        hash: u64,
        bucket_of: &rustc_hash::FxHashMap<u64, Vec<usize>>,
        node_cache: &NodeCache<'t>,
        diff: &ASTDiff,
    ) -> &BTreeMap<usize, tree_sitter::Node<'t>> {
        let key_of = &mut self.before_key_of;
        self.before.entry(hash).or_insert_with(|| {
            let mut bucket = BTreeMap::new();
            for (index, id) in bucket_of.get(&hash).into_iter().flatten().enumerate() {
                if diff.before_node_map.contains_key(id) {
                    continue;
                }
                if let Some(&node) = node_cache.before.get(id) {
                    bucket.insert(index, node);
                    key_of.insert(*id, (hash, index));
                }
            }
            bucket
        })
    }

    /// The free after members of a built bucket, in the bucket's own order.
    fn after_in_bucket_order(&self, hash: u64) -> Vec<tree_sitter::Node<'t>> {
        let mut members: Vec<_> = self.after[&hash]
            .iter()
            .map(|(&(_, index), &node)| (index, node))
            .collect();
        members.sort_unstable_by_key(|&(index, _)| index);
        members.into_iter().map(|(_, node)| node).collect()
    }

    /// The free after member of a built bucket whose start is nearest `byte`, the earliest in the
    /// bucket's order on a tie: what `min_by_key` over the bucket-ordered list picked.
    fn nearest_after(&self, hash: u64, byte: usize) -> Option<tree_sitter::Node<'t>> {
        let bucket = self.after.get(&hash)?;
        // The earliest-listed member at the nearest start at or before `byte`.
        let at_or_before = bucket
            .range(..=(byte, usize::MAX))
            .next_back()
            .and_then(|(&(start, _), _)| bucket.range((start, 0)..).next());
        let later = bucket.range((byte + 1, 0)..).next();
        match (at_or_before, later) {
            (Some((&(s1, i1), &n1)), Some((&(s2, i2), &n2))) => {
                let (d1, d2) = (byte - s1, s2 - byte);
                Some(if d1 < d2 || (d1 == d2 && i1 < i2) {
                    n1
                } else {
                    n2
                })
            }
            (Some((_, &n)), None) | (None, Some((_, &n))) => Some(n),
            (None, None) => None,
        }
    }

    fn remove(&mut self, before_id: usize, after_id: usize) {
        if let Some((hash, key)) = self.before_key_of.remove(&before_id)
            && let Some(bucket) = self.before.get_mut(&hash)
        {
            bucket.remove(&key);
        }
        if let Some((hash, key)) = self.after_key_of.remove(&after_id)
            && let Some(bucket) = self.after.get_mut(&hash)
        {
            bucket.remove(&key);
        }
    }
}

/// The order-preserving pairing of `costs`' rows with its columns (both in document order) with
/// the most pairs, then the least total cost; `None` cells may not pair. On a tie, earlier columns
/// (rows) are used. Order-preserving because twins keep their order more often than not: before
/// any shift is known, raw offsets make a later twin nearer an earlier one's counterpart
/// (`typescript-refactor-interface`: an interface added above two identical class bodies).
fn ordered_assignment(costs: &[Vec<Option<u64>>]) -> Vec<(usize, usize)> {
    let n = costs.len();
    let m = costs.first().map_or(0, Vec::len);
    let better = |x: (usize, u64), y: (usize, u64)| x.0 > y.0 || (x.0 == y.0 && x.1 < y.1);
    // best[i][j]: (pairs, cost) of the best pairing within the first `i` rows and `j` columns.
    let mut best = vec![vec![(0usize, 0u64); m + 1]; n + 1];
    for i in 1..=n {
        for j in 1..=m {
            let mut cell = best[i - 1][j];
            if better(best[i][j - 1], cell) {
                cell = best[i][j - 1];
            }
            if let Some(cost) = costs[i - 1][j - 1] {
                let (pairs, total) = best[i - 1][j - 1];
                let take = (pairs + 1, total.saturating_add(cost));
                if better(take, cell) {
                    cell = take;
                }
            }
            best[i][j] = cell;
        }
    }
    let (mut i, mut j) = (n, m);
    let mut pairs = Vec::new();
    while i > 0 && j > 0 {
        if best[i][j - 1] == best[i][j] {
            j -= 1;
        } else if best[i - 1][j] == best[i][j] {
            i -= 1;
        } else {
            pairs.push((i - 1, j - 1));
            i -= 1;
            j -= 1;
        }
    }
    pairs.reverse();
    pairs
}

/// Pairs two matched parents' children for the lockstep descent, and reports whether a
/// commutative container's children were reordered.
///
/// Ordinary parents pair positionally, dropping kind mismatches: equal hashes computed in document
/// order imply positional correspondence. A `nodes::is_commutative_container` hashes its children
/// unordered, so its children pair by hash: kind-and-value first, then kind-only for what is left
/// (a kind-only hash outer match allows values to differ). Kind-only alone would pair differently
/// named identifiers arbitrarily and hide a real reorder.
///
/// Ties go to the nearest sibling index, not byte offset: an edit before the parents shifts every
/// offset inside them, and a shifted neighbouring comma can be closer than the right one.
pub(crate) fn pair_children_for_descent<'a>(
    before_parent: tree_sitter::Node<'a>,
    after_parent: tree_sitter::Node<'a>,
    before_metadata: &ASTMetadata,
    after_metadata: &ASTMetadata,
) -> (Vec<(tree_sitter::Node<'a>, tree_sitter::Node<'a>)>, bool) {
    let mut before_cursor = before_parent.walk();
    let mut after_cursor = after_parent.walk();

    let language = before_metadata.language;
    if !crate::diff::nodes::is_commutative_container(before_parent.kind(), &language) {
        let pairs = before_parent
            .children(&mut before_cursor)
            .zip(after_parent.children(&mut after_cursor))
            .filter(|(b, a)| b.kind() == a.kind())
            .collect();
        return (pairs, false);
    }
    let before_children: Vec<_> = before_parent.children(&mut before_cursor).collect();
    let after_children: Vec<_> = after_parent.children(&mut after_cursor).collect();

    // Both only looked up, never iterated, so the hasher cannot affect the pairing.
    let index_by_hash = |children: &[tree_sitter::Node<'a>],
                         hash_map: &rustc_hash::FxHashMap<usize, u64>| {
        let mut by_hash: rustc_hash::FxHashMap<u64, Vec<(usize, tree_sitter::Node<'a>)>> =
            rustc_hash::FxHashMap::default();
        for (index, &child) in children.iter().enumerate() {
            let hash = hash_map.get(&child.id()).copied().unwrap_or(0);
            by_hash.entry(hash).or_default().push((index, child));
        }
        by_hash
    };
    let after_by_kv = index_by_hash(&after_children, &after_metadata.node_to_kind_and_value_hash);
    let after_by_ko = index_by_hash(&after_children, &after_metadata.node_to_kind_only_hash);

    let mut used = rustc_hash::FxHashSet::default();
    let mut pairs = Vec::new();
    let mut reordered = false;
    let mut unmatched_before: Vec<(usize, tree_sitter::Node<'a>)> = Vec::new();

    for (before_index, before_child) in before_children.into_iter().enumerate() {
        let kv_hash = before_metadata
            .node_to_kind_and_value_hash
            .get(&before_child.id())
            .copied()
            .unwrap_or(0);
        let found = after_by_kv
            .get(&kv_hash)
            .and_then(|candidates| {
                candidates
                    .iter()
                    .filter(|(_, c)| !used.contains(&c.id()) && c.kind() == before_child.kind())
                    .min_by_key(|(after_index, _)| after_index.abs_diff(before_index))
            })
            .copied();
        match found {
            Some((after_index, best)) => {
                used.insert(best.id());
                if after_index != before_index {
                    reordered = true;
                }
                pairs.push((before_child, best));
            }
            None => unmatched_before.push((before_index, before_child)),
        }
    }

    // Kind-only fallback for what the exact tier left.
    for (before_index, before_child) in unmatched_before {
        let ko_hash = before_metadata
            .node_to_kind_only_hash
            .get(&before_child.id())
            .copied()
            .unwrap_or(0);
        let Some(candidates) = after_by_ko.get(&ko_hash) else {
            continue;
        };
        let Some(&(after_index, best)) = candidates
            .iter()
            .filter(|(_, c)| !used.contains(&c.id()) && c.kind() == before_child.kind())
            .min_by_key(|(after_index, _)| after_index.abs_diff(before_index))
        else {
            continue;
        };
        used.insert(best.id());
        if after_index != before_index {
            reordered = true;
        }
        pairs.push((before_child, best));
    }

    (pairs, reordered)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::code::Language;
    use crate::test::helper::find_first_of_kind;

    #[test]
    fn build_extended_node_list_always_includes_reference_nodes_regardless_of_size() {
        let code = Code::from_string("fn f() {}\n", &Language::Rust);
        let metadata = metadata_of(&code);
        let config = NodeSelectionConfig {
            min_depth: 0,
            min_subtree_size: usize::MAX,
        };
        let list = build_extended_node_list(&metadata, &config);

        let root = code.ast.as_ref().unwrap().root_node();
        let function_item = find_first_of_kind(root, "function_item").unwrap();
        assert!(
            list.contains(&function_item.id()),
            "a reference node must be included even though it's far smaller than min_subtree_size"
        );
    }

    #[test]
    fn build_extended_node_list_excludes_small_non_reference_nodes() {
        let code = Code::from_string("fn f() { let x = 1; }\n", &Language::Rust);
        let metadata = metadata_of(&code);
        let config = NodeSelectionConfig {
            min_depth: 0,
            min_subtree_size: usize::MAX,
        };
        let list = build_extended_node_list(&metadata, &config);

        let root = code.ast.as_ref().unwrap().root_node();
        let let_decl = find_first_of_kind(root, "let_declaration").unwrap();
        assert!(
            !list.contains(&let_decl.id()),
            "a small, non-reference node must be excluded when it can't meet the size threshold"
        );
    }

    #[test]
    fn build_extended_node_list_includes_non_reference_nodes_above_the_size_threshold() {
        let code = Code::from_string("fn f() { let x = 1; }\n", &Language::Rust);
        let metadata = metadata_of(&code);
        let config = NodeSelectionConfig {
            min_depth: 0,
            min_subtree_size: 1,
        };
        let list = build_extended_node_list(&metadata, &config);

        let root = code.ast.as_ref().unwrap().root_node();
        let let_decl = find_first_of_kind(root, "let_declaration").unwrap();
        assert!(
            list.contains(&let_decl.id()),
            "a low enough min_subtree_size must let ordinary, non-reference nodes in too"
        );
    }

    #[test]
    fn build_extended_node_list_sorts_by_subtree_size_descending() {
        let code = Code::from_string("fn f() { let x = 1; }\nfn g() {}\n", &Language::Rust);
        let metadata = metadata_of(&code);
        let config = NodeSelectionConfig {
            min_depth: 0,
            min_subtree_size: usize::MAX,
        };
        let list = build_extended_node_list(&metadata, &config);

        let sizes: Vec<usize> = list
            .iter()
            .map(|id| metadata.node_to_subtree_size.get(id).copied().unwrap_or(0))
            .collect();
        let mut sorted_desc = sizes.clone();
        sorted_desc.sort_by(|a, b| b.cmp(a));
        assert_eq!(
            sizes, sorted_desc,
            "list must be sorted by subtree size descending"
        );
    }

    #[test]
    fn pair_children_for_descent_zips_positionally_and_drops_mismatched_kinds() {
        let before = Code::from_string("fn f() { let x = 1; let y = 2; }\n", &Language::Rust);
        let after = Code::from_string("fn f() { let x = 1; return; }\n", &Language::Rust);
        let before_metadata = metadata_of(&before);
        let after_metadata = metadata_of(&after);

        let before_root = before.ast.as_ref().unwrap().root_node();
        let after_root = after.ast.as_ref().unwrap().root_node();
        let before_block = find_first_of_kind(before_root, "block").unwrap();
        let after_block = find_first_of_kind(after_root, "block").unwrap();

        let (pairs, reordered) =
            pair_children_for_descent(before_block, after_block, &before_metadata, &after_metadata);

        assert!(
            !reordered,
            "a block is not a commutative container - reordered must always be false"
        );
        assert!(
            pairs.iter().all(|(b, a)| b.kind() == a.kind()),
            "every returned pair must share a kind - the positional zip filters out kind mismatches: {:?}",
            pairs
                .iter()
                .map(|(b, a)| (b.kind(), a.kind()))
                .collect::<Vec<_>>()
        );
        assert!(
            pairs
                .iter()
                .any(|(b, a)| b.kind() == "let_declaration" && a.kind() == "let_declaration"),
            "the first, still-matching let_declaration must still be paired"
        );
    }

    #[test]
    fn pair_children_for_descent_detects_reordering_in_a_commutative_container() {
        let before = Code::from_string("use std::{a, b, c};\n", &Language::Rust);
        let after = Code::from_string("use std::{c, a, b};\n", &Language::Rust);
        let before_metadata = metadata_of(&before);
        let after_metadata = metadata_of(&after);

        let before_root = before.ast.as_ref().unwrap().root_node();
        let after_root = after.ast.as_ref().unwrap().root_node();
        let before_use_list = find_first_of_kind(before_root, "use_list").unwrap();
        let after_use_list = find_first_of_kind(after_root, "use_list").unwrap();

        let (pairs, reordered) = pair_children_for_descent(
            before_use_list,
            after_use_list,
            &before_metadata,
            &after_metadata,
        );

        assert!(
            reordered,
            "identical identifiers reshuffled inside a commutative container must be detected as reordered"
        );
        assert_eq!(
            pairs.len(),
            7,
            "every child must still be paired despite the reorder"
        );
    }

    #[test]
    fn pair_children_for_descent_reports_no_reorder_when_nothing_moved() {
        let before = Code::from_string("use std::{a, b, c};\n", &Language::Rust);
        let after = Code::from_string("use std::{a, b, c};\n", &Language::Rust);
        let before_metadata = metadata_of(&before);
        let after_metadata = metadata_of(&after);

        let before_root = before.ast.as_ref().unwrap().root_node();
        let after_root = after.ast.as_ref().unwrap().root_node();
        let before_use_list = find_first_of_kind(before_root, "use_list").unwrap();
        let after_use_list = find_first_of_kind(after_root, "use_list").unwrap();

        let (_, reordered) = pair_children_for_descent(
            before_use_list,
            after_use_list,
            &before_metadata,
            &after_metadata,
        );

        assert!(
            !reordered,
            "an unchanged commutative container must not be flagged as reordered"
        );
    }

    #[test]
    fn pair_children_for_descent_pairs_reordered_children_by_value_not_by_position() {
        let before = Code::from_string("use std::{a, b, c};\n", &Language::Rust);
        let after = Code::from_string("use std::{c, a, b};\n", &Language::Rust);
        let before_metadata = metadata_of(&before);
        let after_metadata = metadata_of(&after);
        let before_use_list =
            find_first_of_kind(before.ast.as_ref().unwrap().root_node(), "use_list").unwrap();
        let after_use_list =
            find_first_of_kind(after.ast.as_ref().unwrap().root_node(), "use_list").unwrap();

        let (pairs, _) = pair_children_for_descent(
            before_use_list,
            after_use_list,
            &before_metadata,
            &after_metadata,
        );

        for (b, a) in &pairs {
            assert_eq!(
                b.utf8_text(before.contents.as_bytes()).unwrap(),
                a.utf8_text(after.contents.as_bytes()).unwrap()
            );
        }
    }

    /// `rust-firefox-webrenderer-borders`: an edit earlier in the file shifts every byte offset
    /// inside the matched parents.
    #[test]
    fn pair_children_for_descent_breaks_ties_by_sibling_index_not_byte_offset() {
        let before = Code::from_string("use std::{a, a, a};\n", &Language::Rust);
        let after = Code::from_string("//\nuse std::{a, a, a};\n", &Language::Rust);
        let before_metadata = metadata_of(&before);
        let after_metadata = metadata_of(&after);
        let before_use_list =
            find_first_of_kind(before.ast.as_ref().unwrap().root_node(), "use_list").unwrap();
        let after_use_list =
            find_first_of_kind(after.ast.as_ref().unwrap().root_node(), "use_list").unwrap();

        let (pairs, reordered) = pair_children_for_descent(
            before_use_list,
            after_use_list,
            &before_metadata,
            &after_metadata,
        );

        assert!(!reordered);
        for (b, a) in &pairs {
            assert_eq!(
                b.start_byte() - before_use_list.start_byte(),
                a.start_byte() - after_use_list.start_byte()
            );
        }
    }

    /// `javascript-microsoft-typescript-broken-js-remove-string-fragment`: text removed above a
    /// pair of identical functions shifts both, by more than half a function, so the second one's
    /// raw offset sits nearer the first one's. The matched function above them carries the shift.
    #[test]
    fn identical_twins_pair_by_their_shifted_position_not_their_raw_offset() {
        let twin = "fn f() { a(1); }\n";
        let anchor = "fn h() { q(1, 2, 3); r(4, 5, 6); s(7, 8, 9); }\n";
        let before = Code::from_string(
            &format!("// a comment that the change removes\n{anchor}{twin}{twin}"),
            &Language::Rust,
        );
        let after = Code::from_string(&format!("{anchor}{twin}{twin}"), &Language::Rust);
        let node_cache = NodeCache::build(&before, &after);
        let mut diff = ASTDiff::default();

        crate::diff::solve_hash_descent::solve(
            &crate::diff::PassCtx::new(&before, &after, &node_cache),
            &mut diff,
        );

        let functions = |code: &Code| {
            let root = code.ast.as_ref().unwrap().root_node();
            let mut cursor = root.walk();
            root.children(&mut cursor)
                .filter(|n| n.kind() == "function_item")
                .map(|n| n.id())
                .collect::<Vec<_>>()
        };
        let (before_fns, after_fns) = (functions(&before), functions(&after));
        for i in 0..3 {
            assert_eq!(
                diff.before_node_map.get(&before_fns[i]),
                Some(&after_fns[i]),
                "function {i} pairs with its own counterpart"
            );
        }
    }

    /// Twins keep their order: a crossing pairing is never chosen, however cheap.
    #[test]
    fn ordered_assignment_preserves_order_and_skips_the_farthest_surplus() {
        let some = |rows: &[&[u64]]| -> Vec<Vec<Option<u64>>> {
            rows.iter()
                .map(|row| row.iter().map(|&c| Some(c)).collect())
                .collect()
        };
        assert_eq!(
            ordered_assignment(&some(&[&[5, 1], &[1, 5]])),
            vec![(0, 0), (1, 1)]
        );
        assert_eq!(ordered_assignment(&some(&[&[9, 0, 9]])), vec![(0, 1)]);
        assert_eq!(ordered_assignment(&some(&[&[9], &[0], &[9]])), vec![(1, 0)]);
        assert_eq!(ordered_assignment(&some(&[&[3, 3]])), vec![(0, 0)]);
        // Of two crossing pairs only one is taken, the cheaper; a `None` cell never pairs.
        assert_eq!(
            ordered_assignment(&[vec![None, Some(7)], vec![Some(1), None]]),
            vec![(1, 0)]
        );
    }

    #[test]
    fn shift_at_reads_the_anchor_above_and_zero_above_the_first() {
        let anchors: ShiftAnchors = [(10, 5), (20, -3)].into_iter().collect();
        assert_eq!(shift_at(&anchors, 5), 0);
        assert_eq!(shift_at(&anchors, 10), 5);
        assert_eq!(shift_at(&anchors, 19), 5);
        assert_eq!(shift_at(&anchors, 25), -3);
    }

    /// Two same-shaped functions swapped, each edited: the shape-only tier pairs each with the
    /// one its content matches, not the one at its position.
    #[test]
    fn same_shaped_twins_pair_by_content_before_position() {
        let before = Code::from_string("fn a() { x(1); }\nfn b() { y(2); }\n", &Language::Rust);
        // The new `c` keeps the two files' roots from sharing a shape.
        let after = Code::from_string(
            "fn b() { y(3); }\nfn a() { x(4); }\nfn c() {}\n",
            &Language::Rust,
        );
        let node_cache = NodeCache::build(&before, &after);
        let mut diff = ASTDiff::default();

        crate::diff::solve_hash_descent::solve(
            &crate::diff::PassCtx::new(&before, &after, &node_cache),
            &mut diff,
        );

        let functions = |code: &Code| {
            let root = code.ast.as_ref().unwrap().root_node();
            let mut cursor = root.walk();
            root.children(&mut cursor)
                .filter(|n| n.kind() == "function_item")
                .map(|n| n.id())
                .collect::<Vec<_>>()
        };
        let (before_fns, after_fns) = (functions(&before), functions(&after));
        assert_eq!(
            diff.before_node_map.get(&before_fns[0]),
            Some(&after_fns[1])
        );
        assert_eq!(
            diff.before_node_map.get(&before_fns[1]),
            Some(&after_fns[0])
        );
    }

    /// `css-madmaxms-theme-obsidian-2-add-gnome-44-and-a-few-changes`: a rule that gains a
    /// selector loses its shape, and a new rule further down has the old one. The shape-only
    /// pairing is refused, because the rule where the old one stands is more alike.
    #[test]
    fn a_shape_twin_is_refused_when_the_rule_in_place_is_more_alike() {
        let before = Code::from_string(
            ".menu .arrow:ltr { border-radius: 0 5px 5px 0; }\n.menu .arrow:rtl { border-radius: 5px 0 0 5px; }\n",
            &Language::CSS,
        );
        let after = Code::from_string(
            ".menu .arrow:ltr, .menu .tip:ltr { border-radius: 0 5px 5px 0; }\n.menu .arrow:rtl, .menu .tip:rtl { border-radius: 5px 0 0 5px; }\n.panel { color: red; }\n.menu .toggle:rtl { border-radius: 0 5px 5px 0; }\n",
            &Language::CSS,
        );
        let node_cache = NodeCache::build(&before, &after);
        let mut diff = ASTDiff::default();

        crate::diff::solve_hash_descent::solve(
            &crate::diff::PassCtx::new(&before, &after, &node_cache),
            &mut diff,
        );

        let rules = |code: &Code| {
            let root = code.ast.as_ref().unwrap().root_node();
            let mut cursor = root.walk();
            root.children(&mut cursor)
                .filter(|n| n.kind() == "rule_set")
                .map(|n| n.id())
                .collect::<Vec<_>>()
        };
        let (before_rules, after_rules) = (rules(&before), rules(&after));
        assert_ne!(
            diff.before_node_map.get(&before_rules[0]),
            Some(&after_rules[3])
        );
    }
}
