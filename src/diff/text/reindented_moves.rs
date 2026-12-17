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

//! The indentation of a block that moved into a new construct unchanged but for that
//! indentation: a `for` loop wrapped in a new `if`. The walk paints the block one `Move` from
//! its first token, so the deeper side's extra indentation on every later row reads moved, and
//! neither side's first-row indentation is painted at all. The `Extended` paintings paint the
//! after side's extra indentation, from column 0 on every row, as what it is, whitespace the
//! change added (`Insert`), and the indentation the two sides share `Move` with the block, on the
//! first row too (`java-add-exception-handling`, and thirteen of the sixteen settings examples,
//! `settings-example-python`'s `for shelf in shelves:` under a new `if __debug__:`). Measured
//! 2026-12-13 over the painted corpus: 27 fixtures better, none worse.
//!
//! Only a pure reindent qualifies: both sides open their first row with the block, the two have
//! as many rows, and every later row reads the same past an indentation that differs by the
//! first row's. Only a block the after side indents deeper, wrapped into something new: a block
//! unwrapped out of its construct is left unpainted, indentation and all
//! (`html-mozilla-firefox-firefox-remove-li-around-button`'s buttons out of their `<li>`), which
//! the symmetric rule, painting the removed indentation `Delete`, measured +384 bytes worse there.
//! A block whose rows were also edited is split row by row instead ([`split_reindented_rows`]):
//! each after row whose first token moved, from a row the before side indents less. Measured
//! 2026-12-16: 40 fixtures better, 4 worse (-685/+104 bytes). Anything else is left as the walk
//! painted it. `Extended` only
//! ([`RenderOptions::leading_whitespace`](super::RenderOptions)): `Minimal` paints no indentation.

use super::{RangeMatch, TextOperation};
use crate::diff::text_range::TextRange;

/// `ranges` of one side with every reindented block's `Move` split as the module describes.
/// `source` is that side's text, `other` the other side's; `is_before` says which side this is.
pub(super) fn split_reindented_moves(
    ranges: Vec<RangeMatch>,
    source: &str,
    other: &str,
    is_before: bool,
) -> Vec<RangeMatch> {
    let lines: Vec<&str> = source.split('\n').collect();
    let other_lines: Vec<&str> = other.split('\n').collect();
    // The first row's indentation, which the split paints, must be no other range's already.
    let indentation_is_free = |range: &RangeMatch| {
        let indentation = TextRange::new(
            range.source.start_row,
            0,
            range.source.start_row,
            range.source.start_column,
        );
        !ranges
            .iter()
            .any(|other| other != range && other.source.intersects(&indentation))
    };
    let mut result = Vec::with_capacity(ranges.len());
    for range in ranges.iter().cloned() {
        if !indentation_is_free(&range) {
            result.push(range);
            continue;
        }
        match reindent(&range, &lines, &other_lines) {
            Some(delta) if delta > 0 && !is_before => {
                result.extend(split_deeper_side(
                    &range,
                    &lines,
                    delta as usize,
                    TextOperation::Insert,
                ));
            }
            Some(delta) if delta < 0 && is_before => {
                let mut extended = range;
                extended.source.start_column = 0;
                result.push(extended);
            }
            _ => result.push(range),
        }
    }
    result
}

