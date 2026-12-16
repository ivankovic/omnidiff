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
//! Indentation that is syntax: in Python and YAML
//! ([`crate::code::language::indentation_is_syntax`]) a line's indentation says which block it
//! belongs to, so re-indenting it can change what the code does. `send('done')` dedented out of
//! an `if active:` runs whatever `active` is (issue #147); the text is the same token for token,
//! so the walk paints nothing, and before this pass omnidiff called the change "whitespace only".
//!
//! Every preset paints such a change, `Minimal` too, as the paintings do
//! (`settings-example-python`, `settings-example-yaml`): on a line kept on both sides whose block
//! nesting changed, the indentation it gained is painted `Insert` from column 0, the indentation
//! it lost `Delete`; and a block opener, the new line right above lines moved under it (`if
//! __debug__:`, YAML's `matrix:`), paints its own indentation `Insert` with it, as it is the line
//! that added the indentation (`Delete` for a removed opener that lines came out from under).
//!
//! Only where the nesting changed: the line's first token sits inside a different number of
//! indentation blocks (Python `block`, YAML `block_mapping`/`block_sequence`) on the two sides. A
//! whole file re-indented from two spaces to four keeps every block and stays a whitespace-only
//! change, which `Minimal` leaves unpainted. A continuation line inside brackets is never judged:
//! its indentation is not syntax. Lines are lined up by the tree mapping: what the row's first
//! token opens (a statement, a clause, a mapping pair) with its partner, which must open its own
//! row too, so a line that changed besides moving (`node: [` -> `node-version: [18, 20]`) is
//! lined up as well, and one rewritten around a token that survived is not.
//!
//! The runs reach the display filter by their destination: an `Insert`/`Delete` run of a row's
//! indentation whose destination is a non-empty range, the counterpart row on the other side, is
//! one of these ([`is_syntax_indentation_run`]), shown under every preset. Other indentation runs
//! (`new_line_breaks`) carry an empty destination and stay `Extended`'s.

use std::collections::HashMap;

use tree_sitter::{Node, Point};

use super::{RangeMatch, TextOperation};
use crate::code::Code;
use crate::diff::text_range::TextRange;
use crate::diff::{ASTDiff, NodeCache};

/// Whether `range` is a run this pass built: see the module doc.
pub(crate) fn is_syntax_indentation_run(lines: &[&str], range: &RangeMatch) -> bool {
    matches!(
        range.operation,
        TextOperation::Insert | TextOperation::Delete
    ) && !range.destination.is_empty()
        && super::new_line_breaks::is_indentation_run(lines, &range.source)
}

fn is_spacing(byte: u8) -> bool {
    byte == b' ' || byte == b'\t'
}

/// The leading spacing of `line`, in bytes.
fn indentation_of(line: &str) -> usize {
    line.bytes().take_while(|&byte| is_spacing(byte)).count()
}

/// The kinds whose children a line's indentation places.
fn is_indentation_block(kind: &str) -> bool {
    matches!(kind, "block" | "block_mapping" | "block_sequence")
}

/// How many indentation blocks enclose `node`.
fn nesting(node: Node) -> usize {
    let mut depth = 0;
    let mut current = node.parent();
    while let Some(parent) = current {
        if is_indentation_block(parent.kind()) {
            depth += 1;
        }
        current = parent.parent();
    }
    depth
}

/// Whether `node` sits inside brackets opened on an earlier row than `row`.
fn continues_inside_brackets(node: Node, row: usize) -> bool {
    let mut current = Some(node);
    while let Some(ancestor) = current {
        if ancestor.start_position().row < row
            && ancestor
                .child(0)
                .is_some_and(|first| !first.is_named() && ["(", "[", "{"].contains(&first.kind()))
        {
            return true;
        }
        current = ancestor.parent();
    }
    false
}

/// The leaf that opens `row` of `code`, at its indentation, if one starts exactly there and the
/// row is not a continuation line.
fn row_opener<'tree>(code: &'tree Code, lines: &[&str], row: usize) -> Option<Node<'tree>> {
    let line = lines.get(row)?.strip_suffix('\r').unwrap_or(lines[row]);
    if line.trim().is_empty() {
        return None;
    }
    let point = Point {
        row,
        column: indentation_of(line),
    };
    let leaf = code
        .ast
        .as_ref()?
        .root_node()
        .descendant_for_point_range(point, point)?;
    (leaf.start_position() == point && !continues_inside_brackets(leaf, row)).then_some(leaf)
}

/// What `leaf`, the token opening a row, opens: its highest ancestor starting with it short of
/// an indentation block - a statement, a clause (`elif ...:`), a YAML mapping pair.
fn line_node(leaf: Node) -> Node {
    let mut line = leaf;
    while let Some(parent) = line.parent() {
        if parent.start_byte() != leaf.start_byte()
            || is_indentation_block(parent.kind())
            || parent.parent().is_none()
        {
            break;
        }
        line = parent;
    }
    line
}

/// The node `node` is paired with on the other side, if any.
fn partner<'code>(
    node: Node,
    diff: &ASTDiff,
    others: &rustc_hash::FxHashMap<usize, Node<'code>>,
) -> Option<Node<'code>> {
    diff.mapping_for_node(&node.id())
        .map(|(partner, _)| partner)
        .filter(|&partner| partner != 0)
        .and_then(|partner| others.get(&partner))
        .copied()
}

/// Every leaf of `code` by the row it starts on.
fn leaves_by_row<'code>(
    cache: &rustc_hash::FxHashMap<usize, Node<'code>>,
) -> HashMap<usize, Vec<Node<'code>>> {
    let mut rows: HashMap<usize, Vec<Node<'code>>> = HashMap::new();
    for node in cache.values().filter(|node| node.child_count() == 0) {
        rows.entry(node.start_position().row)
            .or_default()
            .push(*node);
    }
    rows
}

