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

//! Phase 9b, after `solve_surviving_values`: a use of a renamed variable follows its rename.
//! `largest := slices.Max(..)` becoming `heaviest := slices.Max(..)` renames the variable, and
//! `fmt.Println(largest)` becoming `fmt.Println(len(shelves), heaviest)` is that same rename in a
//! call that also gained an argument. The tree edit distance keeps sibling order, so it renames
//! `largest` into the new first argument's `shelves` and inserts `heaviest`, or deletes `largest`
//! outright; the reader sees `largest` -> `heaviest` again (`settings-example-go`, `-python`,
//! `-javascript`, `-java`, `-cpp`, `-csharp`).
//!
//! A name is renamed consistently when every other pair of a leaf reading it is a rename to one
//! and the same new name, one of them its definition renamed into the new name's
//! ([`is_definition`]), the old name is gone from the after file and the new one absent from the
//! before file. A leaf reading such a name that is deleted, or
//! paired with a leaf reading anything but the new name, is re-paired with the unpaired leaf of
//! its kind reading the new name inside the partner of its statement
//! (`solve_renamed_twins::enclosing_statement`), when that statement's partner holds exactly one;
//! what it was paired with becomes an insert. A parameter is never re-paired, on either side, nor
//! a callee with an argument.

use crate::code::ASTMetadata;
use crate::diff::solve_renamed_twins::enclosing_statement;
use crate::diff::{ASTDiff, ASTMapping, ASTMappingReason, PassCtx};
use rustc_hash::{FxHashMap, FxHashSet};

/// Whether `id` is a named leaf other than a comment: a name or a value.
fn is_named_leaf(meta: &ASTMetadata, id: usize) -> bool {
    meta.node_info.get(&id).is_some_and(|info| {
        info.children.is_empty()
            && info.is_named
            && !info.text.is_empty()
            && !crate::diff::nodes::is_comment(&info.kind)
    })
}

/// Whether `id` declares a parameter: a definition, not a use, and a parameter removed with its
/// function or added with a new one reads as gone or new (`typescript-async-await`'s `callback`
/// against a new arrow function's `resolve`).
fn is_parameter(meta: &ASTMetadata, id: usize) -> bool {
    meta.node_to_parent
        .get(&id)
        .and_then(|parent| meta.node_info.get(parent))
        .is_some_and(|parent| parent.kind.contains("parameter"))
}

/// Whether `id` is the function a call calls: `useOrdinal` of `useOrdinal()` plays another role
/// than the argument `OrdinalContext` of `React.useContext(OrdinalContext)`, though an import
/// renamed one into the other (`tsx-keybase-client-change-from-one-import-and-call-to-another`).
fn is_callee(meta: &ASTMetadata, id: usize) -> bool {
    meta.node_to_parent
        .get(&id)
        .and_then(|parent| meta.node_info.get(parent))
        .is_some_and(|parent| parent.kind.contains("call") && parent.children.first() == Some(&id))
}

/// Whether `id` names what its parent defines: the first named child of a declarator, a
/// declaration, an assignment or a parameter, through a leading list (`largest` of `largest :=
/// ..`, `int largest = ..`).
/// A rename seen only in uses (`defined(_HAS_CXX23)` -> `defined(__cpp_lib_..)`) may be one name
/// replaced by another, not a variable renamed.
fn is_definition(meta: &ASTMetadata, id: usize) -> bool {
    let first_named_child = |parent: &crate::code::ASTNodeMetadata, child: usize| {
        parent
            .children
            .iter()
            // Swift's `let` is a named `value_binding_pattern` before the name.
            .find(|&&c| {
                meta.node_info
                    .get(&c)
                    .is_some_and(|info| info.is_named && info.kind != "value_binding_pattern")
            })
            == Some(&child)
    };
    let mut current = id;
    while let Some((&parent_id, parent)) = meta
        .node_to_parent
        .get(&current)
        .and_then(|parent| Some(parent).zip(meta.node_info.get(parent)))
    {
        if !first_named_child(parent, current) {
            return false;
        }
        // Go's `largest := ..` holds its names in an `expression_list`.
        // Swift's `let warmest = ..` holds its name in a `pattern`.
        if parent.kind.ends_with("_list") || parent.kind == "pattern" {
            current = parent_id;
            continue;
        }
        // R assigns with a `binary_operator`: `largest <- max(..)` (`settings-example-r`).
        let r_assignment = parent.kind == "binary_operator"
            && parent.children.iter().any(|c| {
                meta.node_info
                    .get(c)
                    .is_some_and(|info| matches!(info.text.as_str(), "<-" | "<<-"))
            });
        return r_assignment
            || [
                "declarator",
                "declaration",
                "assignment",
                "parameter",
                "val_definition",
                "var_definition",
            ]
            .iter()
            .any(|kind| parent.kind.contains(kind));
    }
    false
}

