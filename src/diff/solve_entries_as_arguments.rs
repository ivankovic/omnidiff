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
//! Phase 9b, after every pass that can pair a leaf: a map entry rewritten as a labelled argument
//! keeps its key, separator and comma. Swift's `["city": city, ..]` -> `Reading(city: city, ..)`
//! pairs each value with its argument, but the key `"city"`, the `:` after it and the `,` after
//! the value stay unpaired, as the dictionary they sit in is gone: they paint removed on one side
//! and the label added on the other, where a reader sees the entry turned into an argument
//! (`settings-example-swift`).
//!
//! From a paired value whose two parents are both unpaired, its separators are paired: the
//! punctuation leaf right before it on each side (`:`, `=`, `=>`), then the key's one word leaf
//! with the label's one word leaf of the same text, when the key adds only punctuation around it
//! (the quotes of `"city"`), then the `,` after the value or after its argument. Equal texts pair
//! identical across kinds (a string's text with a name), so the key reads moved, as the paintings
//! paint it. 2026-12-17: settings-example-swift Extended 37 -> 10, Minimal 39 -> 14; nothing else
//! changed.

use crate::code::ASTMetadata;
use crate::diff::{ASTDiff, ASTMapping, ASTMappingReason, PassCtx};
use rustc_hash::FxHashMap;

fn parents(side: &ASTMetadata) -> FxHashMap<usize, usize> {
    let mut parents = FxHashMap::default();
    for (&id, info) in &side.node_info {
        for &child in &info.children {
            parents.insert(child, id);
        }
    }
    parents
}

/// The sibling `offset` places from `id` under `parent`.
fn sibling(side: &ASTMetadata, parent: usize, id: usize, offset: isize) -> Option<usize> {
    let children = &side.node_info.get(&parent)?.children;
    let at = children.iter().position(|&child| child == id)? as isize + offset;
    children.get(usize::try_from(at).ok()?).copied()
}

fn is_leaf_with(side: &ASTMetadata, id: usize, test: impl Fn(&str) -> bool) -> bool {
    side.node_info
        .get(&id)
        .is_some_and(|info| info.children.is_empty() && test(&info.text))
}

fn unpaired(map: &FxHashMap<usize, usize>, id: usize) -> bool {
    map.get(&id).is_none_or(|&partner| partner == 0)
}

/// The one leaf under `id` holding a word, when every other leaf under it is unpaired
/// punctuation.
fn one_word_leaf(side: &ASTMetadata, map: &FxHashMap<usize, usize>, id: usize) -> Option<usize> {
    let mut found = None;
    let mut stack = vec![id];
    while let Some(node) = stack.pop() {
        let info = side.node_info.get(&node)?;
        if !unpaired(map, node) {
            return None;
        }
        if info.children.is_empty() {
            if info.text.chars().any(char::is_alphanumeric) {
                if found.is_some() {
                    return None;
                }
                found = Some(node);
            }
        } else if info.owned_text_hash != 0 {
            return None;
        }
        stack.extend(info.children.iter().copied());
    }
    found
}

/// The `,` after `id`, or after its parent when `id` ends its parent.
fn comma_after(
    side: &ASTMetadata,
    parents: &FxHashMap<usize, usize>,
    map: &FxHashMap<usize, usize>,
    id: usize,
) -> Option<usize> {
    let parent = *parents.get(&id)?;
    let next = sibling(side, parent, id, 1).or_else(|| {
        let grandparent = *parents.get(&parent)?;
        sibling(side, grandparent, parent, 1)
    })?;
    (is_leaf_with(side, next, |text| text == ",") && unpaired(map, next)).then_some(next)
}