/// The whole of `row`, the destination that marks a run as this pass's.
fn whole_row(lines: &[&str], row: usize) -> TextRange {
    let width = lines
        .get(row)
        .map_or(0, |line| line.strip_suffix('\r').unwrap_or(line).len());
    TextRange::new(row, 0, row, width.max(1))
}

/// The indentation runs of both sides, `(before, after)`, as the module describes; empty outside
/// Python and YAML.
pub(crate) fn syntax_indentation_runs(
    before: &Code,
    after: &Code,
    diff: &ASTDiff,
    node_cache: &NodeCache,
) -> (Vec<RangeMatch>, Vec<RangeMatch>) {
    let language = before.metadata.language.unwrap_or_default();
    if !crate::code::language::indentation_is_syntax(language)
        || before.ast.is_none()
        || after.ast.is_none()
    {
        return (Vec::new(), Vec::new());
    }
    let lines = [
        before.contents.split('\n').collect::<Vec<_>>(),
        after.contents.split('\n').collect::<Vec<_>>(),
    ];
    let codes = [before, after];
    let line = |side: usize, row: usize| -> &str {
        let line = lines[side][row];
        line.strip_suffix('\r').unwrap_or(line)
    };
    let leaves = [
        leaves_by_row(&node_cache.before),
        leaves_by_row(&node_cache.after),
    ];
    // The row of `side` that row `row` is the same line as: its first token is paired with the
    // token opening that row, and either what the two tokens open (a statement, a clause, a mapping
    // pair) is paired too, or every token of the row is paired with one on that row. A line
    // rewritten around a token that survived (`key = self._populate_agent()` keeping only the `key`
    // of `key = self.get_option(...)`) is neither, so it is a new line.
    let counterpart = |side: usize, row: usize| -> Option<usize> {
        let others = if side == 0 {
            &node_cache.after
        } else {
            &node_cache.before
        };
        let leaf = row_opener(codes[side], &lines[side], row)?;
        let token = partner(leaf, diff, others)?;
        let other_row = token.start_position().row;
        let opener = row_opener(codes[1 - side], &lines[1 - side], other_row)?;
        if opener.start_byte() != token.start_byte() {
            return None;
        }
        let lines_paired = partner(line_node(leaf), diff, others)
            .is_some_and(|line| line.id() == line_node(opener).id());
        let tokens_paired = || {
            leaves[side].get(&row).is_some_and(|row_leaves| {
                row_leaves.iter().all(|leaf| {
                    partner(*leaf, diff, others)
                        .is_some_and(|token| token.start_position().row == other_row)
                })
            })
        };
        (lines_paired || tokens_paired()).then_some(other_row)
    };
    // Row -> (width from column 0, counterpart row), per side.
    let mut runs: [HashMap<usize, (usize, usize)>; 2] = [HashMap::new(), HashMap::new()];
    let mut kept: [std::collections::HashSet<usize>; 2] = Default::default();
    let mut moved: Vec<(usize, usize)> = Vec::new();
    for a in 0..lines[1].len() {
        let Some(b) = counterpart(1, a) else {
            continue;
        };
        kept[0].insert(b);
        kept[1].insert(a);
        let (Some(ours), Some(theirs)) = (
            row_opener(after, &lines[1], a),
            row_opener(before, &lines[0], b),
        ) else {
            continue;
        };
        if nesting(line_node(theirs)) == nesting(line_node(ours)) {
            continue;
        }
        let indentation = [
            &line(0, b)[..indentation_of(line(0, b))],
            &line(1, a)[..indentation_of(line(1, a))],
        ];
        if indentation[0] == indentation[1] {
            continue;
        }
        if indentation[1].ends_with(indentation[0]) {
            runs[1].insert(a, (indentation[1].len() - indentation[0].len(), b));
        } else if indentation[0].ends_with(indentation[1]) {
            runs[0].insert(b, (indentation[0].len() - indentation[1].len(), a));
        } else {
            runs[0].insert(b, (indentation[0].len(), a));
            runs[1].insert(a, (indentation[1].len(), b));
        }
        moved.push((b, a));
    }
    // Block openers: on the deeper side, the new row right above the first moved row.
    for &(b, a) in &moved {
        let rows = [b, a];
        let widths = [indentation_of(line(0, b)), indentation_of(line(1, a))];
        let side = if widths[1] > widths[0] { 1 } else { 0 };
        let Some(above) = (0..rows[side])
            .rev()
            .find(|&row| !line(side, row).trim().is_empty())
        else {
            continue;
        };
        let width = indentation_of(line(side, above));
        let new_row = !kept[side].contains(&above)
            && row_opener(codes[side], &lines[side], above).is_some()
            && counterpart(side, above).is_none();
        if new_row && width > 0 && width < widths[side] {
            runs[side].entry(above).or_insert((width, rows[1 - side]));
        }
    }
    let build = |side: usize| -> Vec<RangeMatch> {
        let mut built: Vec<RangeMatch> = runs[side]
            .iter()
            .map(|(&row, &(width, counterpart))| RangeMatch {
                source: TextRange::new(row, 0, row, width),
                destination: whole_row(&lines[1 - side], counterpart),
                operation: if side == 0 {
                    TextOperation::Delete
                } else {
                    TextOperation::Insert
                },
            })
            .collect();
        built.sort_by_key(|range| range.source.start_row);
        built
    };
    (build(0), build(1))
}
