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
//! Phase 9b: leaves that only changed places among their siblings keep their text. When a
//! construct's shape survives (`StructurallyIdenticalSubtrees`, or the tree edit distance on two
//! same-shaped runs), its leaves are paired by position, so three comment lines rotated
//! (`ruby-mastodon-mastodon-move`: the `account_id` line moved from the top of a schema comment to
//! the bottom) come out as three renames, each line "changed" into its neighbour. A reader sees
//! one line moved and two untouched.
//!
//! Under one pair of paired parents, the same-kind leaves the mapping renames (`Update`) are
//! re-paired by text: a leaf whose text occurs exactly once among the renamed leaves on each side
//! is paired with that one, `Identical`; the leaves left over keep their order and are paired
//! among themselves (renamed, unless a pair happens to read the same). Each re-pairing replaces two renames by a match and at most one rename, so
//! the mapping only gets cheaper.
//!
//! The same shape-first match pairs a list's *elements* by position when they are more than one
//! leaf: a YAML string is a `double_quote_scalar` holding its two `"`, so six URLs put in a new
//! order come out as six strings each "changed" into another (`yaml-draios-sysdig-string-url-
//! change`), which the leaf step above never sees. [`solve_reordered_sequences`] handles the
//! strict case: two paired nodes whose named children are the same texts, unchanged, in another
//! order, with the same punctuation between them in the same order. Every element is paired
//! with the one that reads the same (repeated texts by order of occurrence), whole subtree and
//! all, and the punctuation by rule (c): an element with a separator right after it on both
//! sides takes that separator along, the separators left over pair in order, and the brackets
//! by position. A strict reordering keeps its punctuation, so the leftovers come out even and
//! nothing is inserted or deleted - where a separator travelling with every element would delete
//! the comma of the element that becomes last and insert one for the element that was last.
//! Ground-truth invariants 33 and 34 state the same rules for the hand mappings; they are written
//! separately on purpose, so the checker does not share the engine's mistakes.
//!
//! It runs only when the pairing it replaces stays inside the two nodes: every node of either
//! side's elements and punctuation is paired, if at all, within the other node, and none is in a
//! multi-map group. Then the old pairs cover exactly the nodes the new ones do, and the re-pairing
//! leaves nothing unmatched. Every element becomes `Identical` with its whole subtree, so it only
//! gets cheaper here too.

use tree_sitter::Node;

use crate::diff::{ASTDiff, ASTMapping, ASTMappingOperation, ASTMappingReason, PassCtx};

/// The before parent, the after parent, and the leaves' kind.
type GroupKey<'m> = (usize, usize, &'m str);

