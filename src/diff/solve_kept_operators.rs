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

//! Phase 9b, after every pass that can pair a leaf: an operator stays with its paired
//! expression. A chain that grows in the middle (`std::cout << largest << '\n'` ->
//! `std::cout << shapes.size() << ' ' << biggest << '\n'`, `settings-example-cpp`) keeps its
//! `binary_expression`s paired by their right operands, outermost first, but leaf-level matching
//! lends the inner expression's `<<` to the new `<<` beside `std::cout`, the leaf that reads the
//! same nearest it. The ground truth keeps each `<<` with its expression.
//!
//! An unnamed leaf child of a paired node is re-paired with the partner node's only unnamed leaf
//! child that reads the same, when its own partner lies under another parent and that child is
//! unpaired. Unnamed leaves only: a named one (an identifier) is a value that can move on its own.

use crate::diff::{ASTDiff, ASTMapping, ASTMappingReason, PassCtx};
use rustc_hash::FxHashMap;

pub fn solve(ctx: &PassCtx, diff: &mut ASTDiff) {
    let moved = follow_right_operands(ctx, diff);
    keep_operators(ctx, diff, moved);
}

/// `[left, operator, right]` of a binary node: three children, the middle an unnamed leaf.
fn binary_shape(meta: &crate::code::ASTMetadata, id: usize) -> Option<(usize, usize, usize)> {
    let info = meta.node_info.get(&id)?;
    let [left, operator, right] = info.children[..] else {
        return None;
    };
    let op = meta.node_info.get(&operator)?;
    (!op.is_named && op.children.is_empty()).then_some((left, operator, right))
}

/// A binary expression paired inside a chain that grew in the middle moves to the expression
/// holding its right operand's partner: `std::cout << largest` pairs with `.. << biggest`, not
/// with the new innermost `std::cout << shapes.size()` its left operand leads to. Only up a
/// left-nested chain of one kind, to an unpaired node with the same operator.
fn follow_right_operands(ctx: &PassCtx, diff: &mut ASTDiff) -> Vec<(usize, usize)> {
    let (before, after) = (ctx.before_metadata(), ctx.after_metadata());
    let partner =
        |map: &FxHashMap<usize, usize>, id: usize| map.get(&id).copied().filter(|&p| p != 0);
    let operator_text = |meta: &crate::code::ASTMetadata, id: usize| {
        meta.node_info.get(&id).map(|info| info.text.clone())
    };
    let mut pairs: Vec<(usize, usize)> = diff
        .mapping
        .keys()
        .filter(|&&(b, a)| b != 0 && a != 0)
        .copied()
        .collect();
    pairs.sort_unstable();
    let mut moves = Vec::new();
    for (node_b, node_a) in pairs {
        let (Some(kind_b), Some(kind_a)) = (
            before.node_info.get(&node_b).map(|i| &i.kind),
            after.node_info.get(&node_a).map(|i| &i.kind),
        ) else {
            continue;
        };
        if kind_b != kind_a {
            continue;
        }
        let (Some((_, op_b, right_b)), Some(_)) =
            (binary_shape(before, node_b), binary_shape(after, node_a))
        else {
            continue;
        };
        let Some(right_a) = partner(&diff.before_node_map, right_b) else {
            continue;
        };
        let Some(&holder) = after.node_to_parent.get(&right_a) else {
            continue;
        };
        if holder == node_a || partner(&diff.after_node_map, holder).is_some() {
            continue;
        }
        let Some((_, op_a, holder_right)) = binary_shape(after, holder) else {
            continue;
        };
        if holder_right != right_a
            || after.node_info.get(&holder).map(|i| &i.kind) != Some(kind_a)
            || operator_text(before, op_b) != operator_text(after, op_a)
        {
            continue;
        }
        // `node_a` sits down `holder`'s chain of left operands.
        let mut at = node_a;
        let mut on_chain = false;
        while let Some(&parent) = after.node_to_parent.get(&at) {
            let Some((left, _, _)) = binary_shape(after, parent) else {
                break;
            };
            if left != at || after.node_info.get(&parent).map(|i| &i.kind) != Some(kind_a) {
                break;
            }
            if parent == holder {
                on_chain = true;
                break;
            }
            at = parent;
        }
        if on_chain {
            moves.push((node_b, node_a, holder));
        }
    }
    let mut moved = Vec::new();
    for (node_b, node_a, holder) in moves {
        if diff.before_node_map.get(&node_b) != Some(&node_a)
            || partner(&diff.after_node_map, holder).is_some()
        {
            continue;
        }
        let Some(mapping) = diff.mapping.get(&(node_b, node_a)).cloned() else {
            continue;
        };
        diff.remove_match_mapping(node_b, node_a);
        if diff.after_node_map.get(&holder) == Some(&0) {
            diff.remove_insert_mapping(holder);
        }
        diff.add_mapping(
            node_b,
            holder,
            ASTMapping {
                reason: ASTMappingReason::KeptOperator,
                ..mapping
            },
        );
        moved.push((node_b, holder));
    }
    moved
}

