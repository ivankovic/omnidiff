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

//! Phase 9b: a factory call replaced by a constructor names the same thing in its receiver and its
//! type. `Map.of(name, age)` -> `new Person(name, age)` (`settings-example-java`) and
//! `Tuple.Create(..)` -> `new Person(..)` (`settings-example-csharp`) keep their arguments, which
//! the tree edit distance pairs, but a call and a construction are different kinds, so the
//! receiver is deleted and the type inserted. The reader sees what is built change from a `Map` to
//! a `Person`.
//!
//! An unpaired call whose argument list is paired with the argument list of an unpaired
//! construction has its receiver - the call's `object`, or the `expression`/`object` of the member
//! access it calls - paired with the construction's `type` (`constructor` in JavaScript), when both
//! are single unpaired leaves.

use crate::diff::{ASTDiff, ASTMapping, ASTMappingReason, PassCtx};
use tree_sitter::Node;

const CALLS: &[&str] = &[
    "method_invocation",
    "invocation_expression",
    "call_expression",
];
const CONSTRUCTIONS: &[&str] = &["object_creation_expression", "new_expression"];

/// The call's receiver leaf: `Map` in `Map.of(..)`.
fn receiver<'t>(call: Node<'t>) -> Option<Node<'t>> {
    let callee = call.child_by_field_name("object").or_else(|| {
        let function = call.child_by_field_name("function")?;
        function
            .child_by_field_name("expression")
            .or_else(|| function.child_by_field_name("object"))
    })?;
    (callee.child_count() == 0).then_some(callee)
}

fn arguments<'t>(node: Node<'t>) -> Option<Node<'t>> {
    node.child_by_field_name("arguments")
}

pub fn solve(ctx: &PassCtx, diff: &mut ASTDiff) {
    let unpaired =
        |map: &rustc_hash::FxHashMap<usize, usize>, id: usize| map.get(&id).is_none_or(|&p| p == 0);
    let mut pairs = Vec::new();
    for node in ctx.node_cache.before.values() {
        if !CALLS.contains(&node.kind()) || !unpaired(&diff.before_node_map, node.id()) {
            continue;
        }
        let (Some(receiver), Some(args_b)) = (receiver(*node), arguments(*node)) else {
            continue;
        };
        let Some(&args_a) = diff.before_node_map.get(&args_b.id()) else {
            continue;
        };
        let Some(construction) = ctx
            .node_cache
            .after
            .get(&args_a)
            .and_then(|args| args.parent())
        else {
            continue;
        };
        if !CONSTRUCTIONS.contains(&construction.kind())
            || !unpaired(&diff.after_node_map, construction.id())
            || arguments(construction).map(|a| a.id()) != Some(args_a)
        {
            continue;
        }
        let Some(ty) = construction
            .child_by_field_name("type")
            .or_else(|| construction.child_by_field_name("constructor"))
        else {
            continue;
        };
        if ty.child_count() != 0
            || !unpaired(&diff.before_node_map, receiver.id())
            || !unpaired(&diff.after_node_map, ty.id())
        {
            continue;
        }
        pairs.push((receiver.id(), ty.id(), receiver.kind() != ty.kind()));
    }
    for (b, a, cross_kind) in pairs {
        if diff.before_node_map.get(&b) == Some(&0) {
            diff.remove_delete_mapping(b);
        }
        if diff.after_node_map.get(&a) == Some(&0) {
            diff.remove_insert_mapping(a);
        }
        // `HumanOperation` convention, as `classify_match`: a cross-kind pair (`identifier` ->
        // `type_identifier`) is `MatchButNotIdentical`, `Update` only within one kind.
        let mapping = if cross_kind {
            ASTMapping::matched_not_identical(ASTMappingReason::FactoryConstructor)
        } else {
            ASTMapping::updated(ASTMappingReason::FactoryConstructor)
        };
        diff.add_mapping(b, a, mapping);
    }
}

#[cfg(test)]
mod tests {
    use crate::code::{Code, Language};
    use crate::diff::diff_code;

    fn leaf(code: &Code, text: &str) -> usize {
        let start = code.contents.find(text).unwrap();
        let mut stack = vec![code.ast.as_ref().unwrap().root_node()];
        while let Some(node) = stack.pop() {
            if node.child_count() == 0 && node.start_byte() == start {
                return node.id();
            }
            let mut cursor = node.walk();
            stack.extend(node.children(&mut cursor));
        }
        panic!("no leaf {text}");
    }

    /// `settings-example-java`, minimized.
    #[test]
    fn a_factory_receiver_pairs_with_the_constructed_type() {
        let before = Code::from_string(
            "class A {\n  Object make(String name, int age) {\n    return Map.of(name, age);\n  }\n}\n",
            &Language::Java,
        );
        let after = Code::from_string(
            "class A {\n  Object make(String name, int age) {\n    return new Person(name, age);\n  }\n}\n",
            &Language::Java,
        );
        let diff = diff_code(&before, &after).ast.unwrap();
        assert_eq!(
            diff.before_node_map.get(&leaf(&before, "Map")),
            Some(&leaf(&after, "Person"))
        );
    }
}