/// Every named leaf's text on one side.
fn leaf_texts(meta: &ASTMetadata) -> FxHashSet<&str> {
    meta.node_info
        .iter()
        .filter(|&(&id, _)| is_named_leaf(meta, id))
        .map(|(_, info)| info.text.as_str())
        .collect()
}

/// Kotlin's `$name` in a string template: the grammar reads it as two `string_content` leaves,
/// `$` and the name, so a use of a variable there is not an `identifier` (`settings-example-
/// kotlin`: `println(largest)` -> `println("${shapes.size} $biggest")`).
fn is_template_name(meta: &ASTMetadata, id: usize) -> bool {
    let Some(info) = meta.node_info.get(&id) else {
        return false;
    };
    if info.kind != "string_content" {
        return false;
    }
    let Some(siblings) = meta
        .node_to_parent
        .get(&id)
        .and_then(|parent| meta.node_info.get(parent))
        .map(|parent| &parent.children)
    else {
        return false;
    };
    let Some(position) = siblings.iter().position(|&sibling| sibling == id) else {
        return false;
    };
    position
        .checked_sub(1)
        .and_then(|previous| meta.node_info.get(&siblings[previous]))
        .is_some_and(|previous| previous.kind == "string_content" && previous.text == "$")
}

/// The unpaired leaves of `kind` (or a Kotlin template's name, see [`is_template_name`]) reading
/// `text` in `root`'s subtree.
fn unpaired_leaves(
    meta: &ASTMetadata,
    map: &FxHashMap<usize, usize>,
    root: usize,
    kind: &str,
    text: &str,
) -> Vec<usize> {
    let mut found = Vec::new();
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        let Some(info) = meta.node_info.get(&id) else {
            continue;
        };
        if info.children.is_empty() {
            if (info.kind == kind || (kind == "identifier" && is_template_name(meta, id)))
                && info.text == text
                && map.get(&id).is_none_or(|&partner| partner == 0)
            {
                found.push(id);
            }
        } else {
            stack.extend(info.children.iter().copied());
        }
    }
    found
}

pub fn solve(ctx: &PassCtx, diff: &mut ASTDiff) {
    let (before, after) = (ctx.before_metadata(), ctx.after_metadata());
    let text = |meta: &'_ ASTMetadata, id: usize| -> Option<String> {
        meta.node_info.get(&id).map(|info| info.text.clone())
    };

    // Each before leaf's partner text, per old name: the renames it underwent, by pair.
    let mut partners: FxHashMap<String, Vec<(usize, String)>> = FxHashMap::default();
    let mut leaves: Vec<(usize, usize)> = Vec::new();
    for (&id, info) in &before.node_info {
        if !is_named_leaf(before, id) {
            continue;
        }
        leaves.push((info.preorder_index, id));
        if let Some(&partner) = diff.before_node_map.get(&id)
            && partner != 0
            && is_named_leaf(after, partner)
            && let Some(partner_text) = text(after, partner)
        {
            partners
                .entry(info.text.clone())
                .or_default()
                .push((id, partner_text));
        }
    }
    leaves.sort_unstable();
    let (before_texts, after_texts) = (leaf_texts(before), leaf_texts(after));

    let mut repairs: Vec<(usize, usize, Option<usize>)> = Vec::new();
    let mut taken: FxHashSet<usize> = FxHashSet::default();
    for (_, leaf) in leaves {
        let Some(info) = before.node_info.get(&leaf) else {
            continue;
        };
        let old = info.text.as_str();
        if after_texts.contains(old) || is_parameter(before, leaf) {
            continue;
        }
        // The one new name every other pair of `old` renames it to.
        let others: Vec<&str> = partners
            .get(old)
            .into_iter()
            .flatten()
            .filter(|(id, _)| *id != leaf)
            .map(|(_, partner_text)| partner_text.as_str())
            .collect();
        let Some(&new) = others.first() else {
            continue;
        };
        if new == old || before_texts.contains(new) || others.iter().any(|&t| t != new) {
            continue;
        }
        let defined_and_renamed = partners.get(old).into_iter().flatten().any(|(id, _)| {
            *id != leaf
                && is_definition(before, *id)
                && diff
                    .before_node_map
                    .get(id)
                    .is_some_and(|&partner| is_definition(after, partner))
        });
        if !defined_and_renamed {
            continue;
        }
        let current = diff
            .before_node_map
            .get(&leaf)
            .copied()
            .filter(|&partner| partner != 0);
        if current.is_some_and(|partner| text(after, partner).as_deref() == Some(new)) {
            continue;
        }
        let Some(statement) = enclosing_statement(before, leaf) else {
            continue;
        };
        let Some(&statement_partner) = diff.before_node_map.get(&statement) else {
            continue;
        };
        if statement_partner == 0 {
            continue;
        }
        let candidates = unpaired_leaves(
            after,
            &diff.after_node_map,
            statement_partner,
            &info.kind,
            new,
        );
        let [candidate] = candidates[..] else {
            continue;
        };
        if is_parameter(after, candidate) || is_callee(after, candidate) != is_callee(before, leaf)
        {
            continue;
        }
        if !taken.insert(candidate) {
            continue;
        }
        repairs.push((leaf, candidate, current));
    }

    for (leaf, candidate, current) in repairs {
        match current {
            Some(partner) => {
                diff.remove_match_mapping(leaf, partner);
                diff.add_mapping(
                    0,
                    partner,
                    ASTMapping::inserted(ASTMappingReason::ConsistentRename),
                );
            }
            None => diff.remove_delete_mapping(leaf),
        }
        diff.remove_insert_mapping(candidate);
        // `HumanOperation` convention, as `classify_match`: across kinds (a Kotlin template's
        // `string_content`) the pair is `MatchButNotIdentical`.
        let same_kind = before.node_info.get(&leaf).map(|i| &i.kind)
            == after.node_info.get(&candidate).map(|i| &i.kind);
        let mapping = if same_kind {
            ASTMapping::updated(ASTMappingReason::ConsistentRename)
        } else {
            ASTMapping::matched_not_identical(ASTMappingReason::ConsistentRename)
        };
        diff.add_mapping(leaf, candidate, mapping);
    }
}