pub fn solve(ctx: &PassCtx, diff: &mut ASTDiff) {
    let (before, after) = (ctx.before_metadata(), ctx.after_metadata());
    let order = |meta: &crate::code::ASTMetadata, id: usize| {
        meta.node_info
            .get(&id)
            .map(|info| info.preorder_index)
            .unwrap_or(usize::MAX)
    };

    // Renamed leaf pairs, grouped by their parents' pair and their kind.
    let mut groups: rustc_hash::FxHashMap<GroupKey, Vec<(usize, usize)>> =
        rustc_hash::FxHashMap::default();
    for (&(b, a), mapping) in &diff.mapping {
        if b == 0 || a == 0 || mapping.operation != ASTMappingOperation::Update {
            continue;
        }
        let (Some(before_info), Some(after_info)) =
            (before.node_info.get(&b), after.node_info.get(&a))
        else {
            continue;
        };
        if !before_info.children.is_empty()
            || !after_info.children.is_empty()
            || before_info.kind != after_info.kind
        {
            continue;
        }
        let (Some(&before_parent), Some(&after_parent)) =
            (before.node_to_parent.get(&b), after.node_to_parent.get(&a))
        else {
            continue;
        };
        if diff.before_node_map.get(&before_parent) != Some(&after_parent) {
            continue;
        }
        groups
            .entry((before_parent, after_parent, before_info.kind.as_str()))
            .or_default()
            .push((b, a));
    }

    let mut groups: Vec<Vec<(usize, usize)>> = groups
        .into_values()
        .filter(|pairs| pairs.len() >= 2)
        .collect();
    // Deterministic order of work, whatever the map's iteration order.
    for pairs in &mut groups {
        pairs.sort_unstable_by_key(|&(b, _)| order(before, b));
    }
    groups.sort_unstable_by_key(|pairs| order(before, pairs[0].0));

    let text = |meta: &crate::code::ASTMetadata, id: usize| {
        meta.node_info
            .get(&id)
            .map(|info| info.text.clone())
            .unwrap_or_default()
    };
    for pairs in groups {
        let mut befores: Vec<usize> = pairs.iter().map(|&(b, _)| b).collect();
        let mut afters: Vec<usize> = pairs.iter().map(|&(_, a)| a).collect();
        befores.sort_unstable_by_key(|&id| order(before, id));
        afters.sort_unstable_by_key(|&id| order(after, id));
        let before_texts: Vec<String> = befores.iter().map(|&id| text(before, id)).collect();
        let after_texts: Vec<String> = afters.iter().map(|&id| text(after, id)).collect();

        let mut matched: Vec<(usize, usize)> = Vec::new();
        for (index, text) in before_texts.iter().enumerate() {
            let on_before = before_texts.iter().filter(|other| *other == text).count();
            let on_after: Vec<usize> = after_texts
                .iter()
                .enumerate()
                .filter(|(_, other)| *other == text)
                .map(|(position, _)| position)
                .collect();
            if on_before == 1 && on_after.len() == 1 {
                matched.push((index, on_after[0]));
            }
        }
        if matched.is_empty() {
            continue;
        }

        for &(b, a) in &pairs {
            diff.remove_match_mapping(b, a);
        }
        for &(b, a) in &matched {
            diff.add_mapping(
                befores[b],
                afters[a],
                ASTMapping::identical(ASTMappingReason::PermutedLeaf),
            );
        }
        let rest_before = (0..befores.len()).filter(|index| !matched.iter().any(|m| m.0 == *index));
        let rest_after: Vec<usize> = (0..afters.len())
            .filter(|index| !matched.iter().any(|m| m.1 == *index))
            .collect();
        for (b, a) in rest_before.zip(rest_after) {
            let mapping = if before_texts[b] == after_texts[a] {
                ASTMapping::identical(ASTMappingReason::PermutedLeaf)
            } else {
                ASTMapping::updated(ASTMappingReason::PermutedLeaf)
            };
            diff.add_mapping(befores[b], afters[a], mapping);
        }
    }

    solve_reordered_sequences(ctx, diff);
}