/// The after side's rows that moved one by one into something deeper: a row whose first token
/// is in a `Move` and whose partner row on the before side is indented less paints the extra
/// columns `Insert` and the indentation both share `Move`, as [`split_reindented_moves`] paints a
/// pure reindent's. A block whose rows were also edited is no pure reindent, but its `Extended`
/// painting reads the same (`settings-example-sql`'s query wrapped into a new `WITH recent AS (`,
/// whose `name` became `full_name`). A row whose indentation another range claims is left alone.
pub(super) fn split_reindented_rows(
    ranges: Vec<RangeMatch>,
    source: &str,
    other: &str,
) -> Vec<RangeMatch> {
    let lines: Vec<&str> = source.split('\n').collect();
    let other_lines: Vec<&str> = other.split('\n').collect();
    let indentation = |line: &str| line.len() - line.trim_start_matches([' ', '\t']).len();
    let start = |r: &TextRange| (r.start_row, r.start_column);
    let end = |r: &TextRange| (r.end_row, r.end_column);
    // `(row, delta, indentation, index of the `Move` holding the row's first token)`.
    let mut carves: Vec<(usize, usize, usize, usize)> = Vec::new();
    // Line-break `Move`s that give up the indentation they reach into.
    let mut trimmed: Vec<usize> = Vec::new();
    for (row, line) in lines.iter().enumerate() {
        let depth = indentation(line);
        if depth == 0 || line.trim().is_empty() {
            continue;
        }
        let Some(index) = ranges.iter().position(|range| {
            range.operation == TextOperation::Move
                && start(&range.source) <= (row, depth)
                && (row, depth) < end(&range.source)
        }) else {
            continue;
        };
        let holder = &ranges[index];
        let indentation_range = TextRange::new(row, 0, row, depth);
        // A `Move` the walk merged over the line break before the row, reaching only into its
        // indentation, gives that indentation up (`<shelf>` under a new `<floor>`,
        // `settings-example-xml`).
        let line_break_only = |range: &RangeMatch| {
            range.operation == TextOperation::Move
                && range.source.end_row == row
                && range.source.end_column <= depth
                && range.source.start_row + 1 == row
                && lines
                    .get(range.source.start_row)
                    .is_some_and(|above| range.source.start_column >= above.len())
        };
        if ranges.iter().enumerate().any(|(other_index, range)| {
            other_index != index
                && range.operation != TextOperation::Identical
                && !range.source.is_empty()
                && range.source.intersects(&indentation_range)
                && !line_break_only(range)
        }) {
            continue;
        }
        let (s, d) = (&holder.source, &holder.destination);
        let partner_row = if s.start_row == row {
            d.start_row
        } else if d.end_row - d.start_row == s.end_row - s.start_row {
            d.start_row + (row - s.start_row)
        } else if d.end_row >= s.end_row - row {
            // Rows folded or unfolded above it inside the `Move`: the rows after them line up
            // from its end (2026-12-17: 3 fixtures better, none worse).
            d.end_row - (s.end_row - row)
        } else {
            continue;
        };
        let Some(partner) = other_lines.get(partner_row) else {
            continue;
        };
        let partner_depth = indentation(partner);
        if partner_depth >= depth
            || partner.trim_start().bytes().next() != line.trim_start().bytes().next()
        {
            continue;
        }
        for (other_index, range) in ranges.iter().enumerate() {
            if other_index != index && line_break_only(range) {
                trimmed.push(other_index);
            }
        }
        carves.push((row, depth - partner_depth, depth, index));
    }
    if carves.is_empty() {
        return ranges;
    }
    let mut result = Vec::with_capacity(ranges.len() + 2 * carves.len());
    for (index, mut range) in ranges.into_iter().enumerate() {
        if trimmed.contains(&index) {
            range.source.end_column = 0;
        }
        let rows: Vec<&(usize, usize, usize, usize)> =
            carves.iter().filter(|carve| carve.3 == index).collect();
        if rows.is_empty() {
            result.push(range);
            continue;
        }
        let piece = |source: TextRange, operation: TextOperation| RangeMatch {
            source,
            destination: range.destination.clone(),
            operation,
        };
        // The shared indentation goes with the `Move` after it: a piece of blanks alone would be
        // trimmed away, and the `Insert` grown back over it.
        let mut from = start(&range.source);
        for &&(row, delta, _, _) in &rows {
            if from < (row, 0) {
                result.push(piece(
                    TextRange::new(from.0, from.1, row, 0),
                    TextOperation::Move,
                ));
            }
            result.push(piece(
                TextRange::new(row, 0, row, delta),
                TextOperation::Insert,
            ));
            from = (row, delta);
        }
        if from < end(&range.source) {
            result.push(piece(
                TextRange::new(
                    from.0,
                    from.1,
                    range.source.end_row,
                    range.source.end_column,
                ),
                TextOperation::Move,
            ));
        }
    }
    result
}

/// The indentation `range`'s side has beyond the other side's, when `range` is a `Move` of a
/// block whose every row is the other side's reindented by that much; `None` otherwise.
fn reindent(range: &RangeMatch, lines: &[&str], other_lines: &[&str]) -> Option<isize> {
    if range.operation != TextOperation::Move {
        return None;
    }
    let (s, d) = (&range.source, &range.destination);
    let last_row = |r: &TextRange| {
        if r.end_column == 0 && r.end_row > r.start_row {
            r.end_row - 1
        } else {
            r.end_row
        }
    };
    let (s_last, d_last) = (last_row(s), last_row(d));
    if s_last == s.start_row || s_last - s.start_row != d_last - d.start_row {
        return None;
    }
    if s.start_column == d.start_column {
        return None;
    }
    let indentation = |line: &str| line.len() - line.trim_start().len();
    let opens = |lines: &[&str], r: &TextRange| {
        lines
            .get(r.start_row)
            .is_some_and(|line| indentation(line) == r.start_column)
    };
    if !opens(lines, s) || !opens(other_lines, d) {
        return None;
    }
    let delta = s.start_column as isize - d.start_column as isize;
    for offset in 0..=(s_last - s.start_row) {
        let (line, other_line) = (
            lines.get(s.start_row + offset)?,
            other_lines.get(d.start_row + offset)?,
        );
        if line.trim().is_empty() && other_line.trim().is_empty() {
            continue;
        }
        if line.trim_start() != other_line.trim_start()
            || indentation(line) as isize - indentation(other_line) as isize != delta
        {
            return None;
        }
    }
    Some(delta)
}

