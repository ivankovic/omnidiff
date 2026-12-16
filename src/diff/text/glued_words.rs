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
//! A piece the tree adds or removes that the text reads as part of a word: Vim's `set expandtab`
//! -> `set noexpandtab` parses as a new `no_option` node around the kept `option_name`, so the
//! walk paints `no` inserted and `expandtab` unchanged. On screen `noexpandtab` is one word, and
//! the `Extended` paintings read it as the word renamed, `expandtab` -> `noexpandtab` painted
//! `Update` whole on both sides (`settings-example-vim`); `Minimal` keeps the narrow `no`.
//!
//! Only a run of word characters (letters, digits, `_`) inserted or deleted on one row, glued with
//! no separator to an unchanged word whose counterpart on the other side is that whole word, and
//! either the kept word and its counterpart are each a whole leaf of the tree (Vim's option), or
//! the whole word lies inside one string, scalar, literal or comment leaf on each side, where a
//! word that gained or lost letters is a changed word of a string, painted whole. HTML prose
//! (`office` losing `fice` around a move) and a Ruby symbol gaining `_id` are neither, and their
//! paintings read them otherwise. Measured 2026-12-15 over the painted corpus: three fixtures
//! better (two SQL ones exact), none worse.

use super::{RangeMatch, TextOperation};
use crate::code::Code;
use crate::diff::text_range::TextRange;

/// Whether `[from, to)` on `row` lies inside one string, scalar, literal or comment leaf of
/// `code`'s tree: a word of a string that gained or lost letters (`rm -f` -> `rm -force` in a YAML
/// block scalar, `pg_dist_tenant_schema` -> `pg_dist_schema` in an SQL literal) is the word changed,
/// painted whole as a changed word of a string is. Prose (HTML `text`) and symbols are not.
fn inside_string_leaf(code: &Code, row: usize, from: usize, to: usize) -> bool {
    let Some(tree) = code.ast.as_ref() else {
        return false;
    };
    let start = tree_sitter::Point { row, column: from };
    let end = tree_sitter::Point { row, column: to };
    tree.root_node()
        .descendant_for_point_range(start, end)
        .is_some_and(|node| {
            let kind = node.kind();
            node.child_count() == 0
                && (kind.contains("string")
                    || kind.contains("scalar")
                    || kind.contains("literal")
                    || crate::diff::nodes::is_comment(kind))
        })
}