/// The pairs a strict reordering of `before` into `after` asks for - elements first, then
/// punctuation - or `None` when the two are not one. See the module doc.
fn reordering_pairs<'t>(
    before: Node<'t>,
    after: Node<'t>,
    before_text: &str,
    after_text: &str,
) -> Option<Vec<(Node<'t>, Node<'t>)>> {
    let children = |node: Node<'t>| -> Vec<Node<'t>> {
        let mut cursor = node.walk();
        node.children(&mut cursor).collect()
    };
    let (before_children, after_children) = (children(before), children(after));
    let text_of = |node: Node, text: &str| text.get(node.byte_range()).unwrap_or("").to_string();
    let split = |children: &[Node<'t>], text: &str| -> (Vec<Node<'t>>, Vec<String>) {
        let elements = children.iter().copied().filter(|c| c.is_named()).collect();
        let punctuation = children
            .iter()
            .filter(|c| !c.is_named())
            .map(|c| text_of(*c, text))
            .collect();
        (elements, punctuation)
    };
    let (before_elements, before_punctuation) = split(&before_children, before_text);
    let (after_elements, after_punctuation) = split(&after_children, after_text);
    if before_elements.len() < 2
        || before_elements.len() != after_elements.len()
        || before_punctuation != after_punctuation
    {
        return None;
    }
    let before_texts: Vec<String> = before_elements
        .iter()
        .map(|e| text_of(*e, before_text))
        .collect();
    let after_texts: Vec<String> = after_elements
        .iter()
        .map(|e| text_of(*e, after_text))
        .collect();
    if before_texts == after_texts {
        return None;
    }

    // Elements: each with the first unused one that reads the same, so repeated texts pair by
    // order of occurrence.
    let mut used = vec![false; after_elements.len()];
    let mut pairs = Vec::new();
    for (index, element) in before_elements.iter().enumerate() {
        let twin = (0..after_elements.len()).find(|&other| {
            !used[other]
                && after_texts[other] == before_texts[index]
                && after_elements[other].kind() == element.kind()
        })?;
        used[twin] = true;
        pairs.push((*element, after_elements[twin]));
    }

    // Punctuation: brackets by position, then rule (c).
    let brackets_and_separators = |children: &[Node<'t>]| -> (Vec<Node<'t>>, Vec<Node<'t>>) {
        let bracketed = children.len() >= 2
            && !children[0].is_named()
            && !children[children.len() - 1].is_named();
        let (mut brackets, mut separators) = (Vec::new(), Vec::new());
        for (index, child) in children.iter().enumerate() {
            if child.is_named() {
                continue;
            }
            if bracketed && (index == 0 || index == children.len() - 1) {
                brackets.push(*child);
            } else {
                separators.push(*child);
            }
        }
        (brackets, separators)
    };
    let (before_brackets, before_separators) = brackets_and_separators(&before_children);
    let (after_brackets, after_separators) = brackets_and_separators(&after_children);
    let mut punctuation: Vec<(Node, Node)> =
        before_brackets.into_iter().zip(after_brackets).collect();
    let separator_after = |element: Node<'t>, separators: &[Node<'t>]| {
        let next = element.next_sibling()?;
        separators
            .iter()
            .any(|s| s.id() == next.id())
            .then_some(next)
    };
    let (mut claimed_before, mut claimed_after) = (Vec::new(), Vec::new());
    for &(element, twin) in &pairs {
        if let (Some(mine), Some(theirs)) = (
            separator_after(element, &before_separators),
            separator_after(twin, &after_separators),
        ) {
            punctuation.push((mine, theirs));
            claimed_before.push(mine.id());
            claimed_after.push(theirs.id());
        }
    }
    let rest_before = before_separators
        .iter()
        .filter(|s| !claimed_before.contains(&s.id()));
    let rest_after = after_separators
        .iter()
        .filter(|s| !claimed_after.contains(&s.id()));
    punctuation.extend(rest_before.copied().zip(rest_after.copied()));
    if punctuation
        .iter()
        .any(|&(b, a)| text_of(b, before_text) != text_of(a, after_text) || b.kind() != a.kind())
    {
        return None;
    }
    pairs.extend(punctuation);
    Some(pairs)
}

/// Every node of `root`'s subtree, `root` included.
fn subtree<'t>(root: Node<'t>) -> Vec<Node<'t>> {
    let mut nodes = Vec::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        nodes.push(node);
        let mut cursor = node.walk();
        stack.extend(node.children(&mut cursor));
    }
    nodes
}

/// Whether `node` lies in `ancestor`'s subtree, `ancestor` included.
fn within(node: Node, ancestor: Node) -> bool {
    ancestor.start_byte() <= node.start_byte()
        && node.end_byte() <= ancestor.end_byte()
        && std::iter::successors(Some(node), |n| n.parent()).any(|n| n.id() == ancestor.id())
}