/// The operator half, for the expressions [`follow_right_operands`] moved: elsewhere the leaf
/// pairing is as often right as the parents' (`a << b` -> `a << b << c` keeps the `<<` after `a`,
/// `cpp-nextcloud-desktop-small-change`).
fn keep_operators(ctx: &PassCtx, diff: &mut ASTDiff, parents: Vec<(usize, usize)>) {
    let (before, after) = (ctx.before_metadata(), ctx.after_metadata());
    let partner =
        |map: &FxHashMap<usize, usize>, id: usize| map.get(&id).copied().filter(|&p| p != 0);
    // The unnamed leaf children of `id` reading `text`.
    let unnamed_leaves = |meta: &crate::code::ASTMetadata, id: usize, text: &str| -> Vec<usize> {
        meta.node_info.get(&id).map_or_else(Vec::new, |info| {
            info.children
                .iter()
                .copied()
                .filter(|child| {
                    meta.node_info
                        .get(child)
                        .is_some_and(|c| !c.is_named && c.children.is_empty() && c.text == text)
                })
                .collect()
        })
    };

    let mut repairs = Vec::new();
    for (parent_b, parent_a) in parents {
        let (Some(info_b), Some(info_a)) = (
            before.node_info.get(&parent_b),
            after.node_info.get(&parent_a),
        ) else {
            continue;
        };
        if info_b.children.is_empty() || info_b.kind != info_a.kind {
            continue;
        }
        for &child_b in &info_b.children {
            let Some(leaf_b) = before.node_info.get(&child_b) else {
                continue;
            };
            if leaf_b.is_named || !leaf_b.children.is_empty() || leaf_b.text.trim().is_empty() {
                continue;
            }
            let Some(current) = partner(&diff.before_node_map, child_b) else {
                continue;
            };
            if after.node_to_parent.get(&current) == Some(&parent_a) {
                continue;
            }
            // One leaf reading the same on each side: a position among twins is no identity.
            if unnamed_leaves(before, parent_b, &leaf_b.text).len() != 1 {
                continue;
            }
            let [child_a] = unnamed_leaves(after, parent_a, &leaf_b.text)[..] else {
                continue;
            };
            if partner(&diff.after_node_map, child_a).is_some() {
                continue;
            }
            repairs.push((child_b, current, child_a));
        }
    }
    for (child_b, current, child_a) in repairs {
        // Another repair may have taken either end already.
        if diff.before_node_map.get(&child_b) != Some(&current)
            || partner(&diff.after_node_map, child_a).is_some()
        {
            continue;
        }
        diff.remove_match_mapping(child_b, current);
        if diff.after_node_map.get(&child_a) == Some(&0) {
            diff.remove_insert_mapping(child_a);
        }
        diff.add_mapping(
            child_b,
            child_a,
            ASTMapping::identical(ASTMappingReason::KeptOperator),
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::code::{Code, Language};
    use crate::diff::diff_code;

    /// `settings-example-cpp`, minimized.
    #[test]
    fn an_operator_stays_with_its_expression() {
        let before = Code::from_string(
            "void f() {\n    int largest = 0;\n    std::cout << largest << '\\n';\n}\n",
            &Language::CPP,
        );
        let after = Code::from_string(
            "void f() {\n    long biggest = 0;\n    std::cout << shapes.size() << ' ' << biggest << '\\n';\n}\n",
            &Language::CPP,
        );
        let diff = diff_code(&before, &after).ast.unwrap();
        // The `<<` before `largest`, and the one before `biggest`.
        let operator = |code: &Code, before_word: &str| {
            let start = code.contents.find(&format!("<< {before_word}")).unwrap();
            let mut stack = vec![code.ast.as_ref().unwrap().root_node()];
            while let Some(node) = stack.pop() {
                if node.kind() == "<<" && node.start_byte() == start {
                    return node.id();
                }
                let mut cursor = node.walk();
                stack.extend(node.children(&mut cursor));
            }
            panic!("no operator");
        };
        assert_eq!(
            diff.before_node_map.get(&operator(&before, "largest")),
            Some(&operator(&after, "biggest"))
        );
    }
}
