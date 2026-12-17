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

//! Phase 9b, after `solve_kept_separators`: a list rebracketed keeps its brackets, changed.
//! `(3, 4)` -> `[3, 4]` (`settings-example-rust`, `-python`, `-csharp`) is a tuple become an
//! array: the two lists are of different kinds, so both stay unpaired, but the paintings read
//! `(` -> `[` and `)` -> `]` as one bracket changed each, not one removed and another added.
//!
//! The lists must be what `TextDiff::wrapper_replaced` paints as rebracketed: unpaired, of
//! different kinds, directly under two paired parents, holding the same two or more named
//! children paired pairwise in order, each seen through the unpaired one-child wrappers around it
//! (C#'s `argument` and `collection_element`, or a keyed item whose last child, its value, alone is
//! paired: `{ low: 0, high: 8 }` -> `[0, 8]`, `settings-example-tsx`; 2026-12-17: 6 settings
//! examples better, nothing worse), or holding one inner list carried whole (Perl's
//! `list_expression` in both). Their first and last children, when both are unpaired
//! brackets, pair across kinds as `MatchButNotIdentical`. Only one level: `List.of(3, 4)` ->
//! `{3, 4}` builds a new construct around the values, whose `(` belongs to an argument list.
//! The exception is a tuple that became a new call's argument list with the same brackets, `(3, 4)`
//! -> `Vector(3, 4)` (`settings-example-scala`): the paintings keep both parentheses, and only
//! `Vector` is new. Brackets of one text pair as `Identical`.

use crate::code::ASTMetadata;
use crate::diff::{ASTDiff, ASTMapping, ASTMappingReason, PassCtx};
use rustc_hash::FxHashMap;

const OPENING: &[&str] = &["(", "[", "{"];
const CLOSING: &[&str] = &[")", "]", "}"];

/// The paired value an item of a list holds: the item itself, or the one named child of each
/// unpaired wrapper around it (C#'s `argument` in a tuple, `collection_element` in a collection).
fn core(meta: &ASTMetadata, map: &FxHashMap<usize, usize>, mut id: usize) -> Option<usize> {
    loop {
        if map.get(&id).is_some_and(|&partner| partner != 0) {
            return Some(id);
        }
        let info = meta.node_info.get(&id)?;
        let named: Vec<usize> = info
            .children
            .iter()
            .copied()
            .filter(|child| meta.node_info.get(child).is_some_and(|c| c.is_named))
            .collect();
        id = match named.as_slice() {
            [only] => *only,
            // A keyed item whose value alone is paired (`low: 0` of `{ low: 0, high: 8 }` ->
            // `[0, 8]`, `settings-example-tsx`): the key is gone with the object.
            [.., _] => {
                let mut paired = named
                    .iter()
                    .filter(|child| map.get(child).is_some_and(|&partner| partner != 0));
                let value = *paired.next()?;
                if paired.next().is_some() || named.last() != Some(&value) {
                    return None;
                }
                value
            }
            _ => return None,
        };
    }
}

