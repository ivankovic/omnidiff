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
//! Pre-matching passes that pin obvious pairs before the general search runs: identical statement
//! siblings, identical if-chain clauses wherever they moved in the chain, and locals that are
//! unique by name.

use super::*;

/// Minimum direct-child count worth pre-matching via [`prematch_identical_statement_siblings`].
/// Far below `FLAT_MIN_CHILDREN` because that pass never commits a non-match.
pub(crate) const STATEMENT_PREMATCH_MIN_CHILDREN: usize = 4;

/// `(child count, id)` of the widest `nodes::is_statement_sequence_body` node at the shallowest
/// depth that has one, `root_id` included. Not `node_to_widest_subtree_node`, which is
/// kind-agnostic and can pick a wider but irrelevant node.
pub(crate) fn widest_statement_sequence_body(
    root_id: usize,
    meta: &ASTMetadata,
) -> Option<(usize, usize)> {
    // Shallowest, not widest overall: a nested loop body is the same kind as the function body,
    // and may be wider on one side only, pairing two unrelated sequences.
    let mut level = vec![root_id];
    while !level.is_empty() {
        let mut best: Option<(usize, usize)> = None;
        let mut next_level = Vec::new();
        for id in level {
            let Some(info) = meta.node_info.get(&id) else {
                continue;
            };
            if nodes::is_statement_sequence_body(&info.kind) {
                let count = info.children.len();
                if best.is_none_or(|(best_count, _)| count > best_count) {
                    best = Some((count, id));
                }
            } else {
                next_level.extend(info.children.iter().copied());
            }
        }
        if best.is_some() {
            return best;
        }
        level = next_level;
    }
    None
}

/// Pre-matches the byte-identical direct children of the two sides' statement-sequence bodies
/// (Myers over full hashes), so the scoped APTED call that follows indexes only the rest.
///
/// Unlike [`resolve_flat_tree_pair`] it emits only identical matches and leaves every other
/// child untouched: in a body of 10-40 statements the few that differ deserve a real APTED
/// resolution, not a committed delete/insert.
pub(crate) fn prematch_identical_statement_siblings(
    before_id: usize,
    after_id: usize,
    before_meta: &ASTMetadata,
    after_meta: &ASTMetadata,
    source: &'static str,
    diff: &mut ASTDiff,
) {
    let Some((before_count, before_flat)) = widest_statement_sequence_body(before_id, before_meta)
    else {
        return;
    };
    let Some((after_count, after_flat)) = widest_statement_sequence_body(after_id, after_meta)
    else {
        return;
    };
    if before_count < STATEMENT_PREMATCH_MIN_CHILDREN
        || after_count < STATEMENT_PREMATCH_MIN_CHILDREN
    {
        return;
    }

    let Some(before_info) = before_meta.node_info.get(&before_flat) else {
        return;
    };
    let Some(after_info) = after_meta.node_info.get(&after_flat) else {
        return;
    };
    let before_children: Vec<usize> = before_info
        .children
        .iter()
        .copied()
        .filter(|id| !diff.before_node_map.contains_key(id))
        .collect();
    let after_children: Vec<usize> = after_info
        .children
        .iter()
        .copied()
        .filter(|id| !diff.after_node_map.contains_key(id))
        .collect();
    if before_children.is_empty() || after_children.is_empty() {
        return;
    }

    let before_hashes: Vec<u64> = before_children
        .iter()
        .map(|&id| before_meta.node_to_full_hash.get(&id).copied().unwrap_or(0))
        .collect();
    let after_hashes: Vec<u64> = after_children
        .iter()
        .map(|&id| after_meta.node_to_full_hash.get(&id).copied().unwrap_or(0))
        .collect();

    let Some(pairs) = myers_lcs(&before_hashes, &after_hashes, FLAT_MAX_EDIT) else {
        return;
    };
    for (bi, ai) in pairs {
        emit_identical_subtree(
            before_children[bi],
            after_children[ai],
            before_meta,
            after_meta,
            source,
            diff,
        );
    }
}