/// The deeper side's block: every row's extra `delta` columns painted `added`, the rest, the
/// indentation both sides share included, still the `Move`.
fn split_deeper_side(
    range: &RangeMatch,
    lines: &[&str],
    delta: usize,
    added: TextOperation,
) -> Vec<RangeMatch> {
    let s = &range.source;
    let piece = |source: TextRange, operation: TextOperation| RangeMatch {
        source,
        destination: range.destination.clone(),
        operation,
    };
    let mut pieces = vec![piece(
        TextRange::new(s.start_row, 0, s.start_row, delta),
        added.clone(),
    )];
    let mut move_start = (s.start_row, delta);
    for row in s.start_row + 1..=s.end_row {
        let carve = lines
            .get(row)
            .is_some_and(|line| line.len() >= delta && !line.trim().is_empty())
            && (row, delta) <= (s.end_row, s.end_column);
        if !carve {
            continue;
        }
        pieces.push(piece(
            TextRange::new(move_start.0, move_start.1, row, 0),
            TextOperation::Move,
        ));
        pieces.push(piece(TextRange::new(row, 0, row, delta), added.clone()));
        move_start = (row, delta);
    }
    pieces.push(piece(
        TextRange::new(move_start.0, move_start.1, s.end_row, s.end_column),
        TextOperation::Move,
    ));
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved(source: TextRange, destination: TextRange) -> RangeMatch {
        RangeMatch {
            source,
            destination,
            operation: TextOperation::Move,
        }
    }

    const SHALLOW: &str = "for x in xs:\n    f(x)\n";
    const DEEP: &str = "if y:\n    for x in xs:\n        f(x)\n";

    /// The after side, deeper: every row's added columns `Insert`, the rest still the `Move`.
    #[test]
    fn a_block_wrapped_anew_paints_its_added_indentation_inserted() {
        let range = moved(TextRange::new(1, 4, 3, 0), TextRange::new(0, 0, 2, 0));
        let pieces = split_reindented_moves(vec![range], DEEP, SHALLOW, false);
        let read: Vec<_> = pieces
            .iter()
            .map(|p| {
                let s = &p.source;
                (
                    p.operation.clone(),
                    s.start_row,
                    s.start_column,
                    s.end_row,
                    s.end_column,
                )
            })
            .collect();
        assert_eq!(
            read,
            vec![
                (TextOperation::Insert, 1, 0, 1, 4),
                (TextOperation::Move, 1, 4, 2, 0),
                (TextOperation::Insert, 2, 0, 2, 4),
                (TextOperation::Move, 2, 4, 3, 0),
            ]
        );
    }

    /// The before side, shallower: its `Move` takes the first row's indentation along.
    #[test]
    fn the_shallower_side_moves_from_column_zero() {
        let shallow = "def f():\n    for x in xs:\n        g(x)\n";
        let deep = "def f():\n    if y:\n        for x in xs:\n            g(x)\n";
        let range = moved(TextRange::new(1, 4, 3, 0), TextRange::new(2, 8, 4, 0));
        let pieces = split_reindented_moves(vec![range], shallow, deep, true);
        assert_eq!(pieces.len(), 1);
        assert_eq!(pieces[0].source, TextRange::new(1, 0, 3, 0));
    }

    /// A block unwrapped out of its construct, or one whose rows changed, is left alone.
    #[test]
    fn only_a_pure_reindent_into_something_new_is_split() {
        let range = moved(TextRange::new(1, 4, 3, 0), TextRange::new(0, 0, 2, 0));
        assert_eq!(
            split_reindented_moves(vec![range.clone()], DEEP, SHALLOW, true),
            vec![range.clone()]
        );
        let edited = "if y:\n    for x in xs:\n        g(x)\n";
        assert_eq!(
            split_reindented_moves(vec![range.clone()], edited, SHALLOW, false),
            vec![range]
        );
    }
}
