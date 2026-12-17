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
//! Phase 9b, after every pass that can pair a leaf: a name paired with a node that wraps the same name in
//! punctuation is re-paired with that name. Perl's `@lengths` -> `@$lengths` dereferences a new
//! scalar: the tree edit distance pairs the before `varname` `lengths` with the after `varname`
//! `$lengths`, whose own `varname` `lengths` it leaves unpaired, so the name paints renamed on one
//! side and inserted on the other. A reader sees a `$` added in front of a kept name
//! (`settings-example-perl`).
//!
//! Only when the wrapping adds no letters or digits, and the name is the one leaf of its kind and
//! text inside, unpaired: a wrapper adding words is an edit of its own. 2026-12-17:
//! settings-example-perl Extended 17 -> 3, Minimal 7 -> 0; nothing else changed.

use crate::code::ASTMetadata;
use crate::diff::{ASTDiff, ASTMapping, ASTMappingReason, PassCtx};

/// The one unpaired leaf under `wrapper` with `leaf`'s kind and text, when `wrapper`'s text adds
/// only punctuation around it.
fn wrapped_twin(
    leaf_side: &ASTMetadata,
    leaf: usize,
    wrapper_side: &ASTMetadata,
    wrapper: usize,
    wrapper_map: &rustc_hash::FxHashMap<usize, usize>,
) -> Option<usize> {
    let leaf_info = leaf_side.node_info.get(&leaf)?;
    let wrapper_info = wrapper_side.node_info.get(&wrapper)?;
    if !leaf_info.children.is_empty() || wrapper_info.children.is_empty() {
        return None;
    }
    let text = &leaf_info.text;
    // Every leaf under the wrapper, unpaired; the wrapper and its inner nodes own no text of their
    // own (metadata keeps only leaves' text).
    let mut found = None;
    let mut added = String::new();
    let mut stack = vec![wrapper];
    while let Some(id) = stack.pop() {
        let info = wrapper_side.node_info.get(&id)?;
        if id != wrapper && wrapper_map.get(&id).is_some_and(|&partner| partner != 0) {
            return None;
        }
        if info.children.is_empty() {
            if info.kind == leaf_info.kind && info.text == *text && found.is_none() {
                found = Some(id);
            } else {
                added.push_str(&info.text);
            }
        } else if info.owned_text_hash != 0 {
            return None;
        }
        stack.extend(info.children.iter().copied());
    }
    if added.is_empty() || added.chars().any(char::is_alphanumeric) {
        return None;
    }
    found
}

pub fn solve(ctx: &PassCtx, diff: &mut ASTDiff) {
    let (before, after) = (ctx.before_metadata(), ctx.after_metadata());
    let mut pairs: Vec<(usize, usize)> = diff
        .mapping
        .keys()
        .filter(|&&(b, a)| b != 0 && a != 0)
        .copied()
        .collect();
    pairs.sort_unstable();
    for (b, a) in pairs {
        // A name kept in a wrapper the after side added, or one the before side had.
        let repaired = if let Some(twin) = wrapped_twin(before, b, after, a, &diff.after_node_map) {
            Some((b, twin))
        } else {
            wrapped_twin(after, a, before, b, &diff.before_node_map).map(|twin| (twin, a))
        };
        let Some((new_b, new_a)) = repaired else {
            continue;
        };
        diff.remove_match_mapping(b, a);
        if diff.before_node_map.get(&new_b) == Some(&0) {
            diff.remove_delete_mapping(new_b);
        }
        if diff.after_node_map.get(&new_a) == Some(&0) {
            diff.remove_insert_mapping(new_a);
        }
        diff.add_mapping(
            new_b,
            new_a,
            ASTMapping::identical(ASTMappingReason::SigiledLeaf),
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::code::{Code, Language};
    use crate::diff::diff_code;

    /// `@lengths` -> `@$lengths` in `settings-example-perl`, whose renames pair the before name
    /// with the after `varname` around the new scalar.
    #[test]
    fn a_name_behind_a_new_sigil_keeps_its_partner() {
        let before = Code::from_string(
            include_str!("../test/data/diffs/handmade/settings-example-perl/before.pl.test"),
            &Language::Perl,
        );
        let after = Code::from_string(
            include_str!("../test/data/diffs/handmade/settings-example-perl/after.pl.test"),
            &Language::Perl,
        );
        let diff = diff_code(&before, &after).ast.unwrap();
        // The leaf `varname` holding `lengths` on the `my $longest = ..` row.
        let name = |code: &Code| {
            let root = code.ast.as_ref().unwrap().root_node();
            let row = code
                .contents
                .lines()
                .position(|line| line.starts_with("my $longest"))
                .expect("the longest row");
            let mut stack = vec![root];
            let mut found = None;
            while let Some(node) = stack.pop() {
                if node.kind() == "varname"
                    && node.child_count() == 0
                    && node.start_position().row == row
                    && node.utf8_text(code.contents.as_bytes()) == Ok("lengths")
                {
                    found = Some(node.id());
                }
                let mut cursor = node.walk();
                stack.extend(node.children(&mut cursor));
            }
            found.expect("the name on the row")
        };
        assert_eq!(
            diff.before_node_map.get(&name(&before)),
            Some(&name(&after))
        );
    }
}