/// The strict-reordering half of phase 9b; see the module doc.
fn solve_reordered_sequences(ctx: &PassCtx, diff: &mut ASTDiff) {
    let before_meta = ctx.before_metadata();
    let order = |id: usize| {
        before_meta
            .node_info
            .get(&id)
            .map(|info| info.preorder_index)
            .unwrap_or(usize::MAX)
    };
    let mut parents: Vec<(usize, usize)> = diff
        .mapping
        .iter()
        .filter(|&(&(b, a), mapping)| {
            b != 0 && a != 0 && mapping.operation == ASTMappingOperation::MatchButNotIdentical
        })
        .map(|(&pair, _)| pair)
        .collect();
    parents.sort_unstable_by_key(|&(b, _)| order(b));

    for (b, a) in parents {
        if diff.before_node_map.get(&b) != Some(&a) {
            continue;
        }
        let (Some(&before), Some(&after)) =
            (ctx.node_cache.before.get(&b), ctx.node_cache.after.get(&a))
        else {
            continue;
        };
        let Some(pairs) =
            reordering_pairs(before, after, &ctx.before.contents, &ctx.after.contents)
        else {
            continue;
        };
        if pairs
            .iter()
            .all(|(x, y)| diff.before_node_map.get(&x.id()) == Some(&y.id()))
        {
            continue;
        }
        let befores: Vec<Node> = pairs.iter().flat_map(|(x, _)| subtree(*x)).collect();
        let afters: Vec<Node> = pairs.iter().flat_map(|(_, y)| subtree(*y)).collect();
        let contained = befores.iter().all(|node| {
            diff.before_group(node.id()).is_none()
                && match diff.before_node_map.get(&node.id()) {
                    None | Some(0) => true,
                    Some(partner) => ctx
                        .node_cache
                        .after
                        .get(partner)
                        .is_some_and(|p| *p != after && within(*p, after)),
                }
        }) && afters.iter().all(|node| {
            diff.after_group(node.id()).is_none()
                && match diff.after_node_map.get(&node.id()) {
                    None | Some(0) => true,
                    Some(partner) => ctx
                        .node_cache
                        .before
                        .get(partner)
                        .is_some_and(|p| *p != before && within(*p, before)),
                }
        });
        if !contained {
            continue;
        }

        for node in &befores {
            match diff.before_node_map.get(&node.id()).copied() {
                Some(0) => diff.remove_delete_mapping(node.id()),
                Some(partner) => diff.remove_match_mapping(node.id(), partner),
                None => {}
            }
        }
        for node in &afters {
            match diff.after_node_map.get(&node.id()).copied() {
                Some(0) => diff.remove_insert_mapping(node.id()),
                Some(partner) => diff.remove_match_mapping(partner, node.id()),
                None => {}
            }
        }
        for &(x, y) in &pairs {
            diff.add_mapping(
                x.id(),
                y.id(),
                ASTMapping::identical(ASTMappingReason::ReorderedSequence),
            );
            crate::diff::nodes::map_identical_descendants(
                x,
                y,
                ctx.before_metadata(),
                ctx.after_metadata(),
                diff,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::code::{Code, Language};
    use crate::diff::{
        ASTDiff, ASTMapping, ASTMappingOperation, ASTMappingReason, NodeCache, PassCtx,
    };

    /// Every comment, in document order.
    fn comments(code: &Code) -> Vec<usize> {
        let root = code.ast.as_ref().unwrap().root_node();
        let mut cursor = root.walk();
        root.children(&mut cursor)
            .filter(|node| node.kind() == "comment")
            .map(|node| node.id())
            .collect()
    }

    /// Runs only this pass over the roots paired and comments renamed by position, the mapping
    /// a same-shape match leaves.
    fn solve_over_positional_renames(before: &Code, after: &Code) -> ASTDiff {
        let node_cache = NodeCache::build(before, after);
        let mut diff = ASTDiff::default();
        diff.add_mapping(
            before.ast.as_ref().unwrap().root_node().id(),
            after.ast.as_ref().unwrap().root_node().id(),
            ASTMapping::matched_not_identical(ASTMappingReason::StructurallyIdenticalSubtrees),
        );
        for (b, a) in comments(before).into_iter().zip(comments(after)) {
            diff.add_mapping(
                b,
                a,
                ASTMapping::updated(ASTMappingReason::StructurallyIdenticalAncestor),
            );
        }
        super::solve(&PassCtx::new(before, after, &node_cache), &mut diff);
        diff
    }

    /// ruby-mastodon-mastodon-move, minimized: the first line of a comment block moved to its end.
    #[test]
    fn rotated_comment_lines_keep_their_text() {
        let before = Code::from_string("# id\n# rank\n# reason\n", &Language::Ruby);
        let after = Code::from_string("# rank\n# reason\n# id\n", &Language::Ruby);
        let diff = solve_over_positional_renames(&before, &after);
        let (old, new) = (comments(&before), comments(&after));
        assert_eq!(diff.before_node_map.get(&old[0]), Some(&new[2]));
        assert_eq!(diff.before_node_map.get(&old[1]), Some(&new[0]));
        assert_eq!(diff.before_node_map.get(&old[2]), Some(&new[1]));
        assert!(
            diff.mapping
                .values()
                .all(|mapping| mapping.operation != ASTMappingOperation::Update)
        );
    }

    /// Lines whose text occurs on one side only stay renamed among themselves, in order.
    #[test]
    fn leaves_with_no_twin_stay_renamed_in_order() {
        let before = Code::from_string("# a\n# b\n# c\n", &Language::Ruby);
        let after = Code::from_string("# x\n# a\n# y\n", &Language::Ruby);
        let diff = solve_over_positional_renames(&before, &after);
        let (old, new) = (comments(&before), comments(&after));
        assert_eq!(diff.before_node_map.get(&old[0]), Some(&new[1]));
        assert_eq!(diff.before_node_map.get(&old[1]), Some(&new[0]));
        assert_eq!(diff.before_node_map.get(&old[2]), Some(&new[2]));
        assert_eq!(
            diff.mapping[&(old[1], new[0])].operation,
            ASTMappingOperation::Update
        );
    }

    /// Runs only this pass over the two trees paired node for node, in lockstep - the mapping
    /// a same-shape match leaves - each pair `Identical` when its text is, renamed otherwise.
    fn solve_over_lockstep_pairs(before: &Code, after: &Code) -> ASTDiff {
        let node_cache = NodeCache::build(before, after);
        let mut diff = ASTDiff::default();
        let mut stack = vec![(
            before.ast.as_ref().unwrap().root_node(),
            after.ast.as_ref().unwrap().root_node(),
        )];
        while let Some((b, a)) = stack.pop() {
            let reason = ASTMappingReason::StructurallyIdenticalAncestor;
            let mapping = if before.contents[b.byte_range()] == after.contents[a.byte_range()] {
                ASTMapping::identical(reason)
            } else if b.child_count() == 0 {
                ASTMapping::updated(reason)
            } else {
                ASTMapping::matched_not_identical(reason)
            };
            diff.add_mapping(b.id(), a.id(), mapping);
            let (mut bc, mut ac) = (b.walk(), a.walk());
            stack.extend(b.children(&mut bc).zip(a.children(&mut ac)));
        }
        super::solve(&PassCtx::new(before, after, &node_cache), &mut diff);
        diff
    }

    /// The first node of `kind` under `code`'s root, in document order.
    fn first_of<'t>(code: &'t Code, kind: &str) -> tree_sitter::Node<'t> {
        let mut stack = vec![code.ast.as_ref().unwrap().root_node()];
        let mut found = Vec::new();
        while let Some(node) = stack.pop() {
            if node.kind() == kind {
                found.push(node);
            }
            let mut cursor = node.walk();
            stack.extend(node.children(&mut cursor));
        }
        found.into_iter().min_by_key(|n| n.start_byte()).unwrap()
    }

    /// The sequence's children as `(text, partner's text)`, in the before side's order.
    fn pairing(before: &Code, after: &Code, diff: &ASTDiff, kind: &str) -> Vec<(String, String)> {
        let (sequence, other) = (first_of(before, kind), first_of(after, kind));
        let mut cursor = sequence.walk();
        sequence
            .children(&mut cursor)
            .map(|child| {
                let partner = diff.before_node_map[&child.id()];
                let mut cursor = other.walk();
                let twin = other
                    .children(&mut cursor)
                    .find(|n| n.id() == partner)
                    .map(|n| format!("{}@{}", &after.contents[n.byte_range()], n.start_byte()))
                    .unwrap_or_else(|| "elsewhere".to_string());
                (
                    format!(
                        "{}@{}",
                        &before.contents[child.byte_range()],
                        child.start_byte()
                    ),
                    twin,
                )
            })
            .collect()
    }

    /// yaml-draios-sysdig-string-url-change, minimized: a list's strings put in a new order are
    /// moved strings, not strings renamed into each other, and the commas follow rule (c).
    #[test]
    fn a_reordered_list_pairs_its_strings_by_text_and_its_commas_by_rule_c() {
        let before = Code::from_string("k: [\"a\",\"b\",\"c\"]\n", &Language::YAML);
        let after = Code::from_string("k: [\"c\",\"a\",\"b\"]\n", &Language::YAML);
        let diff = solve_over_lockstep_pairs(&before, &after);
        let found = pairing(&before, &after, &diff, "flow_sequence");
        let expected: Vec<(String, String)> = [
            ("[@3", "[@3"),
            ("\"a\"@4", "\"a\"@8"),
            // `"a"` has a comma after it on both sides and takes it along.
            (",@7", ",@11"),
            ("\"b\"@8", "\"b\"@12"),
            // `"b"`'s comma is left over and pairs with `"c"`'s new one.
            (",@11", ",@7"),
            ("\"c\"@12", "\"c\"@4"),
            ("]@15", "]@15"),
        ]
        .iter()
        .map(|(b, a)| (b.to_string(), a.to_string()))
        .collect();
        assert_eq!(found, expected);
        assert!(
            diff.mapping
                .values()
                .all(|m| m.operation == ASTMappingOperation::Identical
                    || m.operation == ASTMappingOperation::MatchButNotIdentical),
            "nothing is renamed, inserted or deleted"
        );
    }

    /// Repeated texts pair by order of occurrence.
    #[test]
    fn repeated_elements_pair_in_order() {
        let before = Code::from_string("k: [\"a\",\"a\",\"b\"]\n", &Language::YAML);
        let after = Code::from_string("k: [\"b\",\"a\",\"a\"]\n", &Language::YAML);
        let diff = solve_over_lockstep_pairs(&before, &after);
        let found = pairing(&before, &after, &diff, "flow_sequence");
        assert_eq!(found[1], ("\"a\"@4".to_string(), "\"a\"@8".to_string()));
        assert_eq!(found[3], ("\"a\"@8".to_string(), "\"a\"@12".to_string()));
        assert_eq!(found[5], ("\"b\"@12".to_string(), "\"b\"@4".to_string()));
    }

    /// One element edited: not only an order, so the positional pairing stands.
    #[test]
    fn a_reordering_with_an_edit_is_left_alone() {
        let before = Code::from_string("k: [\"a\",\"b\",\"c\"]\n", &Language::YAML);
        let after = Code::from_string("k: [\"c\",\"a\",\"d\"]\n", &Language::YAML);
        let diff = solve_over_lockstep_pairs(&before, &after);
        let found = pairing(&before, &after, &diff, "flow_sequence");
        assert_eq!(found[1], ("\"a\"@4".to_string(), "\"c\"@4".to_string()));
    }

    /// A text that occurs twice on a side names no single partner: nothing moves.
    #[test]
    fn a_repeated_text_is_left_to_its_position() {
        let before = Code::from_string("# a\n# a\n# b\n", &Language::Ruby);
        let after = Code::from_string("# b\n# a\n# c\n", &Language::Ruby);
        let diff = solve_over_positional_renames(&before, &after);
        let (old, new) = (comments(&before), comments(&after));
        // `b` is unique on both sides and moves; the two `a`s are not and keep their order.
        assert_eq!(diff.before_node_map.get(&old[2]), Some(&new[0]));
        assert_eq!(diff.before_node_map.get(&old[0]), Some(&new[1]));
        assert_eq!(diff.before_node_map.get(&old[1]), Some(&new[2]));
        assert_eq!(
            diff.mapping[&(old[0], new[1])].operation,
            ASTMappingOperation::Identical,
            "a leftover pair that reads the same is no rename"
        );
    }
}