#[cfg(test)]
mod tests {
    use crate::code::{Code, Language};
    use crate::diff::diff_code;

    /// The ids of the named leaves reading `text`, in document order.
    fn leaves(code: &Code, text: &str) -> Vec<usize> {
        let mut found = Vec::new();
        let mut stack = vec![code.ast.as_ref().unwrap().root_node()];
        while let Some(node) = stack.pop() {
            if node.child_count() == 0
                && node.is_named()
                && code.contents.get(node.byte_range()) == Some(text)
            {
                found.push((node.start_byte(), node.id()));
            }
            let mut cursor = node.walk();
            stack.extend(node.children(&mut cursor));
        }
        found.sort_unstable();
        found.into_iter().map(|(_, id)| id).collect()
    }

    /// `settings-example-python`, minimized: the use in `print` follows the variable's rename,
    /// though the call gained an argument before it.
    #[test]
    fn a_use_follows_its_variables_rename() {
        let before = Code::from_string(
            "def f(xs):\n    largest = max(xs)\n    print(largest)\n",
            &Language::Python,
        );
        let after = Code::from_string(
            "def f(xs):\n    heaviest = max(xs)\n    print(len(xs), heaviest)\n",
            &Language::Python,
        );
        let diff = diff_code(&before, &after).ast.unwrap();
        for (old, new) in leaves(&before, "largest")
            .into_iter()
            .zip(leaves(&after, "heaviest"))
        {
            assert_eq!(diff.before_node_map.get(&old), Some(&new));
        }
    }

    /// `settings-example-kotlin`, minimized: the use moves into a string template, where the
    /// grammar reads `$biggest` as `string_content`.
    #[test]
    fn a_use_follows_its_rename_into_a_kotlin_template() {
        let before = Code::from_string(
            "fun f(xs: List<Int>) {\n    val largest = xs.max()\n    println(largest)\n}\n",
            &Language::Kotlin,
        );
        let after = Code::from_string(
            "fun f(xs: List<Int>) {\n    var biggest = xs.max()\n    println(\"${xs.size} $biggest\")\n}\n",
            &Language::Kotlin,
        );
        let diff = diff_code(&before, &after).ast.unwrap();
        let olds = leaves(&before, "largest");
        let news = leaves(&after, "biggest");
        assert_eq!((olds.len(), news.len()), (2, 2));
        assert_eq!(diff.before_node_map.get(&olds[1]), Some(&news[1]));
        assert!(diff.is_valid(&before, &crate::diff::NodeCache::build(&before, &after)));
    }

    /// A name whose other leaves are renamed to two different names is not renamed consistently,
    /// so nothing is re-paired.
    #[test]
    fn an_inconsistent_rename_is_left_alone() {
        let before = Code::from_string(
            "def f(xs):\n    a = max(xs)\n    b = a\n    print(a)\n",
            &Language::Python,
        );
        let after = Code::from_string(
            "def f(xs):\n    c = max(xs)\n    b = d\n    print(len(xs), c)\n",
            &Language::Python,
        );
        let diff = diff_code(&before, &after).ast.unwrap();
        let print_a = *leaves(&before, "a").last().unwrap();
        let c_in_print = *leaves(&after, "c").last().unwrap();
        assert_ne!(diff.before_node_map.get(&print_a), Some(&c_in_print));
    }
}