/// Whether `[from, to)` on `row` is exactly one leaf of `code`'s tree: the kept word is a token of
/// its own (Vim's `option_name`), not part of a longer one or of prose (`office` in an HTML text
/// losing `fice` is a word cut short, not a renamed token).
fn is_whole_leaf(code: &Code, row: usize, from: usize, to: usize) -> bool {
    let Some(tree) = code.ast.as_ref() else {
        return false;
    };
    let start = tree_sitter::Point { row, column: from };
    let end = tree_sitter::Point { row, column: to };
    tree.root_node()
        .descendant_for_point_range(start, end)
        .is_some_and(|node| {
            node.child_count() == 0 && node.start_position() == start && node.end_position() == end
        })
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Where `(row, column)` inside `range`, an `Identical` range, lands on the other side: the same
/// offset from its destination's start on its first row, the same column on a later row (an
/// identical text has the same rows after its first).
fn landing(range: &RangeMatch, row: usize, column: usize) -> (usize, usize) {
    let (source, destination) = (&range.source, &range.destination);
    if row == source.start_row {
        (
            destination.start_row,
            destination.start_column + (column - source.start_column),
        )
    } else {
        (destination.start_row + (row - source.start_row), column)
    }
}

fn contains(range: &TextRange, row: usize, from: usize, to: usize) -> bool {
    (range.start_row, range.start_column) <= (row, from)
        && (row, to) <= (range.end_row, range.end_column)
}

fn overlaps(range: &TextRange, row: usize, from: usize, to: usize) -> bool {
    (range.start_row, range.start_column) < (row, to)
        && (row, from) < (range.end_row, range.end_column)
}

/// Replaces `[from, to)` on `row` of `ranges` with `replacement`, trimming the `Identical` ranges
/// it cuts into and dropping zero-width ones inside it. `None`, changing nothing, when anything
/// else lies there.
fn carve(
    ranges: &[RangeMatch],
    row: usize,
    from: usize,
    to: usize,
    replacement: RangeMatch,
) -> Option<Vec<RangeMatch>> {
    let mut out = Vec::with_capacity(ranges.len() + 2);
    for range in ranges {
        let source = &range.source;
        if source.is_empty() {
            let at = (source.start_row, source.start_column);
            if (row, from) <= at && at <= (row, to) {
                continue;
            }
            out.push(range.clone());
            continue;
        }
        if !overlaps(source, row, from, to) {
            out.push(range.clone());
            continue;
        }
        if range.operation != TextOperation::Identical {
            // The piece itself, inserted or deleted: what the update replaces.
            if !contains(
                &replacement.source,
                source.start_row,
                source.start_column,
                source.end_column,
            ) || source.start_row != source.end_row
            {
                return None;
            }
            continue;
        }
        if (source.start_row, source.start_column) < (row, from) {
            let (end_row, end_column) = landing(range, row, from);
            out.push(RangeMatch {
                source: TextRange::new(source.start_row, source.start_column, row, from),
                destination: TextRange::new(
                    range.destination.start_row,
                    range.destination.start_column,
                    end_row,
                    end_column,
                ),
                operation: TextOperation::Identical,
            });
        }
        if (row, to) < (source.end_row, source.end_column) {
            let (start_row, start_column) = landing(range, row, to);
            out.push(RangeMatch {
                source: TextRange::new(row, to, source.end_row, source.end_column),
                destination: TextRange::new(
                    start_row,
                    start_column,
                    range.destination.end_row,
                    range.destination.end_column,
                ),
                operation: TextOperation::Identical,
            });
        }
    }
    let at = out
        .iter()
        .position(|range| (range.source.start_row, range.source.start_column) >= (row, to))
        .unwrap_or(out.len());
    out.insert(at, replacement);
    Some(out)
}

/// One glued word on `side`'s ranges made an update on both sides, or `None` when there is none.
fn one_glued_word(
    ranges: &[RangeMatch],
    code: &Code,
    other_ranges: &[RangeMatch],
    other_code: &Code,
    piece_operation: TextOperation,
) -> Option<(Vec<RangeMatch>, Vec<RangeMatch>)> {
    let lines: Vec<&[u8]> = code.contents.split('\n').map(str::as_bytes).collect();
    let other_lines: Vec<&[u8]> = other_code.contents.split('\n').map(str::as_bytes).collect();
    for piece in ranges {
        let source = &piece.source;
        if piece.operation != piece_operation
            || source.start_row != source.end_row
            || source.is_empty()
        {
            continue;
        }
        let row = source.start_row;
        let Some(line) = lines.get(row) else {
            continue;
        };
        let (from, to) = (source.start_column, source.end_column);
        if to > line.len() || !line[from..to].iter().all(|&byte| is_word(byte)) {
            continue;
        }
        let mut start = from;
        while start > 0 && is_word(line[start - 1]) {
            start -= 1;
        }
        let mut end = to;
        while end < line.len() && is_word(line[end]) {
            end += 1;
        }
        if (start, end) == (from, to) {
            continue;
        }
        // Each glued part lies in one unchanged range; its counterpart is where that lands.
        let counterpart = |part_from: usize, part_to: usize| {
            ranges
                .iter()
                .find(|range| {
                    range.operation == TextOperation::Identical
                        && contains(&range.source, row, part_from, part_to)
                })
                .map(|range| (landing(range, row, part_from), landing(range, row, part_to)))
        };
        let left = (start < from).then(|| counterpart(start, from));
        let right = (to < end).then(|| counterpart(to, end));
        let (Some(first), Some(last)) = (left.or(right).flatten(), right.or(left).flatten()) else {
            continue;
        };
        if matches!(left, Some(None)) || matches!(right, Some(None)) {
            continue;
        }
        let (other_row, other_start) = first.0;
        let (last_row, other_end) = last.1;
        if last_row != other_row || other_end <= other_start {
            continue;
        }
        // With a part on each side the two must meet on the other side: the piece sat between.
        if left.is_some() && right.is_some() && first.1 != last.0 {
            continue;
        }
        // The counterpart is a whole word there.
        let Some(other_line) = other_lines.get(other_row) else {
            continue;
        };
        let whole = other_end <= other_line.len()
            && (other_start == 0 || !is_word(other_line[other_start - 1]))
            && (other_end == other_line.len() || !is_word(other_line[other_end]));
        let kept_leaves = [(start, from), (to, end)]
            .into_iter()
            .filter(|(part_from, part_to)| part_from < part_to)
            .all(|(part_from, part_to)| is_whole_leaf(code, row, part_from, part_to));
        let tokens = kept_leaves && is_whole_leaf(other_code, other_row, other_start, other_end);
        let in_strings = inside_string_leaf(code, row, start, end)
            && inside_string_leaf(other_code, other_row, other_start, other_end);
        if !whole || !(tokens || in_strings) {
            continue;
        }
        let here = TextRange::new(row, start, row, end);
        let there = TextRange::new(other_row, other_start, other_row, other_end);
        let updated = carve(
            ranges,
            row,
            start,
            end,
            RangeMatch {
                source: here.clone(),
                destination: there.clone(),
                operation: TextOperation::Update,
            },
        )?;
        let other_updated = carve(
            other_ranges,
            other_row,
            other_start,
            other_end,
            RangeMatch {
                source: there,
                destination: here,
                operation: TextOperation::Update,
            },
        )?;
        return Some((updated, other_updated));
    }
    None
}

/// Every glued word of the two sides, painted `Update` whole on both: pieces inserted on the
/// after side, then pieces deleted on the before side.
pub(crate) fn glued_words_as_updates(
    before_ranges: &mut Vec<RangeMatch>,
    after_ranges: &mut Vec<RangeMatch>,
    before: &Code,
    after: &Code,
) {
    // Each round removes one piece, so this ends; the bound is a guard.
    for _ in 0..before_ranges.len() + after_ranges.len() {
        if let Some((after, before)) = one_glued_word(
            after_ranges,
            after,
            before_ranges,
            before,
            TextOperation::Insert,
        ) {
            *after_ranges = after;
            *before_ranges = before;
            continue;
        }
        if let Some((before, after)) = one_glued_word(
            before_ranges,
            before,
            after_ranges,
            after,
            TextOperation::Delete,
        ) {
            *before_ranges = before;
            *after_ranges = after;
            continue;
        }
        break;
    }
}