/// Buckets every not-yet-mapped node under `node_id` (inclusive) by
/// `nodes::local_identity_name`. It descends into nested functions on purpose: two same-named
/// locals in different scopes then disqualify the name, which keeps uniqueness strict.
pub(crate) fn collect_local_identities(
    node_id: usize,
    meta: &ASTMetadata,
    node_map: &rustc_hash::FxHashMap<usize, usize>,
    language: &Language,
    groups: &mut rustc_hash::FxHashMap<(&'static str, String), Vec<usize>>,
) {
    if node_map.contains_key(&node_id) {
        return;
    }
    let Some(info) = meta.node_info.get(&node_id) else {
        return;
    };
    if let Some(key) = nodes::local_identity_name(node_id, meta, language) {
        groups.entry(key).or_default().push(node_id);
    }
    for &child_id in &info.children {
        collect_local_identities(child_id, meta, node_map, language, groups);
    }
}

/// Pre-matches locals (parameters, local variables, shell assignments; see
/// `nodes::local_identity_name`) whose name is unique on both sides, each through its own scoped
/// `for_nodes` call, so a changed body still gets `MatchButNotIdentical`.
///
/// Unit-cost APTED has no sense that "same name, shifted position" beats "same position,
/// different name", so an insertion mid-sequence often pairs locals by position. Ambiguous names
/// are left to APTED.
pub(crate) fn prematch_unique_named_locals(
    before_id: usize,
    after_id: usize,
    before_meta: &ASTMetadata,
    after_meta: &ASTMetadata,
    source: &'static str,
    diff: &mut ASTDiff,
) {
    let language = before_meta.language;
    if !nodes::has_local_identity_coverage(&language) {
        return;
    }

    let mut before_groups: rustc_hash::FxHashMap<(&'static str, String), Vec<usize>> =
        rustc_hash::FxHashMap::default();
    collect_local_identities(
        before_id,
        before_meta,
        &diff.before_node_map,
        &language,
        &mut before_groups,
    );
    if before_groups.is_empty() {
        return;
    }
    let mut after_groups: rustc_hash::FxHashMap<(&'static str, String), Vec<usize>> =
        rustc_hash::FxHashMap::default();
    collect_local_identities(
        after_id,
        after_meta,
        &diff.after_node_map,
        &language,
        &mut after_groups,
    );
    if after_groups.is_empty() {
        return;
    }

    let mut pairs: Vec<(usize, usize)> = before_groups
        .iter()
        .filter(|(_, ids)| ids.len() == 1)
        .filter_map(|(key, before_ids)| {
            let after_ids = after_groups.get(key)?;
            (after_ids.len() == 1).then(|| (before_ids[0], after_ids[0]))
        })
        .collect();
    // `HashMap` iteration order is not deterministic.
    pairs.sort_unstable_by_key(|&(b, _)| {
        before_meta
            .node_info
            .get(&b)
            .map(|i| i.preorder_index)
            .unwrap_or(usize::MAX)
    });

    for (before_child, after_child) in pairs {
        for_nodes(
            before_meta,
            after_meta,
            vec![before_child],
            vec![after_child],
            Algorithm::Apted,
            source,
            diff,
        );
    }
}

/// Pre-matches a replaced type: when a matched pair has a `dictionary_type` (`[K: V]`) on the
/// before side where the after side has a plain `user_type` (`T`), the value type `V` is what
/// survives - `[String: Any]` -> `Reading` pairs `Any` with `Reading` and deletes the key type
/// `String` (settings-example-swift). Without this the general APTED call slot-pairs the *first*
/// `user_type` (`String`) with `T` and deletes `V`.
pub(crate) fn prematch_type_replacement(
    before_id: usize,
    after_id: usize,
    before_meta: &ASTMetadata,
    after_meta: &ASTMetadata,
    source: &'static str,
    diff: &mut ASTDiff,
) {
    let unmapped_child_of_kind =
        |meta: &ASTMetadata,
         root: usize,
         kind: &str,
         mapped: &rustc_hash::FxHashMap<usize, usize>| {
            let info = meta.node_info.get(&root)?;
            info.children.iter().copied().find(|&child| {
                meta.node_info
                    .get(&child)
                    .is_some_and(|child_info| child_info.kind == kind)
                    && !mapped.contains_key(&child)
            })
        };
    // Both types must sit directly under the matched pair (a function's return type), and be
    // unmapped themselves.
    let (Some(before_dict), Some(after_type)) = (
        unmapped_child_of_kind(
            before_meta,
            before_id,
            "dictionary_type",
            &diff.before_node_map,
        ),
        unmapped_child_of_kind(after_meta, after_id, "user_type", &diff.after_node_map),
    ) else {
        return;
    };
    if diff.before_node_map.contains_key(&before_dict)
        || diff.after_node_map.contains_key(&after_type)
    {
        return;
    }
    // The value type is the last `user_type` child of `[K: V]`.
    let Some(info) = before_meta.node_info.get(&before_dict) else {
        return;
    };
    let Some(value_type) = info.children.iter().rev().copied().find(|&child| {
        before_meta
            .node_info
            .get(&child)
            .is_some_and(|child_info| child_info.kind == "user_type")
    }) else {
        return;
    };
    if diff.before_node_map.contains_key(&value_type) {
        return;
    }
    for_nodes(
        before_meta,
        after_meta,
        vec![value_type],
        vec![after_type],
        Algorithm::Apted,
        source,
        diff,
    );
}

/// A generic type replaced by an array of a built-in type pairs the type argument's identifier
/// with the array's element keyword: `List<Integer>` -> `int[]` matches `Integer` with `int`
/// (`MatchButNotIdentical`), while the `generic_type`/`array_type` wrappers themselves stay
/// deleted/inserted (settings-example-java). Runs after the pair's APTED call, only when that call
/// left the `generic_type` deleted and the `array_type` inserted. `SurvivingValue` is the
/// reason because the pair is cross-kind, which [`crate::diff::ASTDiff::is_valid`] accepts for it.
pub(crate) fn postmatch_generic_to_array_type(
    before_id: usize,
    after_id: usize,
    before_meta: &ASTMetadata,
    after_meta: &ASTMetadata,
    diff: &mut ASTDiff,
) {
    // Find a deleted `generic_type` under the before side and an inserted `array_type` under the
    // after side, at any depth.
    fn find_of_kind(
        meta: &ASTMetadata,
        root: usize,
        kind: &str,
        map: &rustc_hash::FxHashMap<usize, usize>,
    ) -> Option<usize> {
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            let Some(info) = meta.node_info.get(&id) else {
                continue;
            };
            if info.kind == kind && map.get(&id) == Some(&0) {
                return Some(id);
            }
            stack.extend(info.children.iter().copied());
        }
        None
    }
    let (Some(before_generic), Some(after_array)) = (
        find_of_kind(
            before_meta,
            before_id,
            "generic_type",
            &diff.before_node_map,
        ),
        find_of_kind(after_meta, after_id, "array_type", &diff.after_node_map),
    ) else {
        return;
    };
    // Only when the declaration keeps its name: `List<Integer> size` -> `int[] size` pairs the
    // type leaves, while a declaration replaced by another reads as removed and added, types
    // and all (java-genymobile-scrcpy-refactor-for-loop-in-a-function).
    let declarator_identifier = |meta: &ASTMetadata, type_id: usize| -> Option<usize> {
        let mut current = type_id;
        for _ in 0..4 {
            let parent = *meta.node_to_parent.get(&current)?;
            let info = meta.node_info.get(&parent)?;
            if let Some(declarator) = info.children.iter().copied().find(|&c| {
                meta.node_info
                    .get(&c)
                    .is_some_and(|ci| ci.kind.contains("declarator"))
            }) {
                return meta
                    .node_info
                    .get(&declarator)?
                    .children
                    .iter()
                    .copied()
                    .find(|&c| {
                        crate::diff::nodes::is_identifier_kind(
                            &meta
                                .node_info
                                .get(&c)
                                .map(|ci| ci.kind.clone())
                                .unwrap_or_default(),
                        )
                    });
            }
            current = parent;
        }
        None
    };
    let (Some(before_name), Some(after_name)) = (
        declarator_identifier(before_meta, before_generic),
        declarator_identifier(after_meta, after_array),
    ) else {
        return;
    };
    if diff.before_node_map.get(&before_name) != Some(&after_name) {
        return;
    }
    // The last type argument's identifier on the before side.
    let Some(generic_info) = before_meta.node_info.get(&before_generic) else {
        return;
    };
    let Some(args) = generic_info.children.iter().copied().find(|&c| {
        before_meta
            .node_info
            .get(&c)
            .is_some_and(|ci| ci.kind == "type_arguments")
    }) else {
        return;
    };
    let Some(args_info) = before_meta.node_info.get(&args) else {
        return;
    };
    let Some(before_leaf) = args_info.children.iter().rev().copied().find(|&c| {
        before_meta.node_info.get(&c).is_some_and(|ci| {
            ci.kind == "type_identifier" || crate::diff::nodes::is_identifier_kind(&ci.kind)
        })
    }) else {
        return;
    };
    // The element type's first leaf on the after side: a primitive keyword (`int`) or a
    // `type_identifier`. The element type is the array's first child.
    let Some(array_info) = after_meta.node_info.get(&after_array) else {
        return;
    };
    let Some(element) = array_info.children.first().copied() else {
        return;
    };
    let mut current = element;
    let after_leaf = loop {
        let Some(info) = after_meta.node_info.get(&current) else {
            return;
        };
        if info.children.is_empty() {
            break current;
        }
        current = info.children[0];
    };
    // Both leaves must be decided as deleted/inserted (mapped to 0) for the re-pair to apply.
    if diff.before_node_map.get(&before_leaf) != Some(&0)
        || diff.after_node_map.get(&after_leaf) != Some(&0)
    {
        return;
    }
    diff.remove_delete_mapping(before_leaf);
    diff.remove_insert_mapping(after_leaf);
    diff.add_mapping(
        before_leaf,
        after_leaf,
        ASTMapping::matched_not_identical(crate::diff::ASTMappingReason::SurvivingValue),
    );
}
/// Kinds that open one clause of an if-chain: the `if` itself and the wrapped later clauses
/// (Lua `elseif_statement`, Python `elif_clause`, Ruby `elsif`, PHP `else_if_clause`).
fn is_if_clause_frame(kind: &str) -> bool {
    matches!(
        kind,
        "if_statement"
            | "if_expression"
            | "elseif_statement"
            | "elif_clause"
            | "else_if_clause"
            | "elsif"
            | "if"
    )
}

/// Kinds that hold the rest of an if-chain rather than a clause's own condition or body.
fn is_if_alternative(kind: &str) -> bool {
    kind.contains("else") || matches!(kind, "elif_clause" | "elsif")
}

/// A clause's own parts: its frame's named children (keywords and punctuation are anonymous)
/// minus the alternative - an `else`-kind child, or everything after a bare `else` token (Go's
/// `else if`).
fn if_clause_parts(frame: usize, meta: &ASTMetadata) -> Vec<usize> {
    let Some(info) = meta.node_info.get(&frame) else {
        return Vec::new();
    };
    let mut parts = Vec::new();
    for &child in &info.children {
        let Some(child_info) = meta.node_info.get(&child) else {
            continue;
        };
        if !child_info.is_named {
            if child_info.kind == "else" {
                break;
            }
            continue;
        }
        if is_if_alternative(&child_info.kind) {
            continue;
        }
        parts.push(child);
    }
    parts
}

/// Whether `frame` is one clause of several: it has an alternative, or it is one (an `elseif`
/// kind, or an `if` directly under an `else` or under another `if`, as Go's `else if` is).
fn in_if_chain(frame: usize, meta: &ASTMetadata) -> bool {
    let Some(info) = meta.node_info.get(&frame) else {
        return false;
    };
    let has_alternative = info.children.iter().any(|child| {
        meta.node_info.get(child).is_some_and(|c| {
            (c.is_named && is_if_alternative(&c.kind)) || (!c.is_named && c.kind == "else")
        })
    });
    let is_alternative = is_if_alternative(&info.kind)
        || meta
            .node_to_parent
            .get(&frame)
            .and_then(|parent| meta.node_info.get(parent))
            .is_some_and(|p| is_if_alternative(&p.kind) || is_if_clause_frame(&p.kind));
    has_alternative || is_alternative
}

/// An if-chain clause: its frame and its parts ([`if_clause_parts`]).
type IfClause = (usize, Vec<usize>);

/// Every unmapped clause under `root_id`, keyed by its parts' full hashes.
fn collect_if_clauses(
    root_id: usize,
    meta: &ASTMetadata,
    node_map: &rustc_hash::FxHashMap<usize, usize>,
    out: &mut rustc_hash::FxHashMap<Vec<u64>, Vec<IfClause>>,
) {
    let mut stack = vec![root_id];
    while let Some(id) = stack.pop() {
        if node_map.contains_key(&id) {
            continue;
        }
        let Some(info) = meta.node_info.get(&id) else {
            continue;
        };
        if info.is_named && is_if_clause_frame(&info.kind) {
            let parts = if_clause_parts(id, meta);
            if !parts.is_empty() && parts.iter().all(|p| !node_map.contains_key(p)) {
                let key: Vec<u64> = parts
                    .iter()
                    .map(|p| meta.node_to_full_hash.get(p).copied().unwrap_or(0))
                    .collect();
                out.entry(key).or_default().push((id, parts));
            }
        }
        stack.extend(info.children.iter().rev().copied());
    }
}

/// Pre-matches the if-chain clauses (condition and body) that are byte-identical and unique on
/// both sides, wherever they sit in the chain, so two swapped branches keep their content
/// (`lua-neovim-neovim-if-flips-two-branches`). Ordered APTED cannot express the swap and renames
/// both branches in place instead.
///
/// Both clauses must belong to a chain of several ([`in_if_chain`]). A lone `if` that moved is a
/// statement, left to APTED and phase 7: pinned here, `java-defects4j-cli-14-groupimpl`'s moved
/// `if (validate)` block maps as the human's does (19 -> 2 visible mismatches) but paints worse
/// (+28 Extended, +38 Minimal bytes), the renderer blaming what the block jumped over.
///
/// Only the parts are matched, the frames only when the whole frame is identical: in Lua the
/// first clause sits bare in `if_statement` and the second in `elseif_statement`, so a swap moves
/// each body to a frame of another kind.
pub(crate) fn prematch_identical_if_clauses(
    before_id: usize,
    after_id: usize,
    before_meta: &ASTMetadata,
    after_meta: &ASTMetadata,
    source: &'static str,
    diff: &mut ASTDiff,
) {
    let mut before_clauses = rustc_hash::FxHashMap::default();
    collect_if_clauses(
        before_id,
        before_meta,
        &diff.before_node_map,
        &mut before_clauses,
    );
    if before_clauses.is_empty() {
        return;
    }
    let mut after_clauses = rustc_hash::FxHashMap::default();
    collect_if_clauses(
        after_id,
        after_meta,
        &diff.after_node_map,
        &mut after_clauses,
    );

    let mut pairs: Vec<(&IfClause, &IfClause)> = before_clauses
        .iter()
        .filter_map(|(key, before)| {
            let after = after_clauses.get(key)?;
            (before.len() == 1
                && after.len() == 1
                && in_if_chain(before[0].0, before_meta)
                && in_if_chain(after[0].0, after_meta))
            .then(|| (&before[0], &after[0]))
        })
        .collect();
    // `HashMap` iteration order is not deterministic.
    pairs.sort_unstable_by_key(|((b, _), _)| {
        before_meta
            .node_info
            .get(b)
            .map(|i| i.preorder_index)
            .unwrap_or(usize::MAX)
    });
    for ((before_frame, before_parts), (after_frame, after_parts)) in pairs {
        // A nested clause may already be inside an earlier pair's parts.
        if diff.before_node_map.contains_key(before_frame)
            || before_parts
                .iter()
                .any(|p| diff.before_node_map.contains_key(p))
            || after_parts
                .iter()
                .any(|p| diff.after_node_map.contains_key(p))
        {
            continue;
        }
        let same_frame = before_meta.node_to_full_hash.get(before_frame)
            == after_meta.node_to_full_hash.get(after_frame)
            && !diff.after_node_map.contains_key(after_frame);
        if same_frame {
            emit_identical_subtree(
                *before_frame,
                *after_frame,
                before_meta,
                after_meta,
                source,
                diff,
            );
            continue;
        }
        for (&b, &a) in before_parts.iter().zip(after_parts) {
            emit_identical_subtree(b, a, before_meta, after_meta, source, diff);
        }
    }
}

/// `source` of the APTED call that follows [`prematch_identical_data_literal_elements`]; listed in
/// `PREMATCH_SIBLING_ORDER_SOURCES`, so nothing pairs across the pinned elements.
pub(crate) const DATA_LITERAL_ELEMENT_SOURCE: &str = "data_literal_elements";

/// Literal containers whose elements are values in a list or table: an element is identified by
/// its content, not its index. Bash's `list` is a command list (`a && b`), not data.
fn is_data_literal_container(kind: &str, language: &Language) -> bool {
    if *language == Language::ShellScript {
        return kind == "array";
    }
    matches!(
        kind,
        "tuple"
            | "list"
            | "dictionary"
            | "set"
            | "expression_list"
            | "array"
            | "object"
            | "array_expression"
            | "tuple_expression"
            | "literal_value"
            | "initializer_list"
            | "hash"
    )
}

/// The widest data-literal container at the shallowest depth under `root_id` that has one, if it
/// holds at least half of `root_id`'s nodes: the pair is a table, not code that mentions one.
fn outermost_data_literal(root_id: usize, meta: &ASTMetadata) -> Option<usize> {
    let size = |id: usize| meta.node_to_subtree_size.get(&id).copied().unwrap_or(0);
    let mut level = vec![root_id];
    while !level.is_empty() {
        let mut best: Option<(usize, usize)> = None;
        let mut next_level = Vec::new();
        for id in level {
            let Some(info) = meta.node_info.get(&id) else {
                continue;
            };
            if info.is_named && is_data_literal_container(&info.kind, &meta.language) {
                if best.is_none_or(|(count, _)| info.children.len() > count) {
                    best = Some((info.children.len(), id));
                }
            } else {
                next_level.extend(info.children.iter().copied());
            }
        }
        if let Some((_, id)) = best {
            return (size(id) * 2 >= size(root_id)).then_some(id);
        }
        level = next_level;
    }
    None
}

/// Pre-matches the byte-identical elements of the two sides' outermost data literals of the same
/// kind (Myers over full hashes), so that a table which lost rows at the top and gained rows at the
/// bottom keeps its unchanged rows (`python-aboutcode-org-license-expression-excellent-test-case`:
/// `"37", "38", "39", "310"` -> `"39", "310", "311", "312", "313"`). Unit-cost APTED prefers the
/// shift there, pairing `"37"` with `"39"` and so on, because the quotes and separators match.
///
/// Single-node elements (separators, bare numbers) are left out: they are not evidence of which
/// row is which. Returns whether anything was pinned; the caller then runs APTED under
/// [`DATA_LITERAL_ELEMENT_SOURCE`].
pub(crate) fn prematch_identical_data_literal_elements(
    before_id: usize,
    after_id: usize,
    before_meta: &ASTMetadata,
    after_meta: &ASTMetadata,
    source: &'static str,
    diff: &mut ASTDiff,
) -> bool {
    let (Some(before_container), Some(after_container)) = (
        outermost_data_literal(before_id, before_meta),
        outermost_data_literal(after_id, after_meta),
    ) else {
        return false;
    };
    if before_meta
        .node_info
        .get(&before_container)
        .map(|i| &i.kind)
        != after_meta.node_info.get(&after_container).map(|i| &i.kind)
    {
        return false;
    }
    let elements = |container: usize,
                    meta: &ASTMetadata,
                    node_map: &rustc_hash::FxHashMap<usize, usize>|
     -> Vec<usize> {
        meta.node_info
            .get(&container)
            .map(|info| {
                info.children
                    .iter()
                    .copied()
                    .filter(|id| {
                        !node_map.contains_key(id)
                            && meta.node_to_subtree_size.get(id).copied().unwrap_or(0) > 1
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let before_elements = elements(before_container, before_meta, &diff.before_node_map);
    let after_elements = elements(after_container, after_meta, &diff.after_node_map);
    let hashes = |ids: &[usize], meta: &ASTMetadata| -> Vec<u64> {
        ids.iter()
            .map(|id| meta.node_to_full_hash.get(id).copied().unwrap_or(0))
            .collect()
    };
    let Some(pairs) = myers_lcs(
        &hashes(&before_elements, before_meta),
        &hashes(&after_elements, after_meta),
        FLAT_MAX_EDIT,
    ) else {
        return false;
    };
    for &(bi, ai) in &pairs {
        emit_identical_subtree(
            before_elements[bi],
            after_elements[ai],
            before_meta,
            after_meta,
            source,
            diff,
        );
    }
    !pairs.is_empty()
}