pub fn solve(ctx: &PassCtx, diff: &mut ASTDiff) {
    let (before, after) = (ctx.before_metadata(), ctx.after_metadata());
    let unpaired = |map: &FxHashMap<usize, usize>, id: usize| map.get(&id).is_none_or(|&p| p == 0);
    let named = |meta: &ASTMetadata, id: usize| -> Vec<usize> {
        meta.node_info.get(&id).map_or(Vec::new(), |info| {
            info.children
                .iter()
                .copied()
                .filter(|child| meta.node_info.get(child).is_some_and(|c| c.is_named))
                .collect()
        })
    };
    let text = |meta: &ASTMetadata, id: usize| -> Option<String> {
        meta.node_info
            .get(&id)
            .filter(|info| info.children.is_empty())
            .map(|info| info.text.clone())
    };

    let mut pairs = Vec::new();
    for (&list_b, info_b) in &before.node_info {
        if !info_b.is_named || !unpaired(&diff.before_node_map, list_b) {
            continue;
        }
        let items_b = named(before, list_b);
        // Perl holds the items in one `list_expression` inside either bracket: `(180, 240)` ->
        // `[180, 240]` (`settings-example-perl`), the inner list carried whole.
        let carried_whole = items_b.len() == 1
            && diff
                .before_node_map
                .get(&items_b[0])
                .is_some_and(|&partner| partner != 0)
            && named(before, items_b[0]).len() >= 2;
        if items_b.len() < 2 && !carried_whole {
            continue;
        }
        let Some(&parent_b) = before.node_to_parent.get(&list_b) else {
            continue;
        };
        let Some(&parent_a) = diff.before_node_map.get(&parent_b) else {
            continue;
        };
        let cores_b: Vec<Option<usize>> = items_b
            .iter()
            .map(|&item| core(before, &diff.before_node_map, item))
            .collect();
        // The list's slot on the after side: a child of the parent's partner, or, when the list
        // became the argument list of a new call there, a child of that call (`(3, 4)` ->
        // `Vector(3, 4)`, `settings-example-scala`), whose brackets must then be the same.
        let mut slots: Vec<(usize, bool)> = Vec::new();
        if let Some(parent) = after.node_info.get(&parent_a) {
            for &child in &parent.children {
                slots.push((child, false));
                if unpaired(&diff.after_node_map, child)
                    && let Some(info) = after.node_info.get(&child)
                {
                    slots.extend(info.children.iter().map(|&grandchild| (grandchild, true)));
                }
            }
        }
        let found = Some(()).and_then(|()| {
            slots.iter().copied().find(|&(list_a, deep)| {
                let Some(info_a) = after.node_info.get(&list_a) else {
                    return false;
                };
                let items_a = named(after, list_a);
                let same_brackets = || {
                    let first = |meta: &ASTMetadata, id: usize| {
                        meta.node_info[&id]
                            .children
                            .first()
                            .and_then(|&c| text(meta, c))
                    };
                    first(before, list_b).is_some_and(|t| OPENING.contains(&t.as_str()))
                        && first(before, list_b) == first(after, list_a)
                };
                info_a.is_named
                    && info_a.kind != info_b.kind
                    && (!deep || same_brackets())
                    && unpaired(&diff.after_node_map, list_a)
                    && items_a.len() == items_b.len()
                    && if carried_whole {
                        diff.before_node_map.get(&items_b[0]) == Some(&items_a[0])
                    } else {
                        cores_b.iter().zip(&items_a).all(|(core_b, &item_a)| {
                            let core_a = core(after, &diff.after_node_map, item_a);
                            core_b.is_some_and(|b| Some(diff.before_node_map[&b]) == core_a)
                        })
                    }
            })
        });
        let Some((list_a, _)) = found else {
            continue;
        };
        let ends = |meta: &ASTMetadata, id: usize| {
            let children = &meta.node_info[&id].children;
            (children.first().copied(), children.last().copied())
        };
        let ((Some(open_b), Some(close_b)), (Some(open_a), Some(close_a))) =
            (ends(before, list_b), ends(after, list_a))
        else {
            continue;
        };
        for (b, a, brackets) in [(open_b, open_a, OPENING), (close_b, close_a, CLOSING)] {
            let is_bracket = |meta: &ASTMetadata, id: usize| {
                text(meta, id).is_some_and(|t| brackets.contains(&t.as_str()))
            };
            if is_bracket(before, b)
                && is_bracket(after, a)
                && unpaired(&diff.before_node_map, b)
                && unpaired(&diff.after_node_map, a)
            {
                pairs.push((b, a));
            }
        }
    }
    for (b, a) in pairs {
        if diff.before_node_map.get(&b) == Some(&0) {
            diff.remove_delete_mapping(b);
        }
        if diff.after_node_map.get(&a) == Some(&0) {
            diff.remove_insert_mapping(a);
        }
        // `HumanOperation` convention: a cross-kind pair is `MatchButNotIdentical`.
        let mapping = if before.node_info[&b].text == after.node_info[&a].text {
            ASTMapping::identical(ASTMappingReason::RebracketedList)
        } else if before.node_info[&b].kind == after.node_info[&a].kind {
            ASTMapping::updated(ASTMappingReason::RebracketedList)
        } else {
            ASTMapping::matched_not_identical(ASTMappingReason::RebracketedList)
        };
        diff.add_mapping(b, a, mapping);
    }
}

#[cfg(test)]
mod tests {
    use crate::code::{Code, Language};
    use crate::diff::diff_code;

    fn node_at(code: &Code, kind: &str, start: usize) -> usize {
        let mut stack = vec![code.ast.as_ref().unwrap().root_node()];
        while let Some(node) = stack.pop() {
            if node.kind() == kind && node.start_byte() == start {
                return node.id();
            }
            let mut cursor = node.walk();
            stack.extend(node.children(&mut cursor));
        }
        panic!("no {kind} at {start}");
    }

    /// `settings-example-rust`, minimized: a tuple become an array keeps its brackets, changed.
    #[test]
    fn a_perl_list_become_an_array_reference_pairs_its_brackets() {
        let before = Code::from_string("my @l = (180, 240);\n", &Language::Perl);
        let after = Code::from_string("my $l = [180, 240];\n", &Language::Perl);
        let diff = diff_code(&before, &after).ast.unwrap();
        let open_b = node_at(&before, "(", 8);
        let open_a = node_at(&after, "[", 8);
        assert_eq!(diff.before_node_map.get(&open_b), Some(&open_a));
    }

    #[test]
    fn a_tuple_become_an_array_pairs_its_brackets() {
        let before = Code::from_string("fn f() { let s = (3, 4); }\n", &Language::Rust);
        let after = Code::from_string("fn f() { let s = [3, 4]; }\n", &Language::Rust);
        let diff = diff_code(&before, &after).ast.unwrap();
        let at = |code: &Code, text: &str| {
            code.contents
                .find(&format!("{text}3"))
                .or_else(|| code.contents.find(&format!("{text};")))
                .unwrap()
        };
        for (b, a) in [("(", "["), (")", "]")] {
            assert_eq!(
                diff.before_node_map
                    .get(&node_at(&before, b, at(&before, b))),
                Some(&node_at(&after, a, at(&after, a))),
                "{b} -> {a}"
            );
        }
    }
}