pub fn solve(ctx: &PassCtx, diff: &mut ASTDiff) {
    let (before, after) = (ctx.before_metadata(), ctx.after_metadata());
    let (before_parents, after_parents) = (parents(before), parents(after));
    let mut pairs: Vec<(usize, usize)> = diff
        .mapping
        .keys()
        .filter(|&&(b, a)| b != 0 && a != 0)
        .copied()
        .collect();
    pairs.sort_unstable();
    let separator = |text: &str| matches!(text, ":" | "=" | "=>");
    for (b, a) in pairs {
        let (Some(&b_parent), Some(&a_parent)) = (before_parents.get(&b), after_parents.get(&a))
        else {
            continue;
        };
        if !unpaired(&diff.before_node_map, b_parent) || !unpaired(&diff.after_node_map, a_parent) {
            continue;
        }
        let (Some(b_separator), Some(a_separator)) = (
            sibling(before, b_parent, b, -1),
            sibling(after, a_parent, a, -1),
        ) else {
            continue;
        };
        if !is_leaf_with(before, b_separator, separator)
            || !is_leaf_with(after, a_separator, separator)
            || !unpaired(&diff.before_node_map, b_separator)
            || !unpaired(&diff.after_node_map, a_separator)
        {
            continue;
        }
        let (Some(b_key), Some(a_label)) = (
            sibling(before, b_parent, b_separator, -1),
            sibling(after, a_parent, a_separator, -1),
        ) else {
            continue;
        };
        let (Some(b_word), Some(a_word)) = (
            one_word_leaf(before, &diff.before_node_map, b_key),
            one_word_leaf(after, &diff.after_node_map, a_label),
        ) else {
            continue;
        };
        if before.node_info[&b_word].text != after.node_info[&a_word].text {
            continue;
        }
        let commas = comma_after(before, &before_parents, &diff.before_node_map, b)
            .zip(comma_after(after, &after_parents, &diff.after_node_map, a));
        let mut new_pairs = vec![(b_separator, a_separator), (b_word, a_word)];
        new_pairs.extend(commas);
        for (new_b, new_a) in new_pairs {
            if diff.before_node_map.get(&new_b) == Some(&0) {
                diff.remove_delete_mapping(new_b);
            }
            if diff.after_node_map.get(&new_a) == Some(&0) {
                diff.remove_insert_mapping(new_a);
            }
            // Same text under different kinds (a string's `line_str_text` against a call
            // argument's `simple_identifier`) is not `Identical`: the human standard pairs them
            // as a match that is not identical (settings-example-swift's `"city": city` ->
            // `city: city`).
            let same = before.node_info[&new_b].text == after.node_info[&new_a].text
                && before.node_info[&new_b].kind == after.node_info[&new_a].kind;
            diff.add_mapping(
                new_b,
                new_a,
                if same {
                    ASTMapping::identical(ASTMappingReason::EntryAsArgument)
                } else {
                    ASTMapping::matched_not_identical(ASTMappingReason::EntryAsArgument)
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::code::{Code, Language};
    use crate::diff::diff_code;

    /// `["city": city, ..]` -> `Reading(city: city, ..)` in `settings-example-swift`.
    #[test]
    fn a_map_entry_turned_argument_keeps_its_key() {
        let code = |text: &str| Code::from_string(text, &Language::Swift);
        let before = code(include_str!(
            "../test/data/diffs/handmade/settings-example-swift/before.swift.test"
        ));
        let after = code(include_str!(
            "../test/data/diffs/handmade/settings-example-swift/after.swift.test"
        ));
        let diff = diff_code(&before, &after).ast.unwrap();
        // The leaf holding `celsius` on the row starting with `prefix`.
        let leaf = |code: &Code, prefix: &str| {
            let row = code
                .contents
                .lines()
                .position(|line| line.trim_start().starts_with(prefix))
                .expect("the row");
            let mut stack = vec![code.ast.as_ref().unwrap().root_node()];
            let mut found = None;
            while let Some(node) = stack.pop() {
                if node.child_count() == 0
                    && node.start_position().row == row
                    && node.utf8_text(code.contents.as_bytes()) == Ok("celsius")
                {
                    found = Some(node.id());
                }
                let mut cursor = node.walk();
                stack.extend(node.children(&mut cursor));
            }
            found.expect("the key on the row")
        };
        assert_eq!(
            diff.before_node_map.get(&leaf(&before, "\"celsius\"")),
            Some(&leaf(&after, "return Reading("))
        );
    }
}
