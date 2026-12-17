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

use crate::test;
use anyhow::Result;

use super::plain_text_diff::*;
use super::render_options::*;
use super::summary::*;
use super::*;

fn text_range_on(row: usize, start: usize, end: usize) -> TextRange {
    TextRange::new(row, start, row, end)
}

fn changed(row: usize, start: usize, end: usize) -> RangeMatch {
    RangeMatch {
        source: text_range_on(row, start, end),
        destination: text_range_on(row, start, end),
        operation: TextOperation::Update,
    }
}

/// `args := x` from `var args x`: the blank between the moved `args` and the inserted `:=` takes
/// the insertion under `EXTENDED`, and stays unpainted under `MINIMAL`.
#[test]
fn extended_paints_the_blank_between_two_differently_painted_ranges() {
    let source = "args := x\n";
    let ranges = vec![
        RangeMatch {
            source: text_range_on(0, 0, 4),
            destination: text_range_on(0, 4, 8),
            operation: TextOperation::Move,
        },
        RangeMatch {
            source: text_range_on(0, 5, 7),
            destination: text_range_on(0, 8, 8),
            operation: TextOperation::Insert,
        },
    ];
    let blank = |options| {
        ranges_for_options(&ranges, source, options)
            .into_iter()
            .find(|range| range.source == text_range_on(0, 4, 5))
            .map(|range| range.operation)
    };
    assert_eq!(blank(RenderOptions::EXTENDED), Some(TextOperation::Insert));
    assert_eq!(blank(RenderOptions::MINIMAL), None);
}

fn op_range(start: usize, end: usize, operation: TextOperation) -> RangeMatch {
    RangeMatch {
        source: text_range_on(0, start, end),
        destination: text_range_on(0, start, end),
        operation,
    }
}

/// The painted operation of each byte of row 0 of `source` under `options`, `.` for none.
fn painted_bytes(ranges: &[RangeMatch], source: &str, options: RenderOptions) -> String {
    let row = source.lines().next().unwrap_or_default();
    let shown = ranges_for_options(ranges, source, options);
    (0..row.len())
        .map(|column| {
            let covering = shown.iter().filter(|range| {
                range.source.start_row == 0
                    && range.source.start_column <= column
                    && column < range.source.end_column
            });
            // The innermost (shortest) range names the byte.
            match covering
                .min_by_key(|range| range.source.end_column - range.source.start_column)
                .map(|range| &range.operation)
            {
                Some(TextOperation::Move) => 'M',
                Some(TextOperation::Update) => 'U',
                Some(TextOperation::Insert) => 'I',
                Some(TextOperation::Delete) => 'D',
                _ => '.',
            }
        })
        .collect()
}

/// Under `Extended` a string's text between two word edits is painted moved, and a bracket so
/// painted takes its partner: `"{label}: {total} square units"` (`settings-example-rust`).
#[test]
fn extended_moves_a_string_between_two_edits_and_the_bracket_partner() {
    let source = "\"{label}: {total} square units\"\n";
    let ranges = vec![
        op_range(0, 11, TextOperation::Identical),
        op_range(11, 16, TextOperation::Update),
        op_range(16, 25, TextOperation::Identical),
        op_range(25, 30, TextOperation::Update),
        op_range(30, 31, TextOperation::Identical),
    ];
    assert_eq!(
        painted_bytes(&ranges, source, RenderOptions::EXTENDED),
        "..........MUUUUUMMMMMMMMMUUUUU."
    );
    assert_eq!(
        painted_bytes(&ranges, source, RenderOptions::MINIMAL),
        "...........UUUUU.........UUUUU."
    );
}

/// Kept code between two edits is painted moved under `Extended`, outside a string too, as the
/// settings examples paint it (`largest = std::max(largest` -> `biggest = std::max<long>(biggest`,
/// `settings-example-cpp`); its `{` takes the `}` along. `go-caddy-rename-type`'s painting leaves
/// `= &wrapperFs{key: ` between two renames alone, against them.
#[test]
fn extended_moves_kept_code_between_two_renames() {
    let source = "a = &b{key: c}\n";
    let ranges = vec![
        op_range(0, 1, TextOperation::Update),
        op_range(1, 13, TextOperation::Identical),
        op_range(13, 14, TextOperation::Update),
    ];
    assert_eq!(
        painted_bytes(&ranges, source, RenderOptions::EXTENDED),
        "UMMMMMMMMMMMMU"
    );
}

/// Inside a bracket pair swapped on its own, what is kept moves with it: `(3, 4)` -> `[3, 4]`.
#[test]
fn extended_moves_what_a_swapped_bracket_pair_holds() {
    let source = "x = [3, 4];\n";
    let ranges = vec![
        op_range(0, 4, TextOperation::Identical),
        op_range(4, 5, TextOperation::Update),
        op_range(5, 9, TextOperation::Identical),
        op_range(9, 10, TextOperation::Update),
        op_range(10, 11, TextOperation::Identical),
    ];
    assert_eq!(
        painted_bytes(&ranges, source, RenderOptions::EXTENDED),
        "....UMMMMU."
    );
}

/// A word added mid-row owns the blank before it and leaves the one after it to the update that
/// follows: `let mut biggest` (`settings-example-rust`). After a `,` the comma keeps it.
#[test]
fn an_added_word_leaves_its_trailing_blank_to_the_update_after_it() {
    let source = "let mut biggest = 1;\n";
    let ranges = vec![
        op_range(0, 3, TextOperation::Identical),
        op_range(4, 7, TextOperation::Insert),
        op_range(8, 15, TextOperation::Update),
        op_range(16, 20, TextOperation::Identical),
    ];
    assert_eq!(
        painted_bytes(&ranges, source, RenderOptions::EXTENDED),
        "...IIIIUUUUUUUU....."
    );
    let source = "f(a, biggest)\n";
    let ranges = vec![
        op_range(0, 2, TextOperation::Identical),
        op_range(2, 4, TextOperation::Insert),
        op_range(5, 12, TextOperation::Update),
        op_range(12, 13, TextOperation::Identical),
    ];
    assert_eq!(
        painted_bytes(&ranges, source, RenderOptions::EXTENDED),
        "..IIIUUUUUUU."
    );
}

/// A blank after a comma stays with the comma, and one beside an `Update` goes to the other side.
#[test]
fn the_blank_follows_a_comma_and_avoids_an_update() {
    let source = "f(a, b) c d\n";
    let range = |start, end, operation| RangeMatch {
        source: text_range_on(0, start, end),
        destination: text_range_on(0, start, end),
        operation,
    };
    let ranges = vec![
        range(2, 4, TextOperation::Move),
        range(5, 6, TextOperation::Insert),
        range(8, 9, TextOperation::Update),
        range(10, 11, TextOperation::Move),
    ];
    let filled = ranges_for_options(&ranges, source, RenderOptions::EXTENDED);
    let blank_at = |start| {
        filled
            .iter()
            .find(|range| range.source == text_range_on(0, start, start + 1))
            .map(|range| range.operation.clone())
    };
    assert_eq!(blank_at(4), Some(TextOperation::Move));
    assert_eq!(blank_at(9), Some(TextOperation::Move));
}

/// The corpus was painted narrow under both presets, so `whole_pair_updates` is off in both.
#[test]
fn neither_preset_turns_on_whole_pair_updates() {
    const { assert!(!RenderOptions::MINIMAL.whole_pair_updates) };
    const { assert!(!RenderOptions::EXTENDED.whole_pair_updates) };
}

/// `rust-next-font-imports-generator`'s `Minimal` and `Extended` paintings disagree on this.
#[test]
fn minimal_and_extended_disagree_on_paint_reindent_only_moves() {
    const { assert!(!RenderOptions::MINIMAL.paint_reindent_only_moves) };
    const { assert!(RenderOptions::EXTENDED.paint_reindent_only_moves) };
}

/// A `NestedConditionCollapse`-tagged body paints `Move` only under `paint_reindent_only_moves`.
#[test]
fn paint_reindent_only_moves_gates_only_tagged_nodes() {
    let body = "\x20               step_one();\n\
                 \x20               step_two();\n\
                 \x20               step_three();\n\
                 \x20               step_four();\n\
                 \x20               step_five();\n\
                 \x20               step_six();\n";
    let before = Code::from_string(
        &format!(
            "fn f() {{\n\
             \x20   if let A(a) = x {{\n\
             \x20       if let B(b) = y {{\n\
             {body}\
             \x20       }}\n\
             \x20   }}\n\
             }}\n"
        ),
        &crate::code::Language::Rust,
    );
    let after = Code::from_string(
        &format!(
            "fn f() {{\n\
             \x20   if let A(a) = x\n\
             \x20       && let B(b) = y\n\
             \x20   {{\n\
             {body}\
             \x20   }}\n\
             }}\n"
        ),
        &crate::code::Language::Rust,
    );
    let ast = crate::diff::diff_code(&before, &after);
    let node_cache = crate::diff::NodeCache::build(&before, &after);

    let painted = TextDiff::from_with_options(
        &before,
        &after,
        ast.ast.as_ref().unwrap(),
        &node_cache,
        RenderOptions::EXTENDED,
    );
    assert!(
        painted
            .all(0)
            .iter()
            .any(|r| r.operation == TextOperation::Move
                && r.source.start_row >= 2
                && r.source.start_row <= 8),
        "paint_reindent_only_moves: true must still paint the reindented body Move"
    );

    let unpainted = TextDiff::from_with_options(
        &before,
        &after,
        ast.ast.as_ref().unwrap(),
        &node_cache,
        RenderOptions::MINIMAL,
    );
    assert!(
        !unpainted
            .all(0)
            .iter()
            .any(|r| r.operation == TextOperation::Move
                && r.source.start_row >= 2
                && r.source.start_row <= 8),
        "paint_reindent_only_moves: false must leave the tagged reindented body unpainted"
    );
}

/// `MINIMAL` suppresses a displacement-only `Move`; `EXTENDED` keeps it.
#[test]
fn minimal_and_extended_disagree_on_paint_displaced_moves() {
    const { assert!(!RenderOptions::MINIMAL.paint_displaced_moves) };
    const { assert!(RenderOptions::EXTENDED.paint_displaced_moves) };
}

/// Whether an `Identical` range covers `before`'s row 1 at `column` under `options`: the displaced
/// node left unpainted. Asked this way because a node may be painted as part of a larger range
/// rather than form one of its own.
fn identical_on_row_one_at(
    before: &str,
    after: &str,
    column: usize,
    options: RenderOptions,
) -> bool {
    let before = Code::from_string(before, &crate::code::Language::Rust);
    let after = Code::from_string(after, &crate::code::Language::Rust);
    let ast = crate::diff::diff_code(&before, &after);
    let node_cache = crate::diff::NodeCache::build(&before, &after);
    TextDiff::from_with_options(
        &before,
        &after,
        ast.ast.as_ref().unwrap(),
        &node_cache,
        options,
    )
    .all(0)
    .iter()
    .any(|r| {
        r.operation == TextOperation::Identical
            && (r.source.start_row, r.source.start_column) <= (1, column)
            && (1, column) < (r.source.end_row, r.source.end_column)
    })
}

/// `shellscript-ansible-ansible-a-small-add`'s shape: a single-row node keeps its text and its
/// place beside the one edit on its row, and a line inserted above changes its row index. The two
/// rows open on the same statement, so they read as one row pushed down, under both presets.
#[test]
fn a_node_pushed_down_beside_an_edit_on_its_row_is_not_moved() {
    let before = "fn main() {\n    let total = compute(first, second);\n}\n";
    let after = "fn main() {\n    setup();\n    let total = compute(extra, first, second);\n}\n";
    for options in [RenderOptions::MINIMAL, RenderOptions::EXTENDED] {
        assert!(
            identical_on_row_one_at(before, after, 24, options),
            "{options:?} must leave the displaced `first` unpainted"
        );
    }
}

/// A declaration pushed down a row whose type and name were renamed (`int first = area(..)` ->
/// `long front = area(..)`, `settings-example-c`): the rows open on partners, so the untouched
/// tail stays where it was under `EXTENDED` too.
#[test]
fn a_tail_beside_a_renamed_row_head_is_not_moved() {
    let before = "fn main() {\n    foo(compute(first, second));\n}\n";
    let after = "fn main() {\n    setup();\n    bar(compute(first, second));\n}\n";
    assert!(
        identical_on_row_one_at(before, after, 16, RenderOptions::EXTENDED),
        "the tail of a row whose head was renamed must stay unpainted"
    );
}

/// The same tail pushed down into a different statement, which a new `let _ =` opens: the rows open
/// on no common construct, so `EXTENDED` reads a relocation (`java-defects4j-codec-6-base64inputstream`'s `return f(x);` ->
/// `y = f(x);`), while `MINIMAL` still leaves the untouched tail alone. That is the preset split
/// `paint_displaced_moves` makes.
#[test]
fn paint_displaced_moves_gates_a_tail_pushed_down_into_another_statement() {
    let before = "fn main() {\n    foo(compute(first, second));\n}\n";
    let after = "fn main() {\n    setup();\n    let _ = foo(compute(extra, first, second));\n}\n";
    assert!(
        !identical_on_row_one_at(before, after, 16, RenderOptions::EXTENDED),
        "paint_displaced_moves: true must paint the relocated `first` Move"
    );
    assert!(
        identical_on_row_one_at(before, after, 16, RenderOptions::MINIMAL),
        "paint_displaced_moves: false must leave the purely displaced tail unpainted"
    );
}

/// The multi-row half (`rust-adding-a-variable-and-test-with-comments`): a closure whose first row
/// carries the one edit, pushed down by a line inserted above, other rows unchanged. Its body did
/// not move, so neither preset paints it: the `Extended` painting leaves it alone too.
#[test]
fn a_multi_row_node_edited_only_on_its_first_row_is_not_a_move() {
    let before = Code::from_string(
        "fn main() {\n    let x = values.filter(row_len).map(|value| {\n        println!(\"{value}\");\n    });\n}\n",
        &crate::code::Language::Rust,
    );
    let after = Code::from_string(
        "fn main() {\n    setup();\n    let x = values.filter(paint_row_len).map(|value| {\n        println!(\"{value}\");\n    });\n}\n",
        &crate::code::Language::Rust,
    );
    let ast = crate::diff::diff_code(&before, &after);
    let node_cache = crate::diff::NodeCache::build(&before, &after);

    let multi_row_move_on_the_closure_row = |options| {
        TextDiff::from_with_options(
            &before,
            &after,
            ast.ast.as_ref().unwrap(),
            &node_cache,
            options,
        )
        .all(0)
        .iter()
        .any(|r| {
            r.operation == TextOperation::Move
                && r.source.start_row == 1
                && r.source.end_row > r.source.start_row
        })
    };

    assert!(
        !multi_row_move_on_the_closure_row(RenderOptions::EXTENDED),
        "EXTENDED must leave the displaced closure unpainted"
    );
    assert!(
        !multi_row_move_on_the_closure_row(RenderOptions::MINIMAL),
        "MINIMAL must leave the displaced closure unpainted"
    );
}

/// `rust-rustdesk-rustdesk-actual-logic-change-in-io-loop-medium-sized-file`: a three-row `if`
/// condition becomes one row, so the block's `{` joins the condition's row. The block's other rows
/// read the same, and it is still the same `if`'s block: no preset paints it moved.
#[test]
fn a_block_whose_condition_shrank_is_not_a_move() {
    let before = Code::from_string(
        "fn f() {\n    if a\n        && b\n    {\n        run();\n        stop();\n    }\n}\n",
        &crate::code::Language::Rust,
    );
    let after = Code::from_string(
        "fn f() {\n    if c {\n        run();\n        stop();\n    }\n}\n",
        &crate::code::Language::Rust,
    );
    let ast = crate::diff::diff_code(&before, &after);
    let node_cache = crate::diff::NodeCache::build(&before, &after);
    for options in [RenderOptions::EXTENDED, RenderOptions::MINIMAL] {
        let moved: Vec<_> = TextDiff::from_with_options(
            &before,
            &after,
            ast.ast.as_ref().unwrap(),
            &node_cache,
            options,
        )
        .all(0)
        .into_iter()
        .filter(|r| r.operation == TextOperation::Move)
        .collect();
        assert!(
            moved.is_empty(),
            "{options:?}: nothing moved, got {moved:?}"
        );
    }
}

/// The same geometry, but the block went into another construct: `rust-add-if`'s `if` moving
/// into a new `else`. Its parent is not its old parent's partner, so `EXTENDED` still paints it.
#[test]
fn a_node_displaced_into_another_construct_is_still_a_move() {
    let before = Code::from_string(
        "fn f() {\n    if a {\n        run();\n    }\n}\n",
        &crate::code::Language::Rust,
    );
    let after = Code::from_string(
        "fn f() {\n    if b {\n        stop();\n    } else if a {\n        run();\n    }\n}\n",
        &crate::code::Language::Rust,
    );
    let ast = crate::diff::diff_code(&before, &after);
    let node_cache = crate::diff::NodeCache::build(&before, &after);
    let moved = TextDiff::from_with_options(
        &before,
        &after,
        ast.ast.as_ref().unwrap(),
        &node_cache,
        RenderOptions::EXTENDED,
    )
    .all(0)
    .iter()
    .any(|r| r.operation == TextOperation::Move);
    assert!(moved, "the `if` relocated into the new `else`");
}

/// Two walks naming one relocation over extents a column apart agree; neither claim is withdrawn
/// under `EXTENDED`, while `MINIMAL` keeps only the more economical account.
#[test]
fn reconcile_moves_keeps_two_overlapping_accounts_of_one_relocation() {
    let range_match = |source: TextRange, destination: TextRange, operation| RangeMatch {
        source,
        destination,
        operation,
    };
    // The before walk calls rows 3..9 moved; the after walk names the same relocation from one
    // column further in, which no exact-extent lookup can match.
    let mut before = [range_match(
        TextRange::new(3, 4, 9, 0),
        TextRange::new(3, 3, 9, 0),
        TextOperation::Move,
    )];
    let mut after = [range_match(
        TextRange::new(3, 2, 9, 0),
        TextRange::new(3, 5, 9, 0),
        TextOperation::Move,
    )];

    let mut minimal = (before.clone(), after.clone());
    reconcile_moves(&mut minimal.0, &mut minimal.1, RenderOptions::MINIMAL);
    reconcile_moves(&mut before, &mut after, RenderOptions::EXTENDED);

    assert_eq!(
        (before[0].operation.clone(), after[0].operation.clone()),
        (TextOperation::Move, TextOperation::Move),
        "an overlapping account of the same relocation is agreement, not a disagreement to \
         resolve by withdrawing one side"
    );
    assert_eq!(
        (
            minimal.0[0].operation.clone(),
            minimal.1[0].operation.clone()
        ),
        (TextOperation::Move, TextOperation::Identical),
        "MINIMAL keeps the more economical single account - mirroring the relocation onto the \
         second panel doubles the bytes it paints"
    );
}

fn one_row(row: usize) -> TextRange {
    TextRange::new(row, 0, row + 1, 0)
}

fn row_pair(source_row: usize, destination_row: usize, operation: TextOperation) -> RangeMatch {
    RangeMatch {
        source: one_row(source_row),
        destination: one_row(destination_row),
        operation,
    }
}

/// One line moved below five: the before walk blames the five, the after walk the one. The
/// smaller account wins on both sides, and the winner's counterpart is promoted to `Move`.
#[test]
fn reconcile_moves_believes_the_side_that_blames_fewer_rows() {
    let mut before = vec![row_pair(0, 5, TextOperation::Identical)];
    before.extend((1..6).map(|row| row_pair(row, row - 1, TextOperation::Move)));
    let mut after = (0..5)
        .map(|row| row_pair(row, row + 1, TextOperation::Identical))
        .collect::<Vec<_>>();
    after.push(row_pair(5, 0, TextOperation::Move));

    reconcile_moves(&mut before, &mut after, RenderOptions::EXTENDED);

    let moved_rows = |ranges: &[RangeMatch]| {
        ranges
            .iter()
            .filter(|r| r.operation == TextOperation::Move)
            .map(|r| r.source.start_row)
            .collect::<Vec<_>>()
    };
    assert_eq!(moved_rows(&before), vec![0]);
    assert_eq!(moved_rows(&after), vec![5]);
}

/// Two accounts of equal size: the before side's wins, so the result is a function of the input.
#[test]
fn reconcile_moves_breaks_a_tie_in_favour_of_the_before_side() {
    let mut before = vec![
        row_pair(0, 1, TextOperation::Move),
        row_pair(1, 0, TextOperation::Identical),
    ];
    let mut after = vec![
        row_pair(0, 1, TextOperation::Move),
        row_pair(1, 0, TextOperation::Identical),
    ];

    reconcile_moves(&mut before, &mut after, RenderOptions::EXTENDED);

    let operations = |ranges: &[RangeMatch]| {
        ranges
            .iter()
            .map(|r| r.operation.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        operations(&before),
        vec![TextOperation::Move, TextOperation::Identical]
    );
    assert_eq!(
        operations(&after),
        vec![TextOperation::Identical, TextOperation::Move]
    );
}

/// `paint_resized_moves` is the third axis the two presets disagree on.
#[test]
fn minimal_and_extended_disagree_on_paint_resized_moves() {
    const { assert!(!RenderOptions::MINIMAL.paint_resized_moves) };
    const { assert!(RenderOptions::EXTENDED.paint_resized_moves) };
}

/// The first two options and `interior_whitespace` are post-filters and never need a rebuild;
/// every other one does.
#[test]
fn only_the_post_filters_skip_a_rebuild() {
    let base = RenderOptions::EXTENDED;
    for index in 0..base.options().len() {
        let mut toggled = base;
        toggled.toggle(index);
        assert_eq!(
            toggled.needs_rebuild_from(&base),
            !matches!(index, 0 | 1 | 7),
            "option {index} ({})",
            base.options()[index].0
        );
    }
    assert!(!base.needs_rebuild_from(&base));
}

/// `whole_identifier_updates` is the fourth, and ground-truth invariant 16 is why.
#[test]
fn minimal_and_extended_disagree_on_whole_identifier_updates() {
    const { assert!(!RenderOptions::MINIMAL.whole_identifier_updates) };
    const { assert!(RenderOptions::EXTENDED.whole_identifier_updates) };
}

/// `changed_trailing_whitespace` is the sixth, and ground-truth invariant 1 is why.
#[test]
fn minimal_and_extended_disagree_on_changed_trailing_whitespace() {
    const { assert!(!RenderOptions::MINIMAL.changed_trailing_whitespace) };
    const { assert!(RenderOptions::EXTENDED.changed_trailing_whitespace) };
}

/// A run of changed trailing whitespace survives the display filter under the option and only
/// there; any other range still loses its trailing whitespace.
#[test]
fn only_a_changed_trailing_run_keeps_its_trailing_whitespace() {
    let source = "foo   \nbar  \n";
    let run = RangeMatch {
        source: text_range_on(0, 3, 6),
        destination: text_range_on(0, 3, 3),
        operation: TextOperation::Delete,
    };
    let padded = RangeMatch {
        source: text_range_on(1, 0, 5),
        destination: text_range_on(1, 0, 0),
        operation: TextOperation::Delete,
    };
    let ranges = vec![run.clone(), padded];

    let extended = ranges_for_options(&ranges, source, RenderOptions::EXTENDED);
    assert_eq!(
        extended
            .iter()
            .map(|range| range.source.clone())
            .collect::<Vec<_>>(),
        vec![text_range_on(0, 3, 6), text_range_on(1, 0, 3)]
    );
    let minimal = ranges_for_options(&ranges, source, RenderOptions::MINIMAL);
    assert_eq!(
        minimal
            .iter()
            .map(|range| range.source.clone())
            .collect::<Vec<_>>(),
        vec![text_range_on(1, 0, 3)]
    );
}

/// The lone brackets and separators the painted corpus's `Minimal` drops.
#[test]
fn minimal_drops_the_punctuation_the_painted_corpus_drops() {
    for text in ["(", ")", "):", ";", "{", "}", "[]", "  ", " ,\n", "( )"] {
        assert!(
            is_structural_only(text),
            "{text:?} should be structural-only"
        );
    }
}

/// Operators look like punctuation and are the entire content of the change they appear in.
/// Dropping them would report a different diff, not a tighter one.
#[test]
fn minimal_keeps_operators_and_anything_carrying_meaning() {
    for text in ["+", "=", "<=", "&&", "=>", "foo", "1", "_", "a,", "->"] {
        assert!(!is_structural_only(text), "{text:?} should survive Minimal");
    }
}

/// A zero-width range marks where the other side gained or lost text - the only mark that side
/// has. Treating "no characters" as "only structural characters" would erase it.
#[test]
fn an_empty_range_is_not_structural() {
    assert!(!is_structural_only(""));
}

#[test]
fn extended_returns_every_range_unchanged() {
    let source = "foo(bar);\n";
    let ranges = vec![changed(0, 3, 4), changed(0, 4, 7)];

    assert_eq!(
        ranges_for_options(&ranges, source, RenderOptions::EXTENDED),
        ranges,
        "Extended is exactly TextDiff::all"
    );
}

#[test]
fn minimal_drops_a_standalone_bracket_but_keeps_its_neighbour() {
    let source = "foo(bar);\n";
    // `(` alone, shifted, then `bar`. A lone bracket `Update` is a bracket swapped, which
    // `minimal_keeps_a_swapped_bracket` covers.
    let shifted = RangeMatch {
        operation: TextOperation::Move,
        ..changed(0, 3, 4)
    };
    let ranges = vec![shifted, changed(0, 4, 7)];

    let minimal = ranges_for_options(&ranges, source, RenderOptions::MINIMAL);

    assert_eq!(minimal.len(), 1, "got {minimal:?}");
    assert_eq!(minimal[0].source, text_range_on(0, 4, 7));
}

/// `(3, 4)` -> `[3, 4]`: the bracket is the edit, so `Minimal` keeps it (`settings-example-rust`);
/// half of a doubled bracket (`]` -> `]]`) is not a swap.
#[test]
fn minimal_keeps_a_swapped_bracket() {
    let minimal = ranges_for_options(
        &[changed(0, 8, 9)],
        "let s = (3, 4);\n",
        RenderOptions::MINIMAL,
    );
    assert_eq!(minimal.len(), 1, "got {minimal:?}");
    let doubled = ranges_for_options(&[changed(0, 9, 10)], "[[ -n x ]]\n", RenderOptions::MINIMAL);
    assert!(doubled.is_empty(), "got {doubled:?}");
}

/// A bracket *inside* a larger range is not a standalone bracket - only whole ranges are
/// dropped, never parts of one, so a surviving range is byte-for-byte what `Extended` shows.
#[test]
fn minimal_keeps_a_range_that_merely_contains_punctuation() {
    let source = "foo(bar);\n";
    let ranges = vec![changed(0, 0, 9)];

    assert_eq!(
        ranges_for_options(&ranges, source, RenderOptions::MINIMAL),
        ranges
    );
}

/// `Identical` ranges are the unpainted background, so dropping them changes nothing on
/// screen - but `line_operations` reads them to colour rows, and the two modes stay
/// comparable only if their range lists differ by content ranges alone.
#[test]
fn minimal_keeps_identical_ranges_even_when_they_are_pure_punctuation() {
    let source = "foo(bar);\n";
    let identical = RangeMatch {
        source: text_range_on(0, 3, 4),
        destination: text_range_on(0, 3, 4),
        operation: TextOperation::Identical,
    };

    assert_eq!(
        ranges_for_options(
            std::slice::from_ref(&identical),
            source,
            RenderOptions::MINIMAL
        ),
        vec![identical]
    );
}

/// Painting by hand, nobody marks the indentation in front of a change or the blank running
/// off the end of the line - a highlight that includes them reads as though the blank space
/// were part of the edit.
#[test]
fn minimal_trims_leading_and_trailing_whitespace_off_a_range() {
    let source = "    foo   \n";
    let ranges = vec![changed(0, 0, 10)];

    let minimal = ranges_for_options(&ranges, source, RenderOptions::MINIMAL);

    assert_eq!(minimal.len(), 1);
    assert_eq!(
        minimal[0].source,
        text_range_on(0, 4, 7),
        "the range should cover exactly `foo`"
    );
}

/// Interior whitespace sits *between* two things the range is genuinely about; cutting there
/// would report one edit as two.
#[test]
fn minimal_keeps_whitespace_inside_a_range() {
    let source = "a   b\n";
    let ranges = vec![changed(0, 0, 5)];

    assert_eq!(
        ranges_for_options(&ranges, source, RenderOptions::MINIMAL)[0].source,
        text_range_on(0, 0, 5)
    );
}

/// Trailing whitespace is not an option: even `EXTENDED` trims it.
#[test]
fn extended_keeps_leading_but_still_trims_trailing_whitespace() {
    let source = "    foo   \n";
    let ranges = vec![changed(0, 0, 10)];

    let extended = ranges_for_options(&ranges, source, RenderOptions::EXTENDED);

    assert_eq!(extended.len(), 1);
    assert_eq!(
        extended[0].source,
        text_range_on(0, 0, 7),
        "leading spaces survive, trailing ones do not"
    );
}

/// A multi-line block inserted on its own: with `leading_whitespace` off each row is highlighted
/// without its indentation, including interior rows that `EXTENDED` keeps whole.
#[test]
fn leading_whitespace_off_splits_a_multiline_insert_per_row_trimmed() {
    let source = "    def added_function():\n        print(\"added\")\n";
    let range = RangeMatch {
        source: TextRange::new(0, 4, 1, 22),
        destination: TextRange::zero(),
        operation: TextOperation::Insert,
    };
    let options = RenderOptions {
        paint_reindent_only_moves: true,
        ..RenderOptions::MINIMAL
    };

    let result = ranges_for_options(std::slice::from_ref(&range), source, options);

    assert_eq!(
        result,
        vec![
            RangeMatch {
                source: TextRange::new(0, 4, 0, 25),
                destination: TextRange::zero(),
                operation: TextOperation::Insert,
            },
            RangeMatch {
                source: TextRange::new(1, 8, 1, 22),
                destination: TextRange::zero(),
                operation: TextOperation::Insert,
            },
        ],
        "row 0 keeps its own real content ('def added_function():'), row 1's own indentation \
         is trimmed independently rather than kept whole"
    );
}

/// A blank row in the middle of a multi-line insert has no real content of its own to select,
/// so it contributes no piece at all - not an empty one.
#[test]
fn leading_whitespace_off_drops_a_blank_interior_row() {
    let source = "line one\n\nline three\n";
    let range = RangeMatch {
        source: TextRange::new(0, 0, 2, 10),
        destination: TextRange::zero(),
        operation: TextOperation::Insert,
    };
    let options = RenderOptions {
        paint_reindent_only_moves: true,
        ..RenderOptions::MINIMAL
    };

    let result = ranges_for_options(std::slice::from_ref(&range), source, options);

    assert_eq!(
        result
            .iter()
            .map(|r| r.source.start_row)
            .collect::<Vec<_>>(),
        vec![0, 2],
        "the blank row 1 must contribute nothing: {result:?}"
    );
}

/// The per-row split applies only to `Insert`/`Delete`: a multi-row `Update` stays one range.
#[test]
fn leading_whitespace_off_does_not_split_a_multiline_update() {
    let source = "one\ntwo\nthree\n";
    let range = RangeMatch {
        source: TextRange::new(0, 0, 2, 5),
        destination: TextRange::new(0, 0, 2, 5),
        operation: TextOperation::Update,
    };
    let options = RenderOptions {
        paint_reindent_only_moves: true,
        ..RenderOptions::MINIMAL
    };

    let result = ranges_for_options(std::slice::from_ref(&range), source, options);

    assert_eq!(
        result.len(),
        1,
        "an Update range must not be split: {result:?}"
    );
}

/// An inserted block keeps its brace rows after the per-row split: inserted punctuation is the
/// edit, so `structural_punctuation: false` does not drop it.
#[test]
fn leading_whitespace_off_keeps_the_brace_rows_of_an_inserted_block() {
    let source = "{\n    body();\n}\n";
    let range = RangeMatch {
        source: TextRange::new(0, 0, 2, 1),
        destination: TextRange::zero(),
        operation: TextOperation::Insert,
    };
    let options = RenderOptions {
        paint_reindent_only_moves: true,
        ..RenderOptions::MINIMAL
    };

    let result = ranges_for_options(std::slice::from_ref(&range), source, options);

    assert_eq!(
        result
            .iter()
            .map(|r| r.source.start_row)
            .collect::<Vec<_>>(),
        vec![0, 1, 2],
        "rows 0 ('{{') and 2 ('}}') are inserted with the body: {result:?}"
    );
}

/// `MINIMAL`'s standalone-punctuation behavior is independent of leading-whitespace: a range
/// that survives (real content, not pure punctuation) still gets its leading whitespace kept
/// when only `structural_punctuation` is off.
#[test]
fn structural_punctuation_off_alone_still_keeps_leading_whitespace() {
    let source = "    foo   \n";
    let ranges = vec![changed(0, 0, 10)];

    let options = RenderOptions {
        leading_whitespace: true,
        structural_punctuation: false,
        whole_pair_updates: false,
        paint_reindent_only_moves: true,
        paint_displaced_moves: true,
        paint_resized_moves: true,
        whole_identifier_updates: true,
        interior_whitespace: true,
        changed_trailing_whitespace: true,
        whole_word_updates: true,
    };
    let result = ranges_for_options(&ranges, source, options);

    assert_eq!(result.len(), 1);
    assert_eq!(result[0].source, text_range_on(0, 0, 7));
}

/// Symmetric case: `leading_whitespace` off with `structural_punctuation` on trims leading
/// whitespace but does not drop a range merely because part of it is punctuation - only a
/// range that is *nothing but* punctuation is ever dropped, and that's gated by the other
/// option entirely.
#[test]
fn leading_whitespace_off_alone_still_keeps_a_range_containing_punctuation() {
    let source = "    foo();   \n";
    let ranges = vec![changed(0, 0, 10)]; // "    foo();" - leading spaces, then `foo();`

    let options = RenderOptions {
        leading_whitespace: false,
        structural_punctuation: true,
        whole_pair_updates: false,
        paint_reindent_only_moves: true,
        paint_displaced_moves: true,
        paint_resized_moves: true,
        whole_identifier_updates: true,
        interior_whitespace: true,
        changed_trailing_whitespace: true,
        whole_word_updates: true,
    };
    let result = ranges_for_options(&ranges, source, options);

    assert_eq!(result.len(), 1);
    assert_eq!(
        result[0].source,
        text_range_on(0, 4, 10),
        "trims the leading spaces, keeps `foo();` whole - it isn't pure punctuation"
    );
}

/// `python-refactoring`, minimized: merging bundles `max_val = max(` into one `Insert` and leaves
/// `)` alone. The lone inserted `)` is kept, so a reader never sees `(` without it.
#[test]
fn minimal_keeps_a_lone_inserted_closing_paren() {
    let source = "max_val = max(numbers)";
    let ranges = vec![
        RangeMatch {
            source: text_range_on(0, 0, 14), // "max_val = max("
            destination: TextRange::zero(),
            operation: TextOperation::Insert,
        },
        RangeMatch {
            source: text_range_on(0, 14, 21), // "numbers" - matched elsewhere, Identical
            destination: text_range_on(0, 14, 21),
            operation: TextOperation::Identical,
        },
        RangeMatch {
            source: text_range_on(0, 21, 22), // ")" - alone, purely structural
            destination: TextRange::zero(),
            operation: TextOperation::Insert,
        },
    ];

    let result = ranges_for_options(&ranges, source, RenderOptions::MINIMAL);

    assert!(
        result.iter().any(|r| r.source == text_range_on(0, 21, 22)),
        "the lone ')' must be kept: {result:?}"
    );
}

/// Inserted punctuation is the edit: both halves of an inserted pair around a surviving `x` are
/// kept under `MINIMAL`.
#[test]
fn minimal_keeps_an_inserted_pair_of_brackets() {
    let source = "(x)";
    let ranges = vec![
        RangeMatch {
            source: text_range_on(0, 0, 1), // "(" alone
            destination: TextRange::zero(),
            operation: TextOperation::Insert,
        },
        RangeMatch {
            source: text_range_on(0, 1, 2), // "x" - matched elsewhere
            destination: text_range_on(0, 1, 2),
            operation: TextOperation::Identical,
        },
        RangeMatch {
            source: text_range_on(0, 2, 3), // ")" alone
            destination: TextRange::zero(),
            operation: TextOperation::Insert,
        },
    ];

    let result = ranges_for_options(&ranges, source, RenderOptions::MINIMAL);

    assert!(
        result.iter().any(|r| r.source == text_range_on(0, 0, 1)),
        "the inserted '(' must be kept: {result:?}"
    );
    assert!(result.iter().any(|r| r.source == text_range_on(0, 2, 3)));
}

/// Only inserted and deleted punctuation is kept: `javascript-refactor-arrow-func` paints a lone
/// `");"` `Move` that its ground truth never shows.
#[test]
fn minimal_drops_a_lone_move_bracket() {
    let source = "max_val = max(numbers)";
    let ranges = vec![
        RangeMatch {
            source: text_range_on(0, 0, 14),
            destination: TextRange::zero(),
            operation: TextOperation::Insert,
        },
        RangeMatch {
            source: text_range_on(0, 14, 21),
            destination: text_range_on(0, 14, 21),
            operation: TextOperation::Identical,
        },
        RangeMatch {
            source: text_range_on(0, 21, 22), // ")" alone, but Move this time
            destination: text_range_on(0, 21, 22),
            operation: TextOperation::Move,
        },
    ];

    let result = ranges_for_options(&ranges, source, RenderOptions::MINIMAL);

    assert!(
        !result.iter().any(|r| r.source == text_range_on(0, 21, 22)),
        "a lone Move bracket must be dropped: {result:?}"
    );
}

/// Trimming narrows the source only. The destination is a position in the *other* file, whose
/// text this side cannot see, and cross-panel navigation jumps to it.
#[test]
fn trimming_leaves_the_destination_alone() {
    let source = "  foo  \n";
    let ranges = vec![RangeMatch {
        source: text_range_on(0, 0, 7),
        destination: text_range_on(3, 0, 7),
        operation: TextOperation::Update,
    }];

    let minimal = ranges_for_options(&ranges, source, RenderOptions::MINIMAL);

    assert_eq!(minimal[0].source, text_range_on(0, 2, 5));
    assert_eq!(minimal[0].destination, text_range_on(3, 0, 7));
}

/// A multi-row range must not be judged by its first row alone: whitespace there says nothing
/// about the rows below it.
#[test]
fn a_multi_row_range_with_content_below_a_blank_first_row_survives() {
    let source = "   \n  keep\n";
    let ranges = vec![RangeMatch {
        source: TextRange::new(0, 0, 1, 6),
        destination: TextRange::new(0, 0, 1, 6),
        operation: TextOperation::Update,
    }];

    let minimal = ranges_for_options(&ranges, source, RenderOptions::MINIMAL);

    assert_eq!(minimal.len(), 1, "got {minimal:?}");
    assert_eq!(
        minimal[0].source,
        TextRange::new(1, 2, 1, 6),
        "and it should trim down to `keep`"
    );
}

/// A range that is nothing but blank rows is still dropped.
#[test]
fn a_multi_row_range_of_only_whitespace_is_dropped() {
    let source = "   \n   \n";
    let ranges = vec![RangeMatch {
        source: TextRange::new(0, 0, 1, 3),
        destination: TextRange::new(0, 0, 1, 3),
        operation: TextOperation::Update,
    }];

    assert!(ranges_for_options(&ranges, source, RenderOptions::MINIMAL).is_empty());
}

/// A range that doesn't read back is left alone. This is a display filter; deciding that
/// something it could not interpret is uninteresting is not its call to make.
#[test]
fn minimal_keeps_a_range_it_cannot_read() {
    let source = "short\n";
    let ranges = vec![changed(99, 0, 4)];

    assert_eq!(
        ranges_for_options(&ranges, source, RenderOptions::MINIMAL),
        ranges
    );
}

/// Every non-Identical range's source row span, in order - the shape of assertion these tests
/// care about (what changed, and in what order), without pinning down destination anchors
/// line by line.
fn changed_row_spans(ranges: &[RangeMatch]) -> Vec<(TextOperation, usize, usize)> {
    ranges
        .iter()
        .filter(|r| r.operation != TextOperation::Identical)
        .map(|r| (r.operation.clone(), r.source.start_row, r.source.end_row))
        .collect()
}

#[test]
fn plain_text_line_diff_matches_identical_lines() {
    let (before, after) = plain_text_line_diff("a\nb\nc\n", "a\nb\nc\n");
    assert!(changed_row_spans(&before).is_empty());
    assert!(changed_row_spans(&after).is_empty());
    assert_eq!(before.len(), 3, "every line should get an Identical range");
    assert!(
        before
            .iter()
            .all(|r| r.operation == TextOperation::Identical)
    );
}

#[test]
fn plain_text_line_diff_finds_a_pure_insertion() {
    let (before, after) = plain_text_line_diff("a\nc\n", "a\nb\nc\n");
    assert_eq!(changed_row_spans(&before), vec![]);
    assert_eq!(
        changed_row_spans(&after),
        vec![(TextOperation::Insert, 1, 2)]
    );
}

#[test]
fn plain_text_line_diff_finds_a_pure_deletion() {
    let (before, after) = plain_text_line_diff("a\nb\nc\n", "a\nc\n");
    assert_eq!(
        changed_row_spans(&before),
        vec![(TextOperation::Delete, 1, 2)]
    );
    assert_eq!(changed_row_spans(&after), vec![]);
}

/// Two lines sharing no affix are not a rewrite of each other: delete plus insert, as `diff -u`.
#[test]
fn plain_text_line_diff_treats_a_dissimilar_changed_line_as_delete_plus_insert() {
    let (before, after) = plain_text_line_diff("a\nOLD\nc\n", "a\nNEW\nc\n");
    assert_eq!(
        changed_row_spans(&before),
        vec![(TextOperation::Delete, 1, 2)]
    );
    assert_eq!(
        changed_row_spans(&after),
        vec![(TextOperation::Insert, 1, 2)]
    );
}

/// Every range on one row, as `(operation, start_column, end_column)` in byte columns.
fn row_column_spans(ranges: &[RangeMatch], row: usize) -> Vec<(TextOperation, usize, usize)> {
    ranges
        .iter()
        .filter(|r| r.source.start_row == row && r.source.end_row == row)
        .map(|r| {
            (
                r.operation.clone(),
                r.source.start_column,
                r.source.end_column,
            )
        })
        .collect()
}

/// A wide line whose one field changed highlights that field, not the row (a regenerated CSV row).
#[test]
fn plain_text_line_diff_narrows_a_changed_line_to_the_changed_part() {
    let before = "h\nname,alpha,beta,gamma,delta,37.282,epsilon,zeta\n";
    let after = "h\nname,alpha,beta,gamma,delta,37.860,epsilon,zeta\n";
    let (before_ranges, after_ranges) = plain_text_line_diff(before, after);

    // "37." is common prefix, "epsilon,zeta" common suffix; only "282"/"860" differ.
    let prefix_end = "name,alpha,beta,gamma,delta,37.".len();
    let middle_end = prefix_end + "282".len();
    assert_eq!(
        row_column_spans(&before_ranges, 1),
        vec![
            (TextOperation::Identical, 0, prefix_end),
            (TextOperation::Update, prefix_end, middle_end),
            (
                TextOperation::Identical,
                middle_end,
                "name,alpha,beta,gamma,delta,37.282,epsilon,zeta".len()
            ),
        ]
    );
    assert_eq!(
        row_column_spans(&after_ranges, 1).len(),
        3,
        "both sides must produce the same number of sub-ranges - see row_ranges"
    );
}

/// A word added inside a row is an `Insert` that takes the blank in front of it, not an `Update`
/// with nothing on the before side.
#[test]
fn plain_text_line_diff_paints_a_word_added_inside_a_row_as_an_insert() {
    let (before_ranges, after_ranges) = plain_text_line_diff(
        "Shopping for the weekend\n",
        "Shopping for the long weekend\n",
    );
    let changed = |ranges: &[RangeMatch]| -> Vec<_> {
        row_column_spans(ranges, 0)
            .into_iter()
            .filter(|(operation, _, _)| *operation != TextOperation::Identical)
            .collect()
    };
    assert_eq!(changed(&before_ranges), vec![]);
    let at = "Shopping for the".len();
    assert_eq!(
        changed(&after_ranges),
        vec![(TextOperation::Insert, at, at + " long".len())]
    );
}

/// A row edited in several places shares little at its ends but most of its words, and is diffed
/// word by word rather than deleted and inserted whole: under `MINIMAL` narrowed, under `EXTENDED`
/// whole words, with the kept pieces after the first edit displaced (`settings-example-text`).
#[test]
fn plain_text_line_diff_pairs_a_row_edited_in_several_places() {
    let before = "    - milk (two litres)\n";
    let after = "    - oat milk (one litre)\n";
    let changed = |ranges: &[RangeMatch], text: &str| -> Vec<(TextOperation, String)> {
        let mut spans = row_column_spans(ranges, 0);
        spans.sort_by_key(|&(_, start, _)| start);
        spans
            .into_iter()
            .filter(|(operation, _, _)| *operation != TextOperation::Identical)
            .map(|(operation, start, end)| (operation, text[start..end].to_string()))
            .collect()
    };
    let (b, a) = plain_text_line_diff_with_options(before, after, RenderOptions::MINIMAL);
    assert_eq!(
        changed(&b, before),
        vec![
            (TextOperation::Update, "two".into()),
            (TextOperation::Delete, "s".into())
        ]
    );
    assert_eq!(
        changed(&a, after),
        vec![
            (TextOperation::Insert, " oat".into()),
            (TextOperation::Update, "one".into())
        ]
    );
    let (b, a) = plain_text_line_diff_with_options(before, after, RenderOptions::EXTENDED);
    assert_eq!(
        changed(&b, before),
        vec![
            (TextOperation::Move, " milk (".into()),
            (TextOperation::Update, "two".into()),
            (TextOperation::Update, "litres".into()),
            (TextOperation::Move, ")".into()),
        ]
    );
    assert_eq!(
        changed(&a, after),
        vec![
            (TextOperation::Insert, " oat".into()),
            (TextOperation::Move, " milk (".into()),
            (TextOperation::Update, "one".into()),
            (TextOperation::Update, "litre".into()),
            (TextOperation::Move, ")".into()),
        ]
    );
}

/// A pure block insert stays one range, not one per line, so `n`/`p` navigation steps over it once.
#[test]
fn plain_text_line_diff_keeps_a_block_insert_merged() {
    let before = "same\n";
    let after = "same\nwholly different one\nwholly different two\nwholly different three\n";
    let (_, after_ranges) = plain_text_line_diff(before, after);
    assert_eq!(
        changed_row_spans(&after_ranges),
        vec![(TextOperation::Insert, 1, 4)],
        "three unrelated inserted lines must stay one merged range"
    );
}

/// Rows inserted among changed rows knock the sides out of step; `plan_gap` resynchronises
/// instead of ending refinement for the rest of the run.
#[test]
fn plain_text_line_diff_resynchronises_after_an_inserted_line() {
    let before = "row-a,1\nrow-b,1\nrow-c,1\n";
    let after = "row-a,2\nBRAND NEW UNRELATED LINE\nrow-b,2\nrow-c,2\n";
    let (before_ranges, after_ranges) = plain_text_line_diff(before, after);

    for (before_row, after_row) in [(0usize, 0usize), (1, 2), (2, 3)] {
        assert_eq!(
            row_column_spans(&before_ranges, before_row),
            vec![
                (TextOperation::Identical, 0, "row-a,".len()),
                (TextOperation::Update, "row-a,".len(), "row-a,1".len()),
            ],
            "before row {before_row} should narrow to its trailing digit"
        );
        assert_eq!(
            row_column_spans(&after_ranges, after_row).len(),
            2,
            "after row {after_row} must stay symmetric with its partner"
        );
    }
    assert!(
        changed_row_spans(&after_ranges).contains(&(TextOperation::Insert, 1, 2)),
        "the genuinely new line must still read as an insert: {:?}",
        changed_row_spans(&after_ranges)
    );
}

/// Byte columns, not characters: a multi-byte character before the change shifts every later
/// offset, and getting it wrong slices mid-character downstream.
#[test]
fn plain_text_line_diff_intra_line_columns_are_byte_offsets() {
    let before = "x\nprefix — value 1 suffix\n";
    let after = "x\nprefix — value 2 suffix\n";
    let (before_ranges, _) = plain_text_line_diff(before, after);

    let prefix_end = "prefix — value ".len(); // 17 bytes, 15 chars - the em dash is 3 bytes
    assert_eq!(
        row_column_spans(&before_ranges, 1),
        vec![
            (TextOperation::Identical, 0, prefix_end),
            (TextOperation::Update, prefix_end, prefix_end + 1),
            (
                TextOperation::Identical,
                prefix_end + 1,
                "prefix — value 1 suffix".len()
            ),
        ]
    );
    assert_eq!(
        prefix_end, 17,
        "sanity: the em dash must count as 3 bytes, not 1 char"
    );
}

/// Matches separated by gaps on both sides: each side's gaps are walked in its own row space, not
/// zipped together.
#[test]
fn plain_text_line_diff_handles_non_contiguous_matches() {
    let before = "same0\nDEL_A\nsame1\nDEL_B\nDEL_C\nsame2\n";
    let after = "same0\nINS_A\nINS_B\nsame1\nsame2\n";
    let (before_ranges, after_ranges) = plain_text_line_diff(before, after);

    assert_eq!(
        changed_row_spans(&before_ranges),
        vec![(TextOperation::Delete, 1, 2), (TextOperation::Delete, 3, 5)],
        "before's two unmatched runs (rows 1 and 3-4) must stay separate, not merge across \
         the row-2 match"
    );
    assert_eq!(
        changed_row_spans(&after_ranges),
        vec![(TextOperation::Insert, 1, 3)],
        "after's contiguous unmatched run (rows 1-2) must merge into one range"
    );

    // same0 (before row 0) matches after row 0; same1 (before row 2) matches after row 3;
    // same2 (before row 5) matches after row 4.
    let matches: Vec<_> = before_ranges
        .iter()
        .filter(|r| r.operation == TextOperation::Identical)
        .map(|r| (r.source.start_row, r.destination.start_row))
        .collect();
    assert_eq!(matches, vec![(0, 0), (2, 3), (5, 4)]);
}

/// An unmatched run's anchor is just past the preceding match's destination, not its own row
/// number, which is in the other side's coordinate space.
#[test]
fn plain_text_line_diff_anchors_unmatched_runs_at_the_preceding_match_destination() {
    // before: same0, DEL, same1        (3 lines)
    // after:  same0, INS_A, INS_B, same1  (4 lines) - "same1" sits at a different row on
    // each side (before row 2, after row 3), so a correct anchor must use the *destination*
    // coordinate space, not reuse the source row number.
    let before = "same0\nDEL\nsame1\n";
    let after = "same0\nINS_A\nINS_B\nsame1\n";
    let (before_ranges, after_ranges) = plain_text_line_diff(before, after);

    let delete = before_ranges
        .iter()
        .find(|r| r.operation == TextOperation::Delete)
        .expect("before should have one Delete range");
    assert_eq!(
        delete.destination.start_row, 1,
        "the deleted before-row-1 line has no real counterpart, so its cross-highlight \
         anchor should sit right after same0's match (after row 0), i.e. after row 1"
    );

    let insert = after_ranges
        .iter()
        .find(|r| r.operation == TextOperation::Insert)
        .expect("after should have one Insert range");
    assert_eq!(
        insert.destination.start_row, 1,
        "the inserted after-rows have no real counterpart, so its cross-highlight anchor \
         should sit right after same0's match (before row 0), i.e. before row 1"
    );
}

#[test]
fn plain_text_line_diff_handles_empty_before_as_a_pure_insertion() {
    let (before, after) = plain_text_line_diff("", "a\nb\n");
    assert!(before.is_empty());
    assert_eq!(
        changed_row_spans(&after),
        vec![(TextOperation::Insert, 0, 2)]
    );
}

#[test]
fn plain_text_line_diff_handles_empty_after_as_a_pure_deletion() {
    let (before, after) = plain_text_line_diff("a\nb\n", "");
    assert_eq!(
        changed_row_spans(&before),
        vec![(TextOperation::Delete, 0, 2)]
    );
    assert!(after.is_empty());
}

#[test]
fn plain_text_line_diff_treats_two_empty_files_as_no_changes() {
    let (before, after) = plain_text_line_diff("", "");
    assert!(before.is_empty());
    assert!(after.is_empty());
}

/// `line_match_count` is `line_diff_core`'s pair count, `None` alike past the cap.
#[test]
fn line_match_count_is_the_line_diff_core_pair_count() {
    let texts = [
        "",
        "a\n",
        "a\nb\nc\n",
        "a\nx\nc\nb\n",
        "b\nb\nb\n",
        "c\nb\na\nb\n",
        "x\ny\nz\nw\nv\n",
    ];
    for before in texts {
        for after in texts {
            for max_edit in [0, 2, 100] {
                assert_eq!(
                    line_match_count(before, after, max_edit),
                    line_diff_core(before, after, max_edit).map(|core| core.pairs.len()),
                    "{before:?} {after:?} {max_edit}"
                );
            }
        }
    }
}

/// Past the edit-distance cap, the whole file is one `Delete` and one `Insert`. Uses a small cap:
/// reaching the real `PLAIN_TEXT_MAX_EDIT` costs quadratic memory.
#[test]
fn plain_text_line_diff_replaces_the_whole_file_past_the_edit_cap() {
    const SMALL_CAP: usize = 20;
    let before: String = (0..SMALL_CAP + 10)
        .map(|i| format!("before-unique-line-{i}\n"))
        .collect();
    let after: String = (0..SMALL_CAP + 10)
        .map(|i| format!("after-unique-line-{i}\n"))
        .collect();
    let (before_ranges, after_ranges) =
        plain_text_line_diff_with_max_edit(&before, &after, SMALL_CAP, RenderOptions::MINIMAL);

    assert_eq!(before_ranges.len(), 1);
    assert_eq!(before_ranges[0].operation, TextOperation::Delete);
    assert_eq!(
        before_ranges[0].source.end_row,
        SMALL_CAP + 10,
        "the single Delete range should cover every line, not just part of the file"
    );

    assert_eq!(after_ranges.len(), 1);
    assert_eq!(after_ranges[0].operation, TextOperation::Insert);
    assert_eq!(after_ranges[0].source.end_row, SMALL_CAP + 10);
}

/// The real `PLAIN_TEXT_MAX_EDIT` covers a scattered edit to a 10,000-line file. Cheap: Myers
/// stops at the actual edit distance, not the cap.
#[test]
fn plain_text_line_diff_handles_a_ten_thousand_line_file_with_scattered_changes() {
    let before: String = (0..10_000).map(|i| format!("line-{i}\n")).collect();
    let after: String = (0..10_000)
        .map(|i| {
            if i % 137 == 0 {
                format!("changed-line-{i}\n")
            } else {
                format!("line-{i}\n")
            }
        })
        .collect();
    let (before_ranges, after_ranges) = plain_text_line_diff(&before, &after);

    assert!(
        before_ranges
            .iter()
            .any(|r| r.operation == TextOperation::Delete),
        "a real per-line diff should find the scattered deletes, not give up and replace the \
         whole file: got {} before ranges",
        before_ranges.len()
    );
    assert!(
        after_ranges
            .iter()
            .any(|r| r.operation == TextOperation::Insert),
        "a real per-line diff should find the scattered inserts, not give up and replace the \
         whole file: got {} after ranges",
        after_ranges.len()
    );
    assert!(
        before_ranges.len() > 10,
        "10,000/137 ≈ 73 scattered changes should produce many small ranges, not one giant \
         replaced-whole-file range: got {} before ranges",
        before_ranges.len()
    );
}

#[test]
fn whole_file_class_identical_when_no_lines_changed() {
    assert_eq!(
        whole_file_text_class("a\nb\nc\n", "a\nb\nc\n"),
        WholeFileClass::Identical
    );
}

#[test]
fn whole_file_class_insert_only_when_nothing_deleted() {
    assert_eq!(
        whole_file_text_class("a\nc\n", "a\nb\nc\n"),
        WholeFileClass::InsertOnly
    );
}

#[test]
fn whole_file_class_delete_only_when_nothing_inserted() {
    assert_eq!(
        whole_file_text_class("a\nb\nc\n", "a\nc\n"),
        WholeFileClass::DeleteOnly
    );
}

#[test]
fn whole_file_class_mixed_when_both_inserted_and_deleted() {
    assert_eq!(
        whole_file_text_class("a\nb\nc\n", "a\nx\nc\n"),
        WholeFileClass::Mixed,
        "a changed line is a delete+insert pair, not an Update - so it's Mixed, not licensed"
    );
}

#[test]
fn whole_file_class_mixed_when_myers_lcs_gives_up() {
    const SMALL_CAP: usize = 20;
    let before: String = (0..SMALL_CAP + 10)
        .map(|i| format!("before-unique-line-{i}\n"))
        .collect();
    let after: String = (0..SMALL_CAP + 10)
        .map(|i| format!("after-unique-line-{i}\n"))
        .collect();
    let class = line_diff_core(&before, &after, SMALL_CAP)
        .map(|core| core.whole_file_class())
        .unwrap_or(WholeFileClass::Mixed);
    assert_eq!(
        class,
        WholeFileClass::Mixed,
        "a give-up must never be reported as a licensable class - no license should be \
         granted from an edit distance too large to have actually been measured"
    );
}

/// Cross-checks `whole_file_text_class` against an independent classification (Python
/// `difflib.SequenceMatcher`, `autojunk=False`) of the corpus in
/// `src/test/data/whole_file_text_classification_census.csv`. The class licenses a delete-free or
/// insert-free resolver, so wiring bugs need an external ground truth to catch.
#[test]
#[ignore = "slow"]
fn whole_file_text_class_matches_independent_census() -> Result<()> {
    let census_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("test")
        .join("data")
        .join("whole_file_text_classification_census.csv");
    let census_csv = std::fs::read_to_string(&census_path)?;

    let pairs = test::helper::handmade_test_code_pairs()?;
    let mut mismatches = Vec::new();
    let mut checked = 0;
    for line in census_csv.lines().skip(1) {
        let (fixture, expected_str) = line
            .split_once(',')
            .expect("census CSV row must be `fixture,classification`");
        let expected = match expected_str {
            "Identical" => WholeFileClass::Identical,
            "InsertOnly" => WholeFileClass::InsertOnly,
            "DeleteOnly" => WholeFileClass::DeleteOnly,
            "Mixed" => WholeFileClass::Mixed,
            other => panic!("unknown census classification `{other}` for `{fixture}`"),
        };
        let Some((before, after)) = pairs.get(fixture) else {
            continue;
        };
        checked += 1;
        let actual = whole_file_text_class(&before.contents, &after.contents);
        if actual != expected {
            mismatches.push(format!("{fixture}: census={expected:?} rust={actual:?}"));
        }
    }

    assert!(
        checked > 300,
        "expected to check the vast majority of the 338-fixture corpus, only checked {checked}"
    );
    assert!(
        mismatches.is_empty(),
        "{} whole-file classification mismatches vs the independent census:\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
    Ok(())
}

/// A row covered by both an `Update` (a changed token) and an `Identical` range (the rest of the
/// row) is `Update`, whichever comes last.
#[test]
fn line_operations_does_not_let_a_same_row_identical_range_hide_a_real_change() {
    let ranges = vec![
        RangeMatch {
            source: TextRange::new(0, 4, 0, 12),
            destination: TextRange::new(0, 4, 0, 12),
            operation: TextOperation::Update,
        },
        // After the `Update` on purpose.
        RangeMatch {
            source: TextRange::new(0, 12, 1, 0),
            destination: TextRange::new(0, 12, 1, 0),
            operation: TextOperation::Identical,
        },
    ];
    assert_eq!(line_operations(&ranges, 1), vec![TextOperation::Update]);
}

#[test]
fn line_operations_treats_a_zero_width_range_as_a_placeholder_not_a_real_row() {
    let ranges = vec![RangeMatch {
        source: TextRange::new(1, 0, 1, 0),
        destination: TextRange::new(1, 0, 2, 0),
        operation: TextOperation::Delete,
    }];
    let ops = line_operations(&ranges, 3);
    assert_eq!(ops, vec![TextOperation::Identical; 3]);
}

/// Row 1 updated on both sides and row 3 inserted: the update counts once, not once per side.
#[test]
fn change_counts_tallies_insertions_deletions_and_updates_without_double_counting() {
    let update_range = |row: usize| RangeMatch {
        source: TextRange::new(row, 0, row, 1),
        destination: TextRange::new(row, 0, row, 1),
        operation: TextOperation::Update,
    };
    let before_ranges = vec![update_range(1)];
    let after_ranges = vec![
        update_range(1),
        RangeMatch {
            source: TextRange::new(3, 0, 3, 1),
            destination: TextRange::new(3, 0, 3, 1),
            operation: TextOperation::Insert,
        },
    ];

    let counts = change_counts("a\nb\nc", "a\nX\nc\nd", &before_ranges, &after_ranges);
    assert_eq!(
        counts,
        ChangeCounts {
            insertions: 1,
            deletions: 0,
            updates: 1,
            moves: 0,
        }
    );
}

/// A moved line exists on both sides, so `Move` counts once, from the after side.
#[test]
fn change_counts_tallies_moves_once_from_the_after_side() {
    let move_range = |row: usize, dest_row: usize| RangeMatch {
        source: TextRange::new(row, 0, row, 1),
        destination: TextRange::new(dest_row, 0, dest_row, 1),
        operation: TextOperation::Move,
    };
    let before_ranges = vec![move_range(0, 2)];
    let after_ranges = vec![move_range(2, 0)];

    let counts = change_counts("a\nb\nc", "b\nc\na", &before_ranges, &after_ranges);
    assert_eq!(
        counts,
        ChangeCounts {
            insertions: 0,
            deletions: 0,
            updates: 0,
            moves: 1,
        }
    );
}

#[test]
fn no_change_all_ranges() -> Result<()> {
    let (before, after) = &*test::helper::handmade_test_code_pair("rust-no-change")?;
    let node_cache = NodeCache::build(before, after);
    let diff = crate::diff::Diff::from_code(before, after);

    let text_diff = TextDiff::from(before, after, &diff.ast.unwrap(), &node_cache);

    let before_ranges = text_diff.all(0);
    assert_eq!(before_ranges.len(), 1, "Wrong number of before ranges");

    let after_ranges = text_diff.all(1);
    assert_eq!(after_ranges.len(), 1, "Wrong number of after ranges");

    assert_eq!(
        before_ranges[0].operation,
        TextOperation::Identical,
        "The identical part has wrong operation"
    );
    assert_eq!(
        before_ranges[0].source.start_row, 0,
        "The identical part has wrong source start row"
    );
    assert_eq!(
        before_ranges[0].source.start_column, 0,
        "The identical part has wrong source start column"
    );
    assert_eq!(
        before_ranges[0].source.end_row, 49,
        "The identical part has wrong source end row"
    );
    assert_eq!(
        before_ranges[0].source.end_column, 0,
        "The identical part has wrong source end column"
    );
    assert_eq!(
        before_ranges[0].destination.start_row, 0,
        "The identical part has wrong destination start row"
    );
    assert_eq!(
        before_ranges[0].destination.start_column, 0,
        "The identical part has wrong destination start column"
    );
    assert_eq!(
        before_ranges[0].destination.end_row, 49,
        "The identical part has wrong destination end row"
    );
    assert_eq!(
        before_ranges[0].destination.end_column, 0,
        "The identical part has wrong destination end column"
    );

    assert_eq!(
        after_ranges[0].operation,
        TextOperation::Identical,
        "When looking from after to before: The identical part has wrong operation"
    );
    assert_eq!(
        after_ranges[0].source.start_row, 0,
        "When looking from after to before: The identical part has wrong source start row"
    );
    assert_eq!(
        after_ranges[0].source.start_column, 0,
        "When looking from after to before: The identical part has wrong source start column"
    );
    assert_eq!(
        after_ranges[0].source.end_row, 49,
        "When looking from after to before: The identical part has wrong source end row"
    );
    assert_eq!(
        after_ranges[0].source.end_column, 0,
        "When looking from after to before: The identical part has wrong source end column"
    );
    assert_eq!(
        after_ranges[0].destination.start_row, 0,
        "When looking from after to before: The identical part has wrong destination start row"
    );
    assert_eq!(
        after_ranges[0].destination.start_column, 0,
        "When looking from after to before: The identical part has wrong destination start column"
    );
    assert_eq!(
        after_ranges[0].destination.end_row, 49,
        "When looking from after to before: The identical part has wrong destination end row"
    );
    assert_eq!(
        after_ranges[0].destination.end_column, 0,
        "When looking from after to before: The identical part has wrong destination end column"
    );

    Ok(())
}

#[test]
fn hello_world_added_message_all_ranges() -> Result<()> {
    let (before, after) =
        &*test::helper::handmade_test_code_pair("rust-hello-world-added-message")?;
    let node_cache = NodeCache::build(before, after);
    let diff = crate::diff::Diff::from_code(before, after);

    let text_diff = TextDiff::from(before, after, &diff.ast.unwrap(), &node_cache);

    let before_ranges = text_diff.all(0);
    assert_eq!(before_ranges.len(), 3, "Wrong number of before ranges");

    assert_eq!(
        before_ranges[0].operation,
        TextOperation::Identical,
        "The initial identical part has wrong operation"
    );
    assert_eq!(
        before_ranges[0].source.start_row, 0,
        "The initial identical part has wrong source start row"
    );
    assert_eq!(
        before_ranges[0].source.start_column, 0,
        "The initial identical part has wrong source start column"
    );
    assert_eq!(
        before_ranges[0].source.end_row, 2,
        "The initial identical part has wrong source end row"
    );
    assert_eq!(
        before_ranges[0].source.end_column, 0,
        "The initial identical part has wrong source end column"
    );
    assert_eq!(
        before_ranges[0].destination.start_row, 0,
        "The initial identical part has wrong destination start row"
    );
    assert_eq!(
        before_ranges[0].destination.start_column, 0,
        "The initial identical part has wrong destination start column"
    );
    assert_eq!(
        before_ranges[0].destination.end_row, 2,
        "The initial identical part has wrong destination end row"
    );
    assert_eq!(
        before_ranges[0].destination.end_column, 0,
        "The initial identical part has wrong destination end column"
    );

    assert_eq!(
        before_ranges[1].operation,
        TextOperation::Delete,
        "The virtual delete, that marks the 'insert' on the after side, has wrong operation"
    );
    assert_eq!(
        before_ranges[1].source.start_row, 2,
        "The virtual delete, that marks the 'insert' on the after side, has wrong source start row"
    );
    assert_eq!(
        before_ranges[1].source.start_column, 0,
        "The virtual delete, that marks the 'insert' on the after side, has wrong source start column"
    );
    assert_eq!(
        before_ranges[1].source.end_row, 2,
        "The virtual delete, that marks the 'insert' on the after side, has wrong source end row"
    );
    assert_eq!(
        before_ranges[1].source.end_column, 0,
        "The virtual delete, that marks the 'insert' on the after side, has wrong source end column"
    );
    // Note that because we ignore whitespace, the [(2, 0), (2, 2)> range is simply missing from
    // the result.
    assert_eq!(
        before_ranges[1].destination.start_row, 2,
        "The virtual delete, that marks the 'insert' on the after side, has wrong destination start row"
    );
    assert_eq!(
        before_ranges[1].destination.start_column, 2,
        "The virtual delete, that marks the 'insert' on the after side, has wrong destination start column"
    );
    assert_eq!(
        before_ranges[1].destination.end_row, 3,
        "The virtual delete, that marks the 'insert' on the after side, has wrong destination end row"
    );
    assert_eq!(
        before_ranges[1].destination.end_column, 0,
        "The virtual delete, that marks the 'insert' on the after side, has wrong destination end column"
    );

    assert_eq!(
        before_ranges[2].operation,
        TextOperation::Identical,
        "The final identical part has wrong operation"
    );
    assert_eq!(
        before_ranges[2].source.start_row, 2,
        "The final identical part has wrong source start row"
    );
    assert_eq!(
        before_ranges[2].source.start_column, 0,
        "The final identical part has wrong source start column"
    );
    assert_eq!(
        before_ranges[2].source.end_row, 3,
        "The final identical part has wrong source end row"
    );
    assert_eq!(
        before_ranges[2].source.end_column, 0,
        "The final identical part has wrong source end column"
    );
    assert_eq!(
        before_ranges[2].destination.start_row, 3,
        "The final identical part has wrong destination start row"
    );
    assert_eq!(
        before_ranges[2].destination.start_column, 0,
        "The final identical part has wrong destination start column"
    );
    assert_eq!(
        before_ranges[2].destination.end_row, 4,
        "The final identical part has wrong destination end row"
    );
    assert_eq!(
        before_ranges[2].destination.end_column, 0,
        "The final identical part has wrong destination end column"
    );

    let after_ranges = text_diff.all(1);
    assert_eq!(
        after_ranges.len(),
        3,
        "When looking from after to before: Wrong number of after ranges"
    );

    assert_eq!(
        after_ranges[0].operation,
        TextOperation::Identical,
        "When looking from after to before: The initial identical part has wrong operation"
    );
    assert_eq!(
        after_ranges[0].source.start_row, 0,
        "When looking from after to before: The initial identical part has wrong source start row"
    );
    assert_eq!(
        after_ranges[0].source.start_column, 0,
        "When looking from after to before: The initial identical part has wrong source start column"
    );
    assert_eq!(
        after_ranges[0].source.end_row, 2,
        "When looking from after to before: The initial identical part has wrong source end row"
    );
    assert_eq!(
        after_ranges[0].source.end_column, 0,
        "When looking from after to before: The initial identical part has wrong source end column"
    );
    assert_eq!(
        after_ranges[0].destination.start_row, 0,
        "When looking from after to before: The initial identical part has wrong destination start row"
    );
    assert_eq!(
        after_ranges[0].destination.start_column, 0,
        "When looking from after to before: The initial identical part has wrong destination start column"
    );
    assert_eq!(
        after_ranges[0].destination.end_row, 2,
        "When looking from after to before: The initial identical part has wrong destination end row"
    );
    assert_eq!(
        after_ranges[0].destination.end_column, 0,
        "When looking from after to before: The initial identical part has wrong destination end column"
    );

    assert_eq!(
        after_ranges[1].operation,
        TextOperation::Insert,
        "When looking from after to before: The insert has the wrong operation"
    );
    assert_eq!(
        after_ranges[1].source.start_row, 2,
        "When looking from after to before: The insert has wrong source start row"
    );
    assert_eq!(
        after_ranges[1].source.start_column, 2,
        "When looking from after to before: The insert has wrong source start column"
    );
    assert_eq!(
        after_ranges[1].source.end_row, 3,
        "When looking from after to before: The insert has wrong source end row"
    );
    assert_eq!(
        after_ranges[1].source.end_column, 0,
        "When looking from after to before: The insert has wrong source end column"
    );
    assert_eq!(
        after_ranges[1].destination.start_row, 2,
        "When looking from after to before: The insert has wrong destination start row"
    );
    assert_eq!(
        after_ranges[1].destination.start_column, 0,
        "When looking from after to before: The insert has wrong destination start column"
    );
    assert_eq!(
        after_ranges[1].destination.end_row, 2,
        "When looking from after to before: The insert has wrong destination end row"
    );
    assert_eq!(
        after_ranges[1].destination.end_column, 0,
        "When looking from after to before: The insert has wrong destination end column"
    );

    assert_eq!(
        after_ranges[2].operation,
        TextOperation::Identical,
        "When looking from after to before: The final identical part has wrong operation"
    );
    assert_eq!(
        after_ranges[2].source.start_row, 3,
        "When looking from after to before: The final identical part has wrong source start row"
    );
    assert_eq!(
        after_ranges[2].source.start_column, 0,
        "When looking from after to before: The final identical part has wrong source start column"
    );
    assert_eq!(
        after_ranges[2].source.end_row, 4,
        "When looking from after to before: The final identical part has wrong source end row"
    );
    assert_eq!(
        after_ranges[2].source.end_column, 0,
        "When looking from after to before: The final identical part has wrong source end column"
    );
    assert_eq!(
        after_ranges[2].destination.start_row, 2,
        "When looking from after to before: The final identical part has wrong destination start row"
    );
    assert_eq!(
        after_ranges[2].destination.start_column, 0,
        "When looking from after to before: The final identical part has wrong destination start column"
    );
    assert_eq!(
        after_ranges[2].destination.end_row, 3,
        "When looking from after to before: The final identical part has wrong destination end row"
    );
    assert_eq!(
        after_ranges[2].destination.end_column, 0,
        "When looking from after to before: The final identical part has wrong destination end column"
    );

    Ok(())
}

#[test]
fn python_leetcode_1_added_if_block_all_ranges() -> Result<()> {
    let (before, after) = &*test::helper::handmade_test_code_pair("python-added-if-block")?;
    let node_cache = NodeCache::build(before, after);
    let diff = crate::diff::Diff::from_code(before, after);

    let text_diff = TextDiff::from(before, after, &diff.ast.unwrap(), &node_cache);

    let before_ranges = text_diff.all(0);
    assert_eq!(before_ranges.len(), 3);

    assert_eq!(before_ranges[0].operation, TextOperation::Identical);
    assert_eq!(before_ranges[0].source.start_row, 0);
    assert_eq!(before_ranges[0].source.start_column, 0);
    assert_eq!(before_ranges[0].source.end_row, 20);
    assert_eq!(before_ranges[0].source.end_column, 0);
    assert_eq!(before_ranges[0].destination.start_row, 0);
    assert_eq!(before_ranges[0].destination.start_column, 0);
    assert_eq!(before_ranges[0].destination.end_row, 20);
    assert_eq!(before_ranges[0].destination.end_column, 0);

    // This is a "empty range" that indicates something exists here in the other side.
    // Note that because we ignore whitespace, the leading 4-space indentation of the new
    // "if" line is simply missing from the result, and the destination starts at column 4.
    assert_eq!(before_ranges[1].operation, TextOperation::Delete);
    assert_eq!(before_ranges[1].source.start_row, 20);
    assert_eq!(before_ranges[1].source.start_column, 0);
    assert_eq!(before_ranges[1].source.end_row, 20);
    assert_eq!(before_ranges[1].source.end_column, 0);
    assert_eq!(before_ranges[1].destination.start_row, 20);
    assert_eq!(before_ranges[1].destination.start_column, 4);
    assert_eq!(before_ranges[1].destination.end_row, 21);
    assert_eq!(before_ranges[1].destination.end_column, 0);

    // Note the order between the empty range and the actual range that exists. The empty range
    // must always be before an actual existing range, even if their start point is equal.
    // This is the print statement that was re-indented (column 4 -> column 8) because it now
    // lives one level deeper inside the new "if" block. Its text is identical, but its
    // position moved, so it's a Move rather than an Identical range.
    assert_eq!(before_ranges[2].operation, TextOperation::Move);
    assert_eq!(before_ranges[2].source.start_row, 20);
    assert_eq!(before_ranges[2].source.start_column, 4);
    assert_eq!(before_ranges[2].source.end_row, 21);
    assert_eq!(before_ranges[2].source.end_column, 0);
    assert_eq!(before_ranges[2].destination.start_row, 21);
    assert_eq!(before_ranges[2].destination.start_column, 8);
    assert_eq!(before_ranges[2].destination.end_row, 22);
    assert_eq!(before_ranges[2].destination.end_column, 0);

    let after_ranges = text_diff.all(1);
    // Note the symmetric relationships between source and destination ranges in the
    // before_ranges and after_ranges vectors - but for the two runs of indentation the after side
    // adds: in Python the indentation is the block (`syntax_indentation`), so the new `if` paints
    // its own and the line moved under it the four columns it gained.
    assert_eq!(after_ranges.len(), before_ranges.len() + 2);

    assert_eq!(after_ranges[0].operation, TextOperation::Identical);
    assert_eq!(after_ranges[0].source.start_row, 0);
    assert_eq!(after_ranges[0].source.start_column, 0);
    assert_eq!(after_ranges[0].source.end_row, 20);
    assert_eq!(after_ranges[0].source.end_column, 0);
    assert_eq!(after_ranges[0].destination.start_row, 0);
    assert_eq!(after_ranges[0].destination.start_column, 0);
    assert_eq!(after_ranges[0].destination.end_row, 20);
    assert_eq!(after_ranges[0].destination.end_column, 0);

    // The new `if` opens the block the old line moved into: its indentation is painted with it,
    // destined for the line it wraps.
    assert_eq!(after_ranges[1].operation, TextOperation::Insert);
    assert_eq!(after_ranges[1].source, TextRange::new(20, 0, 20, 4));
    assert_eq!(after_ranges[1].destination.start_row, 20);

    // The added "if" conditional, from its first token.
    assert_eq!(after_ranges[2].operation, TextOperation::Insert);
    assert_eq!(after_ranges[2].source.start_row, 20);
    assert_eq!(after_ranges[2].source.start_column, 4);
    assert_eq!(after_ranges[2].source.end_row, 21);
    assert_eq!(after_ranges[2].source.end_column, 0);
    assert_eq!(after_ranges[2].destination.start_row, 20);
    assert_eq!(after_ranges[2].destination.start_column, 0);
    assert_eq!(after_ranges[2].destination.end_row, 20);
    assert_eq!(after_ranges[2].destination.end_column, 0);

    // The four columns the moved line gained, destined for the line it was.
    assert_eq!(after_ranges[3].operation, TextOperation::Insert);
    assert_eq!(after_ranges[3].source, TextRange::new(21, 0, 21, 4));
    assert_eq!(after_ranges[3].destination.start_row, 20);

    // The matched existing implementation, moved one level deeper.
    assert_eq!(after_ranges[4].operation, TextOperation::Move);
    assert_eq!(after_ranges[4].source.start_row, 21);
    assert_eq!(after_ranges[4].source.start_column, 8);
    assert_eq!(after_ranges[4].source.end_row, 22);
    assert_eq!(after_ranges[4].source.end_column, 0);
    assert_eq!(after_ranges[4].destination.start_row, 20);
    assert_eq!(after_ranges[4].destination.start_column, 4);
    assert_eq!(after_ranges[4].destination.end_row, 21);
    assert_eq!(after_ranges[4].destination.end_column, 0);

    Ok(())
}

fn range(operation: TextOperation) -> RangeMatch {
    RangeMatch {
        source: TextRange::new(0, 0, 1, 0),
        destination: TextRange::new(0, 0, 1, 0),
        operation,
    }
}

#[test]
fn whitespace_stripped_equal_ignores_all_whitespace_differences() {
    assert!(whitespace_stripped_equal(
        "fn main() {\n    foo();\n}\n",
        "fn main(){foo();}"
    ));
    assert!(!whitespace_stripped_equal("fn main() {}", "fn other() {}"));
}

#[test]
fn summarize_diff_is_no_changes_when_every_range_is_identical() {
    let ranges = vec![range(TextOperation::Identical)];
    assert_eq!(
        summarize_diff("same", "same", &ranges, &ranges),
        Some(DiffSummary::NoChanges)
    );
}

#[test]
fn summarize_diff_is_no_changes_for_two_empty_files() {
    assert_eq!(
        summarize_diff("", "", &[], &[]),
        Some(DiffSummary::NoChanges)
    );
}

#[test]
fn summarize_diff_is_new_file_when_only_inserts_are_present() {
    let before_ranges: Vec<RangeMatch> = vec![];
    let after_ranges = vec![range(TextOperation::Insert)];
    assert_eq!(
        summarize_diff("", "fn main() {}", &before_ranges, &after_ranges),
        Some(DiffSummary::NewFile)
    );
}

/// One line added to an otherwise unchanged file is not `NewFile`: its `Identical` ranges
/// disqualify it.
#[test]
fn summarize_diff_is_not_new_file_when_inserts_are_mixed_with_identical_content() {
    let ranges = vec![
        range(TextOperation::Identical),
        range(TextOperation::Insert),
    ];
    assert_eq!(
        summarize_diff(
            "fn main() {\n    foo();\n}",
            "fn main() {\n    foo();\n    bar();\n}",
            &ranges,
            &ranges
        ),
        None
    );
}

#[test]
fn summarize_diff_is_not_deleted_file_when_deletes_are_mixed_with_identical_content() {
    let ranges = vec![
        range(TextOperation::Identical),
        range(TextOperation::Delete),
    ];
    assert_eq!(
        summarize_diff(
            "fn main() {\n    foo();\n    bar();\n}",
            "fn main() {\n    foo();\n}",
            &ranges,
            &ranges
        ),
        None
    );
}

#[test]
fn summarize_diff_is_deleted_file_when_only_deletes_are_present() {
    let before_ranges = vec![range(TextOperation::Delete)];
    let after_ranges: Vec<RangeMatch> = vec![];
    assert_eq!(
        summarize_diff("fn main() {}", "", &before_ranges, &after_ranges),
        Some(DiffSummary::DeletedFile)
    );
}

#[test]
fn summarize_diff_is_whitespace_only_when_stripped_content_matches_despite_move_ranges() {
    // A pure reindent paints `Move`s; only the stripped content says nothing changed.
    let ranges = vec![range(TextOperation::Move)];
    assert_eq!(
        summarize_diff(
            "fn main() {\nfoo();\n}",
            "fn main() {\n    foo();\n}",
            &ranges,
            &ranges
        ),
        Some(DiffSummary::WhitespaceOnly)
    );
}

#[test]
fn summarize_diff_is_refactor_moved_only_when_only_moves_are_present_and_content_really_differs() {
    let ranges = vec![range(TextOperation::Move)];
    assert_eq!(
        summarize_diff(
            "fn a() {}\nfn b() {}",
            "fn b() {}\nfn a() {}",
            &ranges,
            &ranges
        ),
        Some(DiffSummary::RefactorMovedOnly)
    );
}

#[test]
fn summarize_diff_is_none_for_a_genuine_mixed_edit() {
    let ranges = vec![range(TextOperation::Update), range(TextOperation::Insert)];
    assert_eq!(summarize_diff("a", "b", &ranges, &ranges), None);
}

#[test]
fn summarize_diff_prefers_whitespace_only_over_refactor_when_both_could_apply() {
    // Only `Move`s and whitespace-stripped-equal content: "reformatted" is the more specific claim.
    let ranges = vec![range(TextOperation::Move)];
    assert_eq!(
        summarize_diff("same", " same ", &ranges, &ranges),
        Some(DiffSummary::WhitespaceOnly)
    );
}

/// A reformat matched as one subtree whose start did not move produces no operations at all, and
/// is still `WhitespaceOnly`, not `NoChanges`: the files are not byte-identical.
#[test]
fn summarize_diff_is_whitespace_only_even_with_zero_operations_when_content_is_not_byte_identical()
{
    let no_ranges: Vec<RangeMatch> = vec![];
    assert_eq!(
        summarize_diff(
            "fn main() {\nfoo();\n}",
            "fn main() {\n    foo();\n}",
            &no_ranges,
            &no_ranges,
        ),
        Some(DiffSummary::WhitespaceOnly)
    );
}

/// A real parse and diff: `is_comment_only_diff` reads node kinds.
fn diff_ast(before_src: &str, after_src: &str) -> (crate::code::Code, crate::code::Code, ASTDiff) {
    let before = crate::code::Code::from_string(before_src, &crate::code::Language::Rust);
    let after = crate::code::Code::from_string(after_src, &crate::code::Language::Rust);
    let diff = crate::diff::diff_code(&before, &after);
    let ast = diff
        .ast
        .expect("diff_code should always produce an AST for valid Rust");
    (before, after, ast)
}

/// A new `line_comment` is a `//` leaf plus its own words; the words are painted too, not just the
/// marker (`rust-cost-optimization`).
#[test]
fn ranges_paints_a_wholly_new_comments_own_words_not_just_its_marker() {
    let (before, after, ast) = diff_ast("fn main() {}\n", "// hi there\nfn main() {}\n");
    let node_cache = NodeCache::build(&before, &after);
    let after_ranges = ranges(
        &after,
        &before,
        &ast,
        &node_cache,
        false,
        RenderOptions::EXTENDED,
    );

    let words_painted = after_ranges.iter().any(|r| {
        r.operation == TextOperation::Insert
            && r.source.start_row == 0
            && r.source.start_column >= 2 // past the `//` marker itself
            && (r.source.end_row > r.source.start_row || r.source.end_column > r.source.start_column)
    });
    assert!(
        words_painted,
        "a brand-new comment's own words (everything after `//`) must be painted Insert, not \
         silently dropped: {after_ranges:?}"
    );
}

/// A string literal its children fully cover (`"` + content + `"`) descends normally, so the
/// whitespace between it and its siblings still merges: a new `let s = "a" + b;` is one `Insert`
/// end to end, not split around the literal (`java-add-logging`).
#[test]
fn a_no_gap_string_literal_does_not_break_whitespace_merging_with_a_sibling() {
    let (before, after, ast) =
        diff_ast("fn main() {}\n", "fn main() {\n    let s = \"a\" + b;\n}\n");
    let node_cache = NodeCache::build(&before, &after);
    let after_ranges = ranges(
        &after,
        &before,
        &ast,
        &node_cache,
        false,
        RenderOptions::EXTENDED,
    );

    let row1_inserts: Vec<_> = after_ranges
        .iter()
        .filter(|r| r.operation == TextOperation::Insert && r.source.start_row == 1)
        .collect();
    assert_eq!(
        row1_inserts.len(),
        1,
        "the whole new `let s = \"a\" + b;` statement should merge into one Insert range - \
         more than one means a gap (like the whitespace around `+`) split it apart: \
         {after_ranges:?}"
    );
    assert_eq!(
        row1_inserts[0].source.start_column, 4,
        "the merged Insert range should start at `let`, right after the line's indentation: \
         {after_ranges:?}"
    );
}
/// Swapping two sibling functions (same column, different rows) paints `Move`, not nothing
/// (`crossed_backwards`).
#[test]
fn sibling_reorder_produces_move_ranges_and_a_refactor_moved_summary() {
    let before_src = "fn main() {\n    let a = 1;\n    println!(\"{}\", a);\n}\n\nfn helper(x: i32) -> i32 {\n    x * 2\n}\n";
    let after_src = "fn helper(x: i32) -> i32 {\n    x * 2\n}\n\nfn main() {\n    let a = 1;\n    println!(\"{}\", a);\n}\n";
    let (before, after, ast) = diff_ast(before_src, after_src);
    let node_cache = NodeCache::build(&before, &after);
    let text_diff = TextDiff::from(&before, &after, &ast, &node_cache);
    let before_ranges = text_diff.all(0);
    let after_ranges = text_diff.all(1);

    for (side, ranges) in [("before", &before_ranges), ("after", &after_ranges)] {
        assert!(
            ranges.iter().any(|r| r.operation == TextOperation::Move),
            "{side} side should contain a Move range for a sibling reorder, got {ranges:?}"
        );
        assert!(
            ranges
                .iter()
                .all(|r| matches!(r.operation, TextOperation::Move | TextOperation::Identical)),
            "{side} side of a pure reorder should only have Move/Identical ranges, got {ranges:?}"
        );
    }
    assert_eq!(
        summarize_diff(before_src, after_src, &before_ranges, &after_ranges),
        Some(DiffSummary::RefactorMovedOnly)
    );
}

/// Content shifted down by an insertion above keeps its column and order, so stays `Identical`.
#[test]
fn unrelated_insertion_does_not_flag_shifted_content_as_moved() {
    let before_src = "fn main() {\n    foo();\n}\n\nfn helper() {\n    bar();\n}\n";
    let after_src = "fn added() {}\n\nfn main() {\n    foo();\n}\n\nfn helper() {\n    bar();\n}\n";
    let (before, after, ast) = diff_ast(before_src, after_src);
    let node_cache = NodeCache::build(&before, &after);
    let text_diff = TextDiff::from(&before, &after, &ast, &node_cache);
    for (side, ranges) in [("before", &text_diff.all(0)), ("after", &text_diff.all(1))] {
        assert!(
            !ranges.iter().any(|r| r.operation == TextOperation::Move),
            "{side} side should have no Move ranges when content merely shifted down, got {ranges:?}"
        );
    }
}

/// A changed comment maps `MatchButNotIdentical`, not `Update`, and still counts as a change, in
/// agreement with what `ranges` paints.
#[test]
fn is_comment_only_diff_is_true_when_only_a_comments_text_changed() {
    let (before, after, ast) = diff_ast(
        "// old comment\nfn main() {}",
        "// new comment\nfn main() {}",
    );
    let node_cache = NodeCache::build(&before, &after);
    assert!(is_comment_only_diff(&before, &after, &ast, &node_cache));
}

#[test]
fn is_comment_only_diff_is_true_when_a_comment_was_inserted() {
    let (before, after, ast) = diff_ast("fn main() {}", "// a comment\nfn main() {}");
    let node_cache = NodeCache::build(&before, &after);
    assert!(is_comment_only_diff(&before, &after, &ast, &node_cache));
}

#[test]
fn is_comment_only_diff_is_true_when_a_comment_was_deleted() {
    let (before, after, ast) = diff_ast("// a comment\nfn main() {}", "fn main() {}");
    let node_cache = NodeCache::build(&before, &after);
    assert!(is_comment_only_diff(&before, &after, &ast, &node_cache));
}

#[test]
fn is_comment_only_diff_is_false_for_a_real_code_change() {
    let (before, after, ast) = diff_ast("fn main() { old(); }", "fn main() { new(); }");
    let node_cache = NodeCache::build(&before, &after);
    assert!(!is_comment_only_diff(&before, &after, &ast, &node_cache));
}

#[test]
fn is_comment_only_diff_is_false_when_a_comment_and_real_code_both_changed() {
    let (before, after, ast) = diff_ast(
        "// old comment\nfn main() { old(); }",
        "// new comment\nfn main() { new(); }",
    );
    let node_cache = NodeCache::build(&before, &after);
    assert!(!is_comment_only_diff(&before, &after, &ast, &node_cache));
}

#[test]
fn is_comment_only_diff_is_false_when_nothing_changed_at_all() {
    // "Comment-only" is a claim about what changed; with nothing changed it is false.
    let (before, after, ast) = diff_ast("fn main() {}", "fn main() {}");
    let node_cache = NodeCache::build(&before, &after);
    assert!(!is_comment_only_diff(&before, &after, &ast, &node_cache));
}

/// A statement wrapped one level deeper stays `Identical` in the AST, but its enclosing block
/// changed, so the diff is not comment-only.
#[test]
fn is_comment_only_diff_is_false_when_a_statement_moves_one_level_deeper() {
    let (before, after, ast) = diff_ast(
        "fn main() {\n    foo();\n    bar();\n}",
        "fn main() {\n    foo();\n    if true {\n        bar();\n    }\n}",
    );
    let node_cache = NodeCache::build(&before, &after);
    assert!(!is_comment_only_diff(&before, &after, &ast, &node_cache));
}

#[test]
fn summarize_diff_with_comment_check_reports_comment_only_over_no_classification() {
    let ranges = vec![range(TextOperation::Update)];
    assert_eq!(
        summarize_diff_with_comment_check("// a", "// b", &ranges, &ranges, true),
        Some(DiffSummary::CommentOnly)
    );
}

#[test]
fn summarize_diff_with_comment_check_reports_comment_only_over_refactor_moved_only() {
    let ranges = vec![range(TextOperation::Move)];
    assert_eq!(
        summarize_diff_with_comment_check(
            "fn a() {}\nfn b() {}",
            "fn b() {}\nfn a() {}",
            &ranges,
            &ranges,
            true,
        ),
        Some(DiffSummary::CommentOnly)
    );
}

#[test]
fn summarize_diff_with_comment_check_does_not_override_new_file() {
    let before_ranges: Vec<RangeMatch> = vec![];
    let after_ranges = vec![range(TextOperation::Insert)];
    assert_eq!(
        summarize_diff_with_comment_check(
            "",
            "// just a comment",
            &before_ranges,
            &after_ranges,
            true,
        ),
        Some(DiffSummary::NewFile),
        "a wholly new file should stay NewFile even if it's all comments"
    );
}

#[test]
fn summarize_diff_with_comment_check_ignores_the_flag_when_false() {
    let ranges = vec![range(TextOperation::Move)];
    assert_eq!(
        summarize_diff_with_comment_check(
            "fn a() {}\nfn b() {}",
            "fn b() {}\nfn a() {}",
            &ranges,
            &ranges,
            false,
        ),
        Some(DiffSummary::RefactorMovedOnly)
    );
}

/// Under `MINIMAL`, one changed character inside a long identifier is one narrow `Update`.
#[test]
fn ranges_decomposes_a_small_change_inside_a_long_identifier() {
    let (before, after, ast) = diff_ast(
        "fn main() {\n    let long_identifier_name = 5;\n}",
        "fn main() {\n    let long_identifier_nome = 5;\n}",
    );
    let node_cache = NodeCache::build(&before, &after);
    let before_ranges = ranges(
        &before,
        &after,
        &ast,
        &node_cache,
        true,
        RenderOptions::MINIMAL,
    );

    let updates: Vec<_> = before_ranges
        .iter()
        .filter(|r| r.operation == TextOperation::Update)
        .collect();
    assert_eq!(
        updates.len(),
        1,
        "expected exactly one Update sub-range, got {before_ranges:?}"
    );
    let update = updates[0];
    assert_eq!(update.source.start_row, 1);
    assert_eq!(update.source.end_row, 1);
    assert_eq!(
        update.source.end_column - update.source.start_column,
        1,
        "the Update range should cover only the single changed character, not the whole \
         20-character identifier"
    );

    let after_ranges = ranges(
        &after,
        &before,
        &ast,
        &node_cache,
        false,
        RenderOptions::MINIMAL,
    );
    let after_updates: Vec<_> = after_ranges
        .iter()
        .filter(|r| r.operation == TextOperation::Update)
        .collect();
    assert_eq!(after_updates.len(), 1);
    assert_eq!(
        after_updates[0].source.end_column - after_updates[0].source.start_column,
        1,
        "the after->before direction must independently find the same narrow width"
    );
}

/// Under `EXTENDED`, the rename from the test above is painted whole on both sides - ground-truth
/// invariant 16's `Extended` half, via [`RenderOptions::whole_identifier_updates`].
#[test]
fn extended_paints_a_renamed_identifier_whole() {
    let (before, after, ast) = diff_ast(
        "fn main() {\n    let long_identifier_name = 5;\n}",
        "fn main() {\n    let long_identifier_nome = 5;\n}",
    );
    let node_cache = NodeCache::build(&before, &after);
    for (source, destination, source_is_before) in
        [(&before, &after, true), (&after, &before, false)]
    {
        let updates: Vec<_> = ranges(
            source,
            destination,
            &ast,
            &node_cache,
            source_is_before,
            RenderOptions::EXTENDED,
        )
        .into_iter()
        .filter(|r| r.operation == TextOperation::Update)
        .collect();
        assert_eq!(updates.len(), 1, "expected one Update, got {updates:?}");
        assert_eq!(
            updates[0].source.end_column - updates[0].source.start_column,
            "long_identifier_name".len(),
            "EXTENDED should paint the whole renamed identifier"
        );
    }
}

/// `whole_identifier_updates` is scoped to identifiers, and a changed comment is
/// `whole_word_updates`'s: under `MINIMAL` a changed year stays narrow.
#[test]
fn minimal_keeps_a_changed_comment_narrow() {
    let (before, after, ast) = diff_ast(
        "// Copyright 2025 Example\nfn main() {}\n",
        "// Copyright 2026 Example\nfn main() {}\n",
    );
    let node_cache = NodeCache::build(&before, &after);
    let updates: Vec<_> = ranges(
        &before,
        &after,
        &ast,
        &node_cache,
        true,
        RenderOptions::MINIMAL,
    )
    .into_iter()
    .filter(|r| r.operation == TextOperation::Update)
    .collect();
    assert_eq!(updates.len(), 1, "expected one Update, got {updates:?}");
    assert!(
        updates[0].source.end_column - updates[0].source.start_column <= 2,
        "only the changed digit(s) of the year should be painted, got {:?}",
        updates[0]
    );
}

/// [`RenderOptions::whole_pair_updates`] reports the same edit as one `Update` over the whole
/// identifier.
#[test]
fn ranges_reports_the_whole_identifier_when_whole_pair_updates_is_set() {
    let (before, after, ast) = diff_ast(
        "fn main() {\n    let long_identifier_name = 5;\n}",
        "fn main() {\n    let long_identifier_nome = 5;\n}",
    );
    let node_cache = NodeCache::build(&before, &after);
    let before_ranges = ranges(
        &before,
        &after,
        &ast,
        &node_cache,
        true,
        RenderOptions {
            whole_pair_updates: true,
            ..RenderOptions::EXTENDED
        },
    );

    let updates: Vec<_> = before_ranges
        .iter()
        .filter(|r| r.operation == TextOperation::Update)
        .collect();
    assert_eq!(
        updates.len(),
        1,
        "expected exactly one Update sub-range, got {before_ranges:?}"
    );
    assert_eq!(
        updates[0].source.end_column - updates[0].source.start_column,
        "long_identifier_name".len(),
        "the Update range should cover the whole identifier, not just the changed character"
    );
}

/// With no common prefix or suffix, the whole span is the `Update`.
#[test]
fn ranges_falls_back_to_a_whole_span_update_when_there_is_no_common_affix() {
    let (before, after, ast) = diff_ast(
        "fn main() {\n    let foo = 5;\n}",
        "fn main() {\n    let bar = 5;\n}",
    );
    let node_cache = NodeCache::build(&before, &after);
    let before_ranges = ranges(
        &before,
        &after,
        &ast,
        &node_cache,
        true,
        RenderOptions::EXTENDED,
    );

    let updates: Vec<_> = before_ranges
        .iter()
        .filter(|r| r.operation == TextOperation::Update)
        .collect();
    assert_eq!(updates.len(), 1);
    assert_eq!(
        updates[0].source.end_column - updates[0].source.start_column,
        3,
        "\"foo\" and \"bar\" share no common prefix/suffix, so the whole 3-character \
         identifier should be reported as changed"
    );
}

/// A comment's words sit in one gap after its `//` child, so a small change in them splits like an
/// identifier's.
#[test]
fn ranges_decomposes_a_small_change_inside_a_comment() {
    let (before, after, ast) = diff_ast(
        "// hello world!\nfn main() {}",
        "// hello universe!\nfn main() {}",
    );
    let node_cache = NodeCache::build(&before, &after);
    let before_ranges = ranges(
        &before,
        &after,
        &ast,
        &node_cache,
        true,
        RenderOptions::EXTENDED,
    );

    let updates: Vec<_> = before_ranges
        .iter()
        .filter(|r| r.operation == TextOperation::Update)
        .collect();
    assert_eq!(
        updates.len(),
        1,
        "expected exactly one Update sub-range inside the comment, got {before_ranges:?}"
    );
    assert_eq!(
        updates[0].source.end_column - updates[0].source.start_column,
        5,
        "\"world\" (5 chars) should be the only part marked changed, not the whole comment"
    );

    let identical_in_comment: Vec<_> = before_ranges
        .iter()
        .filter(|r| {
            r.operation == TextOperation::Identical
                && r.source.start_row == 0
                && r.source.end_row == 0
        })
        .collect();
    assert!(
        !identical_in_comment.is_empty(),
        "the common \"// hello \" prefix should be reported as Identical, not swallowed into \
         the Update: {before_ranges:?}"
    );
}

/// An unrelated earlier insertion shifts the changed identifier to different columns on each side.
/// The decomposed ranges bypass merging, so both sides still carry the narrow `Update` and
/// `merge_ranges` stays aligned.
#[test]
fn ranges_decomposition_survives_an_unrelated_earlier_insertion() {
    let (before, after, ast) = diff_ast(
        "fn main() {\n    let short = 1;\n    let long_identifier_name = 5;\n}",
        "fn main() {\n    let inserted_line = 0;\n    let short = 1;\n    \
         let long_identifier_nome = 5;\n}",
    );
    let node_cache = NodeCache::build(&before, &after);

    // `MINIMAL`: the narrow split is what this guards, and `EXTENDED` paints the rename whole.
    let text_diff =
        TextDiff::from_with_options(&before, &after, &ast, &node_cache, RenderOptions::MINIMAL);
    let before_ranges = text_diff.all(0);
    let after_ranges = text_diff.all(1);

    let before_updates: Vec<_> = before_ranges
        .iter()
        .filter(|r| r.operation == TextOperation::Update)
        .collect();
    let after_updates: Vec<_> = after_ranges
        .iter()
        .filter(|r| r.operation == TextOperation::Update)
        .collect();
    assert_eq!(before_updates.len(), 1, "{before_ranges:?}");
    assert_eq!(after_updates.len(), 1, "{after_ranges:?}");
    assert_eq!(
        before_updates[0].source.end_column - before_updates[0].source.start_column,
        1
    );
    assert_eq!(
        after_updates[0].source.end_column - after_updates[0].source.start_column,
        1
    );
}
/// A phrase appended inside a string literal is an `Insert`: one side's middle is empty, so
/// nothing was replaced.
#[test]
fn a_phrase_added_inside_a_string_renders_as_an_insert_not_an_update() {
    let before = Code::from_string(
        "let s = \"Fetch user data\";\n",
        &crate::code::Language::Rust,
    );
    let after = Code::from_string(
        "let s = \"Fetch user data from API\";\n",
        &crate::code::Language::Rust,
    );
    let diff = crate::diff::diff_code(&before, &after);
    let ast = diff.ast.as_ref().expect("an AST diff");
    let node_cache = NodeCache::build(&before, &after);
    let text_diff = TextDiff::from(&before, &after, ast, &node_cache);

    let ops: Vec<TextOperation> = text_diff
        .all(1)
        .iter()
        .filter(|r| !r.source.is_empty())
        .map(|r| r.operation.clone())
        .collect();
    assert!(
        ops.contains(&TextOperation::Insert),
        "the added words should read as an insertion, got {ops:?}"
    );
    assert!(
        !ops.contains(&TextOperation::Update),
        "and nothing here was replaced, so nothing should be an update: {ops:?}"
    );
}

/// `IntBox` -> `Box` leaves an empty middle too. `EXTENDED` paints a renamed identifier whole
/// (`whole_identifier_updates`), so it is no deletion of `Int` there.
#[test]
fn a_renamed_identifier_stays_an_update_under_extended() {
    let before = Code::from_string("struct IntBox;\n", &crate::code::Language::Rust);
    let after = Code::from_string("struct Box;\n", &crate::code::Language::Rust);
    let diff = crate::diff::diff_code(&before, &after);
    let ast = diff.ast.as_ref().expect("an AST diff");
    let node_cache = NodeCache::build(&before, &after);
    let text_diff = TextDiff::from(&before, &after, ast, &node_cache);

    let ops: Vec<TextOperation> = text_diff
        .all(0)
        .iter()
        .filter(|r| !r.source.is_empty())
        .map(|r| r.operation.clone())
        .collect();
    assert!(
        !ops.contains(&TextOperation::Delete),
        "EXTENDED paints a rename whole, not a deletion of the dropped prefix: {ops:?}"
    );
}

/// Under `MINIMAL` the same `IntBox` -> `Box` is narrowed, and `Int` is a whole word of the name,
/// so it is a deletion, as the `Minimal` paintings mark a name losing a word. A name losing part
/// of a word keeps its `Update` (`nums` -> `num`, `rust-algorithm-change`). A non-name losing a
/// part is a deletion: the CSS property `-webkit-transition` becoming `transition`
/// (`css-wordpress-wordpress-remove-webkit-prefix`).
#[test]
fn a_part_dropped_from_a_non_name_or_a_word_dropped_from_a_name_is_a_delete() {
    let painted = |before: &str, after: &str, language| {
        let before = Code::from_string(before, &language);
        let after = Code::from_string(after, &language);
        let diff = crate::diff::diff_code(&before, &after);
        let ast = diff.ast.as_ref().expect("an AST diff");
        let node_cache = NodeCache::build(&before, &after);
        TextDiff::from_with_options(&before, &after, ast, &node_cache, RenderOptions::MINIMAL)
            .all(0)
            .iter()
            .filter(|r| !r.source.is_empty() && r.operation != TextOperation::Identical)
            .map(|r| {
                (
                    r.operation.clone(),
                    r.source.start_column,
                    r.source.end_column,
                )
            })
            .collect::<Vec<_>>()
    };

    assert_eq!(
        painted(
            "struct IntBox;\n",
            "struct Box;\n",
            crate::code::Language::Rust
        ),
        vec![(TextOperation::Delete, 7, 10)]
    );
    assert_eq!(
        painted(
            "struct nums;\n",
            "struct num;\n",
            crate::code::Language::Rust
        ),
        vec![(TextOperation::Update, 10, 11)]
    );
    assert_eq!(
        painted(
            "a {\n  -webkit-transition: none;\n}\n",
            "a {\n  transition: none;\n}\n",
            crate::code::Language::CSS
        ),
        vec![(TextOperation::Delete, 2, 10)]
    );
}

/// A name's one-sided middle reads as whole words where one slide puts it on word boundaries:
/// `Decision` -> `DownloadSpecDecision` first reads as `ownloadSpecD` inserted, and is
/// `DownloadSpec`; a middle inside a word has no such slide.
#[test]
fn a_names_middle_slides_onto_whole_words() {
    // `options` -> `tee_options`: `tee_` already sits on the boundary after `_`.
    assert_eq!(slide_to_whole_words("tee_options", 0, 4), Some(0));
    assert_eq!(slide_to_whole_words("DownloadSpecDecision", 1, 13), Some(1));
    assert_eq!(
        slide_to_whole_words("PCT_NORMAL_IMPROVEMENT", 4, 11),
        Some(0)
    );
    assert_eq!(slide_to_whole_words("HTTPServer", 0, 4), Some(0));
    assert_eq!(slide_to_whole_words("constructor", 1, 11), None);
    assert_eq!(slide_to_whole_words("nums", 3, 4), None);
}

/// A name replaced by one that shares only letters is renamed whole; a shared word, a respelling
/// and a change of case keep their narrow reading.
#[test]
fn a_rename_sharing_only_letters_is_whole() {
    let affixes = |a: &str, b: &str| {
        let prefix = common_prefix_byte_len(a, b);
        let suffix = common_suffix_byte_len(&a[prefix..], &b[prefix..]);
        word_aligned_rename_affixes(a, b, prefix, suffix)
    };
    assert_eq!(affixes("largest", "biggest"), (0, 0));
    assert_eq!(affixes("first", "front"), (0, 0));
    assert_eq!(affixes("const", "let"), (0, 0));
    assert_eq!(affixes("val", "var"), (0, 0));
    assert_eq!(affixes("fooCount", "barCount"), (0, 5));
    assert_eq!(affixes("minMiddleIndex", "maxMiddleIndex"), (1, 11));
    assert_eq!(affixes("childs", "children"), (5, 0));
    assert_eq!(affixes("Imaging", "imaging"), (0, 6));
    assert_eq!(affixes("chromosomes", "getChromosomes"), (0, 10));
    // One middle empty: not a replacement, left alone.
    assert_eq!(affixes("options", "tee_options"), (0, 7));
}

/// Under `MINIMAL`, `largest` -> `biggest` paints each name whole.
#[test]
fn minimal_paints_a_rename_sharing_only_letters_whole() {
    let before = Code::from_string("fn f() { g(largest); }\n", &crate::code::Language::Rust);
    let after = Code::from_string("fn f() { g(biggest); }\n", &crate::code::Language::Rust);
    let ast = crate::diff::diff_code(&before, &after);
    let node_cache = crate::diff::NodeCache::build(&before, &after);
    let text_diff = TextDiff::from_with_options(
        &before,
        &after,
        ast.ast.as_ref().unwrap(),
        &node_cache,
        RenderOptions::MINIMAL,
    );
    for side in [0, 1] {
        let updates: Vec<_> = text_diff
            .all(side)
            .iter()
            .filter(|r| r.operation == TextOperation::Update)
            .map(|r| (r.source.start_column, r.source.end_column))
            .collect();
        assert_eq!(updates, vec![(11, 18)], "side {side}");
    }
}

/// A changed operator is a renamed name too, so `%%` -> `%` stays one `Update`
/// (`scala-ymnk-jzlib-interesting-probably-has-no-optimal-solution`); content never is.
#[test]
fn renamed_names_are_identifiers_and_operators_outside_content() {
    assert!(is_renamed_name("identifier", "IntBox", "Box"));
    assert!(is_renamed_name("operator", "%%", "%"));
    assert!(!is_renamed_name(
        "property_name",
        "-webkit-transition",
        "transition"
    ));
    assert!(!is_renamed_name("string_content", "Fetch", "FetchAll"));
}

/// The common suffix is capped so it never overlaps the prefix, which leaves a node in a repeated
/// tail outside it: in `f(a)` -> `f(a, a)` the kept `a` is the after row's second one. Its tail
/// from the node on, `a)`, is the same on both rows, so the edit is beside it: under `MINIMAL`
/// by the tail read from the node, under `EXTENDED` because the prefix took only the node itself
/// (`'todo'` behind an added `'draft', `, `settings-example-vim`).
#[test]
fn a_node_in_a_repeated_tail_is_untouched_on_its_row() {
    let untouched = |read_rows_carrying_several_edits| {
        node_untouched_on_its_row(
            &RowPair::new(
                &SourceText::new("f(a)\n"),
                &SourceText::new("f(a, a)\n"),
                0,
                0,
            ),
            &TextRange::new(0, 2, 0, 3),
            &TextRange::new(0, 5, 0, 6),
            read_rows_carrying_several_edits,
            true,
            true,
            true,
        )
    };
    assert!(untouched(true));
    assert!(untouched(false));
}

/// A row carrying two edits, one on each side of an untouched node (`cpp-add-const-correctness`).
/// The node is in neither common affix; `node_uniquely_placed_on_its_row` reads it as untouched
/// because its text occurs once on each row, at its own columns. `EXTENDED` still paints it.
#[test]
fn paint_displaced_moves_gates_a_node_between_two_edits_on_its_own_row() {
    let before = Code::from_string(
        "void printVector(std::vector<int> vec) {\n}\n",
        &crate::code::Language::CPP,
    );
    let after = Code::from_string(
        "void printVector(const std::vector<int>& vec) {\n}\n",
        &crate::code::Language::CPP,
    );
    let ast = crate::diff::diff_code(&before, &after);
    let node_cache = crate::diff::NodeCache::build(&before, &after);

    let type_is_identical = |options| {
        TextDiff::from_with_options(
            &before,
            &after,
            ast.ast.as_ref().unwrap(),
            &node_cache,
            options,
        )
        .all(0)
        .iter()
        .any(|r| {
            r.operation == TextOperation::Identical
                && r.source.start_row == 0
                && r.source.start_column == 17
        })
    };

    assert!(
        type_is_identical(RenderOptions::MINIMAL),
        "the type neither edit touched must not paint Move under MINIMAL"
    );
    assert!(
        !type_is_identical(RenderOptions::EXTENDED),
        "EXTENDED still paints a displaced node, the same split paint_displaced_moves already makes"
    );
}

/// `settings-example-go` under `MINIMAL`: `func (s Shelf) Label() string {\n\treturn ..\n}` ->
/// `func (s Shelf) Name() string { return .. }` joins a body onto its signature's row, and
/// `largest := slices.Max(pair[:])` -> `heaviest := slices.Max(pair)` renames what precedes a
/// call. Every token stays a child of its partner's parent, in order, so none is a `Move`.
#[test]
fn a_token_slid_inside_its_own_construct_is_not_moved_under_minimal() -> Result<()> {
    let (before, after) = &*crate::test::helper::handmade_test_code_pair("settings-example-go")?;
    let ast = crate::diff::diff_code(before, after);
    let node_cache = crate::diff::NodeCache::build(before, after);
    let text_diff = TextDiff::from_with_options(
        before,
        after,
        ast.ast.as_ref().unwrap(),
        &node_cache,
        RenderOptions::MINIMAL,
    );
    let moved_on = |row: usize| {
        text_diff
            .all(0)
            .iter()
            .any(|r| r.operation == TextOperation::Move && r.source.start_row == row)
    };
    assert!(!moved_on(13), "`() string {{` joined by its body");
    assert!(!moved_on(14), "`return` joined onto the signature's row");
    Ok(())
}

/// `settings-example-java`: `List.of(3, 4)` -> `{3, 4}` keeps `3, 4` where it was in a wrapper
/// replaced by another construct, so `MINIMAL` does not paint it moved.
#[test]
fn values_kept_in_a_replaced_wrapper_are_not_moved_under_minimal() -> Result<()> {
    let (before, after) = &*crate::test::helper::handmade_test_code_pair("settings-example-java")?;
    let ast = crate::diff::diff_code(before, after);
    let node_cache = crate::diff::NodeCache::build(before, after);
    let text_diff = TextDiff::from_with_options(
        before,
        after,
        ast.ast.as_ref().unwrap(),
        &node_cache,
        RenderOptions::MINIMAL,
    );
    let row = before
        .contents
        .lines()
        .position(|line| line.contains("List.of(3, 4)"))
        .unwrap();
    assert!(
        !text_diff
            .all(0)
            .iter()
            .any(|r| r.operation == TextOperation::Move && r.source.start_row == row),
        "`3, 4` painted moved"
    );
    Ok(())
}

/// A row rewritten around its one surviving fragment (`typescript-async-await`): `function
/// fetchData(` is unique on both rows, but there is no common suffix, so it still paints `Move`.
#[test]
fn a_row_rewritten_around_its_one_surviving_fragment_still_paints_move() {
    let before = Code::from_string(
        "function fetchData(callback: (data: string) => void): void {\n    return;\n}\n",
        &crate::code::Language::TypeScript,
    );
    let after = Code::from_string(
        "async function fetchData(): Promise<string> {\n    return;\n}\n",
        &crate::code::Language::TypeScript,
    );
    let ast = crate::diff::diff_code(&before, &after);
    let node_cache = crate::diff::NodeCache::build(&before, &after);

    assert!(
        !TextDiff::from_with_options(
            &before,
            &after,
            ast.ast.as_ref().unwrap(),
            &node_cache,
            RenderOptions::MINIMAL,
        )
        .all(0)
        .iter()
        .any(|r| {
            r.operation == TextOperation::Identical
                && r.source.start_row == 0
                && r.source.start_column == 0
        }),
        "a fragment of a rewritten row is relocated, not displaced"
    );
}

/// Text that repeats on its row declines: "it stayed" and "it is the other one" both fit.
#[test]
fn a_node_whose_text_repeats_on_its_row_is_not_read_as_displaced() {
    let source_row: Vec<char> = "let a = count + count + one;".chars().collect();
    let destination_row: Vec<char> = "let a = count + two + count + one;".chars().collect();
    // The first `count`, at its own columns on both sides.
    let s = text_range_on(0, 8, 13);
    let d = text_range_on(0, 8, 13);
    assert!(!node_uniquely_placed_on_its_row(
        &source_row,
        &destination_row,
        &s,
        &d
    ));
}

/// `é` and `è` share their first UTF-8 byte, but no character: the common affixes stay on char
/// boundaries of both strings, so slicing at them never panics.
#[test]
fn common_affixes_never_split_a_multibyte_character() {
    assert_eq!(common_prefix_byte_len("é", "è"), 0);
    assert_eq!(common_suffix_byte_len("aé", "bé"), "é".len());
    assert_eq!(common_prefix_byte_len("xé", "xé!"), "xé".len());
}

/// Hashed lines carry no identity that survives relocation, so a moved line is a delete plus an
/// insert, as in `diff -u`.
#[test]
fn plain_text_line_diff_never_reports_a_move() {
    let (before, after) = plain_text_line_diff("moved line\na\nb\nc\n", "a\nb\nc\nmoved line\n");
    assert_eq!(
        changed_row_spans(&before),
        vec![(TextOperation::Delete, 0, 1)]
    );
    assert_eq!(
        changed_row_spans(&after),
        vec![(TextOperation::Insert, 3, 4)]
    );
}

/// `myers_lcs` can leave two identical lines unmatched (reordered duplicates); pairing them as a
/// rewrite would claim a match it deliberately did not make.
#[test]
fn shared_affix_declines_two_identical_lines() {
    assert_eq!(shared_affix("same line", "same line"), None);
    assert_eq!(shared_affix("same line", "same lime"), Some((7, 1)));
}

/// A range through the end of a file with no final newline ends one row past the last line, and
/// the trailing trim steps back onto that line rather than dropping the range.
#[test]
fn trailing_trim_keeps_a_range_that_runs_off_a_file_with_no_final_newline() {
    let lines: Vec<&str> = "a\nfoo()".split('\n').collect();
    assert_eq!(
        trim_trailing_whitespace(&lines, &TextRange::new(1, 0, 2, 0)),
        Some(TextRange::new(1, 0, 1, 5))
    );
}

/// Under `EXTENDED`, a wholly new line's insertion grows back over its indentation, even when the
/// matched range before it ends at column 0 of that line.
#[test]
fn extended_grows_an_insert_over_the_indentation_of_its_own_line() {
    let source = "fn f() {\n    new();\n}\n";
    let ranges = [
        RangeMatch {
            source: TextRange::new(0, 0, 1, 0),
            destination: TextRange::new(0, 0, 1, 0),
            operation: TextOperation::Identical,
        },
        RangeMatch {
            source: TextRange::new(1, 4, 1, 10),
            destination: TextRange::zero(),
            operation: TextOperation::Insert,
        },
    ];
    let painted = ranges_for_options(&ranges, source, RenderOptions::EXTENDED);
    assert_eq!(painted[1].source, TextRange::new(1, 0, 1, 10));
}

/// Indentation in front of an insertion on a row that also holds matched content belongs to that
/// content, so the insertion does not grow over it (`const ` before a moved declaration).
#[test]
fn extended_does_not_grow_an_insert_over_indentation_a_matched_range_shares() {
    let source = "    const int x\n";
    let ranges = [
        RangeMatch {
            source: TextRange::new(0, 4, 0, 10),
            destination: TextRange::zero(),
            operation: TextOperation::Insert,
        },
        RangeMatch {
            source: TextRange::new(0, 10, 0, 15),
            destination: TextRange::new(0, 4, 0, 9),
            operation: TextOperation::Move,
        },
    ];
    let painted = ranges_for_options(&ranges, source, RenderOptions::EXTENDED);
    assert_eq!(painted[0].source, TextRange::new(0, 4, 0, 9));
}

#[test]
fn toggling_an_out_of_range_option_is_a_no_op() {
    let mut options = RenderOptions::EXTENDED;
    options.toggle(options.options().len());
    assert_eq!(options, RenderOptions::EXTENDED);
}

#[test]
fn every_member_of_an_identical_group_paints_as_a_move_even_in_place() {
    use crate::code::Language;
    use crate::diff::{ASTMapping, ASTMappingReason};

    let before = Code::from_string("fn main() {\n    foo();\n}\n", &Language::Rust);
    let after = Code::from_string("fn main() {\n    foo();\n    foo();\n}\n", &Language::Rust);
    let statements = |code: &Code| -> Vec<usize> {
        let root = code.ast.as_ref().unwrap().root_node();
        let body = root.child(0).unwrap().child_by_field_name("body").unwrap();
        let mut cursor = body.walk();
        body.named_children(&mut cursor)
            .map(|node| node.id())
            .collect()
    };
    let mut diff = ASTDiff::default();
    // One call became two: the first copy is still in place, the second is new text.
    diff.add_group(
        &statements(&before),
        &statements(&after),
        ASTMapping::identical(ASTMappingReason::IdenticalHash),
    );
    let node_cache = NodeCache::build(&before, &after);

    for options in [RenderOptions::MINIMAL, RenderOptions::EXTENDED] {
        let text = TextDiff::from_with_options(&before, &after, &diff, &node_cache, options);
        let moved_rows = |side: usize| -> Vec<usize> {
            text.all(side)
                .iter()
                .filter(|range| range.operation == TextOperation::Move)
                .map(|range| range.source.start_row)
                .collect()
        };
        assert_eq!(moved_rows(0), vec![1], "{options:?}");
        assert_eq!(moved_rows(1), vec![1, 2], "{options:?}");
    }
}

/// The text each non-`Identical` range of `side` (0 before, 1 after) covers, in order, under
/// `options`: what a reader sees highlighted.
fn painted_texts(
    language: crate::code::Language,
    before_src: &str,
    after_src: &str,
    side: usize,
    options: RenderOptions,
) -> Vec<String> {
    let mut before = crate::code::Code::from_string(before_src, &language);
    let mut after = crate::code::Code::from_string(after_src, &language);
    before.ensure_parsed().unwrap();
    after.ensure_parsed().unwrap();
    let diff = crate::diff::diff_code(&before, &after);
    let ast = diff.ast.expect("both sides parse");
    let node_cache = NodeCache::build(&before, &after);
    let text = TextDiff::from_with_options(&before, &after, &ast, &node_cache, options);
    let source = if side == 0 { before_src } else { after_src };
    let rows: Vec<&str> = source.split('\n').collect();
    text.all(side)
        .iter()
        .filter(|r| r.operation != TextOperation::Identical)
        .map(|r| {
            let s = &r.source;
            if s.start_row == s.end_row {
                rows[s.start_row][s.start_column..s.end_column].to_string()
            } else {
                let mut out = rows[s.start_row][s.start_column..].to_string();
                for row in &rows[s.start_row + 1..s.end_row] {
                    out.push('\n');
                    out.push_str(row);
                }
                out.push('\n');
                out.push_str(&rows[s.end_row][..s.end_column]);
                out
            }
        })
        .collect()
}

/// An escape splits a string's content into two gaps; an edit in either is narrowed within it
/// rather than lost (`python-odoo-odoo-version`'s `Odoo 20` -> `Odoo 22`).
#[test]
fn an_edit_beside_an_escape_inside_a_string_is_painted() {
    for preset in [RenderOptions::MINIMAL, RenderOptions::EXTENDED] {
        for (before, after, old, new) in [
            (
                "s = \"alpha one\\tbeta\"\n",
                "s = \"alpha two\\tbeta\"\n",
                "one",
                "two",
            ),
            (
                "s = \"alpha\\tbeta one\"\n",
                "s = \"alpha\\tbeta two\"\n",
                "one",
                "two",
            ),
        ] {
            let language = crate::code::Language::Python;
            assert_eq!(painted_texts(language, before, after, 0, preset), [old]);
            assert_eq!(painted_texts(language, before, after, 1, preset), [new]);
        }
    }
}

/// An entity splits an XML attribute value the same way.
#[test]
fn an_edit_beside_an_entity_in_an_attribute_value_is_painted() {
    let (before, after) = ("<a b=\"x &amp; one\"/>\n", "<a b=\"x &amp; two\"/>\n");
    let language = crate::code::Language::XML;
    assert_eq!(
        painted_texts(language, before, after, 0, RenderOptions::EXTENDED),
        ["one"]
    );
    assert_eq!(
        painted_texts(language, before, after, 1, RenderOptions::EXTENDED),
        ["two"]
    );
}

/// A deleted attribute's value sits between its quotes as the value node's own text, not a child;
/// it is painted with the quotes, so the attribute reads as one deletion
/// (`xml-genymobile-scrcpy-remove-package-attribute`), together with the blank the row lost.
#[test]
fn a_deleted_attribute_value_is_painted_between_its_quotes() {
    let before = "<root>\n<s Label=\"InDualCone\">\n</s>\n</root>\n";
    let after = "<root>\n<s>\n</s>\n</root>\n";
    let painted = painted_texts(
        crate::code::Language::XML,
        before,
        after,
        0,
        RenderOptions::EXTENDED,
    );
    assert_eq!(painted, [" Label=\"InDualCone\""]);
}

/// A CSS `100%` is `integer_value` text plus a `%` unit child; an inserted declaration paints the
/// number too (`css-mastodon-mastodon-add-two-lines`).
#[test]
fn an_inserted_css_number_with_a_unit_is_painted_whole() {
    let before = "a {\n  width: 10px;\n}\n";
    let after = "a {\n  width: 10px;\n  height: 100%;\n}\n";
    let painted = painted_texts(
        crate::code::Language::CSS,
        before,
        after,
        1,
        RenderOptions::EXTENDED,
    );
    // The raw range carries the row's newline; `ranges_for_options` trims it later.
    let painted: Vec<&str> = painted.iter().map(|text| text.trim_end()).collect();
    assert_eq!(painted, ["height: 100%;"]);
}

/// `ranges`' changed spans of `text`, each as `(operation, text)`.
fn changed_spans<'t>(ranges: &[RangeMatch], text: &'t str) -> Vec<(TextOperation, &'t str)> {
    ranges
        .iter()
        .filter(|range| range.operation != TextOperation::Identical)
        .map(|range| {
            (
                range.operation.clone(),
                &text[range.source.start_column..range.source.end_column],
            )
        })
        .collect()
}

#[test]
fn a_token_diff_paints_two_far_apart_edits_apart() {
    let before = "CASE e WHEN '0' THEN '  no' WHEN '1' THEN '  yes' END";
    let after = "CASE e WHEN '0' THEN '--no---' WHEN '1' THEN '--yes--' END";
    let (before_ranges, after_ranges) = plain_text_token_diff(before, after).unwrap();
    // Whitespace replaced is a delete and an insert, not an edit of that whitespace.
    assert_eq!(
        changed_spans(&before_ranges, before),
        [(TextOperation::Delete, "  "), (TextOperation::Delete, "  ")]
    );
    assert_eq!(
        changed_spans(&after_ranges, after),
        [
            (TextOperation::Insert, "--"),
            (TextOperation::Insert, "---"),
            (TextOperation::Insert, "--"),
            (TextOperation::Insert, "--"),
        ]
    );
    assert_eq!(token_edit_count(before, after), Some(2));
}

#[test]
fn a_token_diff_updates_only_the_characters_that_differ() {
    let (before_ranges, after_ranges) =
        plain_text_token_diff("x canary.21 y", "x canary.22 y").unwrap();
    assert_eq!(
        changed_spans(&before_ranges, "x canary.21 y"),
        [(TextOperation::Update, "1")]
    );
    assert_eq!(
        changed_spans(&after_ranges, "x canary.22 y"),
        [(TextOperation::Update, "2")]
    );
}

#[test]
fn edits_count_apart_only_across_unchanged_words_and_spaces() {
    // A version bump, a renamed word and a rewritten phrase are one edit each.
    assert_eq!(token_edit_count("^3.0.2", "^4.0.0"), Some(1));
    assert_eq!(
        token_edit_count("-p next-swc-napi -p x", "-p next-napi-bindings -p x"),
        Some(1)
    );
    assert_eq!(
        token_edit_count("'Did you mean'", "'The most similar command'"),
        Some(1)
    );
    assert_eq!(token_edit_count("a b c d", "x b c y"), Some(2));
}

#[test]
fn a_class_list_is_diffed_class_by_class() {
    let before = "border-input text-primary dark:bg-input/30 flex";
    let after = "border-input dark:bg-input/30 data-checked:bg-primary flex";
    for options in [RenderOptions::MINIMAL, RenderOptions::EXTENDED] {
        let (before_ranges, after_ranges) = class_list_diff(before, after, options).unwrap();
        let changed = |ranges: &[RangeMatch], text: &'static str| {
            changed_spans(ranges, text)
                .into_iter()
                .filter(|(operation, _)| *operation != TextOperation::Move)
                .collect::<Vec<_>>()
        };
        // Never a piece of a class: `text-primary` goes whole, `data-checked:bg-primary` comes
        // whole.
        assert_eq!(
            changed(&before_ranges, before),
            [(TextOperation::Delete, "text-primary")]
        );
        assert_eq!(
            changed(&after_ranges, after),
            [(TextOperation::Insert, "data-checked:bg-primary")]
        );
    }
}

#[test]
fn a_reordered_class_moves_and_extended_also_moves_the_displaced_ones() {
    // `b` jumps over two classes: only it moved, not a swap.
    let (before, after) = ("a b c d e", "a c d b e f");
    let moved = |options| {
        let (ranges, _) = class_list_diff(before, after, options).unwrap();
        changed_spans(&ranges, before)
            .into_iter()
            .filter(|(operation, _)| *operation == TextOperation::Move)
            .map(|(_, text)| text)
            .collect::<Vec<_>>()
    };
    // Both presets show the reordered class; Extended also the kept class inside the edited
    // stretch.
    let (minimal, extended) = (
        moved(RenderOptions::MINIMAL),
        moved(RenderOptions::EXTENDED),
    );
    assert_eq!(minimal.len(), 1, "{minimal:?}");
    assert!(extended.len() > minimal.len(), "{extended:?}");
}

#[test]
fn two_swapped_classes_both_move() {
    let (before, after) = ("x bg-border shrink-0 y", "x shrink-0 bg-border y");
    for options in [RenderOptions::MINIMAL, RenderOptions::EXTENDED] {
        let (ranges, _) = class_list_diff(before, after, options).unwrap();
        let mut moved: Vec<&str> = changed_spans(&ranges, before)
            .into_iter()
            .map(|(operation, text)| {
                assert_eq!(operation, TextOperation::Move);
                text
            })
            .collect();
        moved.sort();
        assert_eq!(moved, ["bg-border", "shrink-0"]);
    }
}

/// What `side` shows highlighted under `options`, after the display filter.
fn shown_texts(
    language: crate::code::Language,
    before_src: &str,
    after_src: &str,
    side: usize,
    options: RenderOptions,
) -> Vec<String> {
    let mut before = crate::code::Code::from_string(before_src, &language);
    let mut after = crate::code::Code::from_string(after_src, &language);
    before.ensure_parsed().unwrap();
    after.ensure_parsed().unwrap();
    let diff = crate::diff::diff_code(&before, &after);
    let ast = diff.ast.expect("both sides parse");
    let node_cache = NodeCache::build(&before, &after);
    let text = TextDiff::from_with_options(&before, &after, &ast, &node_cache, options);
    let source = if side == 0 { before_src } else { after_src };
    let rows: Vec<&str> = source.split('\n').collect();
    ranges_for_options(&text.all(side), source, options)
        .iter()
        .filter(|r| r.operation != TextOperation::Identical && !r.source.is_empty())
        .filter(|r| r.source.start_row == r.source.end_row)
        .map(|r| rows[r.source.start_row][r.source.start_column..r.source.end_column].to_string())
        .collect()
}

/// `pub fn` -> `pub async fn` gains a word and a blank: `EXTENDED` paints ` async`, `MINIMAL` the
/// word alone.
#[test]
fn an_inserted_word_takes_the_blank_it_added() {
    let (before, after) = ("pub fn f() {}\n", "pub async fn f() {}\n");
    let language = crate::code::Language::Rust;
    assert_eq!(
        shown_texts(language, before, after, 1, RenderOptions::EXTENDED),
        [" async"]
    );
    assert_eq!(
        shown_texts(language, before, after, 1, RenderOptions::MINIMAL),
        ["async"]
    );
}

/// A word added inside a comment's text leads with its blank too, rather than ending on it.
#[test]
fn a_word_inserted_into_text_takes_the_blank_in_front_of_it() {
    let (before, after) = ("s = \"foo bar\"\n", "s = \"foo new bar\"\n");
    let language = crate::code::Language::Python;
    assert_eq!(
        shown_texts(language, before, after, 1, RenderOptions::EXTENDED),
        [" new"]
    );
    assert_eq!(
        shown_texts(language, before, after, 1, RenderOptions::MINIMAL),
        ["new"]
    );
}

/// A changed word keeps its blank: both sides have one there. `EXTENDED` paints the word whole.
#[test]
fn an_updated_word_in_text_leaves_its_blank_alone() {
    let (before, after) = ("s = \"foo bar\"\n", "s = \"foo baz\"\n");
    let shown = shown_texts(
        crate::code::Language::Python,
        before,
        after,
        1,
        RenderOptions::EXTENDED,
    );
    assert_eq!(shown, ["baz"]);
}

fn edit_on_row_0(start: usize, end: usize, anchor: usize, operation: TextOperation) -> RangeMatch {
    RangeMatch {
        source: text_range_on(0, start, end),
        destination: text_range_on(0, anchor, anchor),
        operation,
    }
}

fn widened(source: &str, destination: &str, mut ranges: Vec<RangeMatch>) -> Vec<TextRange> {
    super::edit_spacing::widen_over_added_spacing(
        &mut ranges,
        &SourceText::new(source),
        &SourceText::new(destination),
    );
    ranges.into_iter().map(|range| range.source).collect()
}

/// `a b c` -> `a c`: the line lost a word and a blank, so the deletion is ` b`.
#[test]
fn a_deleted_word_takes_the_blank_the_line_lost() {
    let ranges = vec![edit_on_row_0(2, 3, 1, TextOperation::Delete)];
    assert_eq!(
        widened("a b c\n", "a c\n", ranges),
        [text_range_on(0, 1, 3)]
    );
}

/// `f( b)` -> `f( )`: the blank is still there, so it stays unpainted.
#[test]
fn a_blank_the_other_side_still_has_stays_out_of_the_edit() {
    let ranges = vec![edit_on_row_0(3, 4, 2, TextOperation::Delete)];
    assert_eq!(
        widened("f( b)\n", "f( )\n", ranges),
        [text_range_on(0, 3, 4)]
    );
}

/// The rule applies only where the anchor verifiably names the same place: the same character
/// before it and after it.
#[test]
fn a_place_that_differs_on_the_other_side_is_left_alone() {
    // A different character after the edit (`c` against `d`).
    let ranges = vec![edit_on_row_0(2, 3, 1, TextOperation::Delete)];
    assert_eq!(
        widened("a b c\n", "a d\n", ranges),
        [text_range_on(0, 2, 3)]
    );
    // A different character before it (`a` against `z`).
    let ranges = vec![edit_on_row_0(2, 3, 1, TextOperation::Delete)];
    assert_eq!(
        widened("a b c\n", "z c\n", ranges),
        [text_range_on(0, 2, 3)]
    );
}

/// Indentation is not in-line spacing: a piece that starts its row keeps its range.
#[test]
fn a_piece_at_the_start_of_its_row_does_not_take_the_indentation() {
    let ranges = vec![edit_on_row_0(2, 3, 0, TextOperation::Insert)];
    assert_eq!(widened("  b\n", "\n", ranges), [text_range_on(0, 2, 3)]);
}

/// Pieces of one operation with only blanks between them are one edit, which takes the blank in
/// front of its first piece; a range before the blank keeps it.
#[test]
fn a_run_of_pieces_widens_once_and_never_over_a_range_before_it() {
    let ranges = vec![
        edit_on_row_0(2, 3, 1, TextOperation::Insert),
        edit_on_row_0(4, 5, 1, TextOperation::Insert),
    ];
    assert_eq!(
        widened("a b c d\n", "a d\n", ranges),
        [text_range_on(0, 1, 3), text_range_on(0, 4, 5)]
    );
    let before_it = RangeMatch {
        source: text_range_on(0, 0, 2),
        destination: text_range_on(0, 0, 1),
        operation: TextOperation::Update,
    };
    let ranges = vec![before_it, edit_on_row_0(2, 3, 1, TextOperation::Insert)];
    assert_eq!(
        widened("a b c\n", "a c\n", ranges)[1],
        text_range_on(0, 2, 3)
    );
}

/// A node that ends its row ends at `(row + 1, 0)`, but it is a one-row node: the `;` after
/// `o.g()` -> `new X(o.g())` slid only because of the edit beside it, also when a line inserted
/// above pushes the row down.
#[test]
fn a_token_ending_its_row_slid_by_an_edit_beside_it_is_not_moved() {
    let before = "import a.B;\nclass A {\n    void f() {\n        this.r = o.g();\n    }\n}\n";
    let after = "import a.B;\nimport a.C;\nclass A {\n    void f() {\n        this.r = new X(o.g());\n    }\n}\n";
    for side in 0..2 {
        let painted = painted_texts(
            crate::code::Language::Java,
            before,
            after,
            side,
            RenderOptions::EXTENDED,
        );
        assert!(
            !painted.iter().any(|text| text.starts_with(';')),
            "{painted:?}"
        );
    }
}

/// A call that ends its row and lands in another statement on a row pushed down still reads as
/// moved under `EXTENDED`: the two rows do not open on the same text.
#[test]
fn a_call_ending_its_row_relocated_into_another_statement_is_still_moved() {
    let before = "def f(x):\n    return g(x)\n";
    let after = "def f(x):\n    z = 1\n    y = g(x)\n";
    let painted = painted_texts(
        crate::code::Language::Python,
        before,
        after,
        0,
        RenderOptions::EXTENDED,
    );
    assert!(
        painted.iter().any(|text| text.starts_with("g(x)")),
        "{painted:?}"
    );
}

/// The narrowed middle of `a` against `b` under [`RenderOptions::whole_word_updates`]: each
/// side's text between the widened common prefix and suffix.
fn whole_parts_middle<'a>(a: &'a str, b: &'a str) -> (&'a str, &'a str) {
    let prefix = common_prefix_byte_len(a, b);
    let suffix = common_suffix_byte_len(&a[prefix..], &b[prefix..]);
    let (prefix, suffix) = widened_to_whole_parts(a, b, prefix, suffix);
    (&a[prefix..a.len() - suffix], &b[prefix..b.len() - suffix])
}

/// A changed word is painted whole, and no further than the blanks around it.
#[test]
fn whole_parts_widen_a_changed_word() {
    assert_eq!(
        whole_parts_middle("// initialise it", "// Initialise it"),
        ("initialise", "Initialise")
    );
    assert_eq!(
        whole_parts_middle("a dimentions b", "a dimensions b"),
        ("dimentions", "dimensions")
    );
    assert_eq!(
        whole_parts_middle("in multindex", "in multiindex"),
        ("multindex", "multiindex")
    );
}

/// A version's changed part is painted whole, its separators left alone; two changed parts take
/// the separator between them.
#[test]
fn whole_parts_keep_a_versions_separators() {
    assert_eq!(
        whole_parts_middle("7.0-61516", "7.0-61517"),
        ("61516", "61517")
    );
    assert_eq!(whole_parts_middle("2021.04.07", "2021.04.17"), ("07", "17"));
    assert_eq!(whole_parts_middle("1.0.2", "1.1.3"), ("0.2", "1.3"));
}

/// A part only one side has is still an insertion: nothing on the other side to widen into.
#[test]
fn whole_parts_leave_an_inserted_part_narrow() {
    assert_eq!(whole_parts_middle("1.2", "1.2.3"), ("", ".3"));
    assert_eq!(whole_parts_middle("a b", "a new b"), ("", "new "));
}

/// A date's `/` and a time's `:` go with the number on their right.
#[test]
fn whole_parts_give_a_dates_separator_to_its_right_hand_number() {
    assert_eq!(whole_parts_middle("2022/04", "2022/09"), ("/04", "/09"));
    assert_eq!(whole_parts_middle("10:07", "10:08"), (":07", ":08"));
}

/// Non-ASCII letters are part of a word, and a widened boundary never splits a character.
#[test]
fn whole_parts_take_non_ascii_letters_along() {
    assert_eq!(
        whole_parts_middle("a naïve b", "a naïf b"),
        ("naïve", "naïf")
    );
}

/// `EXTENDED` paints a comment's changed year whole.
#[test]
fn whole_word_updates_paints_a_changed_year_whole() {
    let (before, after, ast) = diff_ast(
        "// Copyright 2025 Example\nfn main() {}\n",
        "// Copyright 2026 Example\nfn main() {}\n",
    );
    let node_cache = NodeCache::build(&before, &after);
    let updates: Vec<_> = ranges(
        &before,
        &after,
        &ast,
        &node_cache,
        true,
        RenderOptions::EXTENDED,
    )
    .into_iter()
    .filter(|r| r.operation == TextOperation::Update)
    .collect();
    assert_eq!(updates.len(), 1, "expected one Update, got {updates:?}");
    assert_eq!(
        updates[0].source.end_column - updates[0].source.start_column,
        4,
        "the whole year: {:?}",
        updates[0]
    );
}

/// The ranges a reader sees on `side` under `options`: [`painted_texts`] after the display filter.
fn displayed_texts(
    language: crate::code::Language,
    before_src: &str,
    after_src: &str,
    side: usize,
    options: RenderOptions,
) -> Vec<String> {
    let mut before = crate::code::Code::from_string(before_src, &language);
    let mut after = crate::code::Code::from_string(after_src, &language);
    before.ensure_parsed().unwrap();
    after.ensure_parsed().unwrap();
    let ast = crate::diff::diff_code(&before, &after)
        .ast
        .expect("both sides parse");
    let node_cache = NodeCache::build(&before, &after);
    let text = TextDiff::from_with_options(&before, &after, &ast, &node_cache, options);
    let source = if side == 0 { before_src } else { after_src };
    let rows: Vec<&str> = source.split('\n').collect();
    ranges_for_options(&text.all(side), source, options)
        .iter()
        .filter(|r| r.operation != TextOperation::Identical)
        .map(|r| {
            let s = &r.source;
            assert_eq!(s.start_row, s.end_row, "one-row ranges only here: {r:?}");
            rows[s.start_row][s.start_column..s.end_column].to_string()
        })
        .collect()
}

/// A deleted list item inside one changed value slides onto whole parts, ending at its separator,
/// rather than being widened into an `Update` of two items
/// (`xml-mozilla-firefox-firefox-update-value`).
#[test]
fn whole_parts_slide_a_deleted_item_onto_its_separator() {
    assert_eq!(
        whole_parts_middle("a,@x/ic_b,@x/ic_c", "a,@x/ic_c"),
        ("@x/ic_b,", "")
    );
    assert_eq!(whole_parts_middle("a b", "a new b"), ("", "new "));
}

/// An XML attribute value that changed entirely paints only the text between its quotes, and
/// under `EXTENDED` a changed hash is one part, its shared last digit included
/// (`xml-gpuopen-drivers-amdvlk-version-update`).
#[test]
fn a_rewritten_attribute_value_leaves_its_quotes_alone() {
    let before = "<p revision=\"12cbda84\"/>\n<p revision=\"dae7a686\"/>\n";
    let after = "<p revision=\"3a283516\"/>\n<p revision=\"6173e2a6\"/>\n";
    for (preset, last) in [
        (RenderOptions::MINIMAL, "6173e2a"),
        (RenderOptions::EXTENDED, "6173e2a6"),
    ] {
        assert_eq!(
            displayed_texts(crate::code::Language::XML, before, after, 1, preset),
            vec!["3a283516", last],
        );
    }
}

/// Under `MINIMAL` a moved multi-row block paints its rows without their indentation, and keeps
/// a closing-brace row whose opening brace moved with it (`java-hunterhacker-jdom-move-a-block`).
#[test]
fn minimal_paints_a_moved_blocks_rows_without_their_indentation() {
    let source = "    for (x) {\n        y();\n    }\n";
    let range = RangeMatch {
        source: TextRange::new(0, 4, 2, 5),
        destination: TextRange::new(7, 4, 9, 5),
        operation: TextOperation::Move,
    };
    let texts: Vec<String> =
        ranges_for_options(std::slice::from_ref(&range), source, RenderOptions::MINIMAL)
            .iter()
            .map(|r| {
                let row = source.split('\n').nth(r.source.start_row).unwrap();
                row[r.source.start_column..r.source.end_column].to_string()
            })
            .collect();
    assert_eq!(texts, vec!["for (x) {", "y();", "}"]);
}

/// A moved run whose last row is only a `}` closing a block opened outside the move drops that
/// row under `MINIMAL`, as a single-row moved `}` drops (`java-defects4j-closure-44-codeconsumer`).
#[test]
fn minimal_drops_a_moved_runs_unpaired_closing_brace_row() {
    let source = "      // note\n    }\n";
    let range = RangeMatch {
        source: TextRange::new(0, 6, 1, 5),
        destination: TextRange::new(7, 6, 8, 5),
        operation: TextOperation::Move,
    };
    let rows: Vec<usize> =
        ranges_for_options(std::slice::from_ref(&range), source, RenderOptions::MINIMAL)
            .iter()
            .map(|r| r.source.start_row)
            .collect();
    assert_eq!(rows, vec![0]);
}

/// A kept token rewrapped onto a row of its own paints that row's indentation `Insert` under
/// `EXTENDED` and nothing under `MINIMAL`; the joined side paints nothing
/// (`rust-weggli-rs-weggli-move-import-around-and-formatting-change`).
#[test]
fn a_new_line_breaks_indentation_is_painted_inserted_under_extended() {
    let before = "fn f() {\n    let p = tl.get_or(x).borrow();\n}\n";
    let after = "fn f() {\n    let p = tl\n        .get_or(x)\n        .borrow();\n}\n";
    let language = crate::code::Language::Rust;
    assert_eq!(
        displayed_texts(language, before, after, 1, RenderOptions::EXTENDED),
        vec!["        ", "        "]
    );
    assert!(displayed_texts(language, before, after, 1, RenderOptions::MINIMAL).is_empty());
    assert!(displayed_texts(language, after, before, 1, RenderOptions::EXTENDED).is_empty());
}

/// The text ranges of one row under `options`, as `(start, end, operation)` without the unchanged.
fn painted_row(
    before: &str,
    after: &str,
    language: crate::code::Language,
    options: RenderOptions,
) -> [Vec<(usize, usize, TextOperation)>; 2] {
    let before = Code::from_string(before, &language);
    let after = Code::from_string(after, &language);
    let ast = crate::diff::diff_code(&before, &after);
    let node_cache = crate::diff::NodeCache::build(&before, &after);
    let diff = TextDiff::from_with_options(
        &before,
        &after,
        ast.ast.as_ref().unwrap(),
        &node_cache,
        options,
    );
    [(0, &before), (1, &after)].map(|(side, code)| {
        ranges_for_options(&diff.all(side), &code.contents, options)
            .into_iter()
            .filter(|range| range.operation != TextOperation::Identical && !range.source.is_empty())
            .map(|range| {
                (
                    range.source.start_column,
                    range.source.end_column,
                    range.operation,
                )
            })
            .collect()
    })
}

/// Vim's `no` is a node of its own around the kept option, but one word on screen: `Extended`
/// paints `expandtab` -> `noexpandtab` as the word changed, `Minimal` the `no` it gained
/// (`settings-example-vim`).
#[test]
fn a_piece_glued_onto_a_kept_word_reads_as_the_word_changed() {
    let (before, after) = ("set ts=4 expandtab\n", "set ts=2 noexpandtab\n");
    let vim = crate::code::Language::Vimscript;
    let [b, a] = painted_row(before, after, vim, RenderOptions::EXTENDED);
    assert!(b.contains(&(9, 18, TextOperation::Update)), "{b:?}");
    assert!(a.contains(&(9, 20, TextOperation::Update)), "{a:?}");
    assert!(
        !a.iter().any(|range| range.2 == TextOperation::Insert),
        "{a:?}"
    );

    let [_, a] = painted_row(before, after, vim, RenderOptions::MINIMAL);
    assert!(a.contains(&(9, 11, TextOperation::Insert)), "{a:?}");
}

/// A word added with a blank between is a word of its own, still inserted.
#[test]
fn a_word_added_beside_a_kept_one_stays_inserted() {
    let [_, a] = painted_row(
        "fn f() { let x = 1; }\n",
        "fn f() { let mut x = 1; }\n",
        crate::code::Language::Rust,
        RenderOptions::EXTENDED,
    );
    assert!(
        a.iter().any(|range| range.2 == TextOperation::Insert),
        "{a:?}"
    );
}

/// Every painted range of both sides under `options`, as `(row, start, end, operation)`.
fn painted_rows(
    before: &str,
    after: &str,
    language: crate::code::Language,
    options: RenderOptions,
) -> [Vec<(usize, usize, usize, TextOperation)>; 2] {
    let before = Code::from_string(before, &language);
    let after = Code::from_string(after, &language);
    let ast = crate::diff::diff_code(&before, &after);
    let node_cache = crate::diff::NodeCache::build(&before, &after);
    let diff = TextDiff::from_with_options(
        &before,
        &after,
        ast.ast.as_ref().unwrap(),
        &node_cache,
        options,
    );
    [(0, &before), (1, &after)].map(|(side, code)| {
        ranges_for_options(&diff.all(side), &code.contents, options)
            .into_iter()
            .filter(|range| range.operation != TextOperation::Identical && !range.source.is_empty())
            .map(|range| {
                let s = range.source;
                assert_eq!(s.start_row, s.end_row, "one row each here");
                (s.start_row, s.start_column, s.end_column, range.operation)
            })
            .collect()
    })
}

/// The summary of the diff of `before` and `after` in `language`, built under `EXTENDED`.
fn summary_of(before: &str, after: &str, language: crate::code::Language) -> Option<DiffSummary> {
    let before = Code::from_string(before, &language);
    let after = Code::from_string(after, &language);
    let ast = crate::diff::diff_code(&before, &after);
    let node_cache = crate::diff::NodeCache::build(&before, &after);
    let diff = TextDiff::from_with_options(
        &before,
        &after,
        ast.ast.as_ref().unwrap(),
        &node_cache,
        RenderOptions::EXTENDED,
    );
    summarize_diff(
        &before.contents,
        &after.contents,
        &diff.all(0),
        &diff.all(1),
    )
}

const ISSUE_147_BEFORE: &str = "def notify(active, send):\n    if active:\n        send('start')\n        send('done')\n    return None\n";
const ISSUE_147_AFTER: &str = "def notify(active, send):\n    if active:\n        send('start')\n    send('done')\n    return None\n";

/// Issue #147: `send('done')` dedented out of the `if` runs whatever `active` is. Every preset
/// paints the four columns of indentation it lost, and the change is not "whitespace only".
#[test]
fn a_python_dedent_out_of_a_block_is_painted_by_every_preset() {
    for options in [RenderOptions::MINIMAL, RenderOptions::EXTENDED] {
        let [b, a] = painted_rows(
            ISSUE_147_BEFORE,
            ISSUE_147_AFTER,
            crate::code::Language::Python,
            options,
        );
        assert_eq!(b, vec![(3, 0, 4, TextOperation::Delete)], "{options:?}");
        assert!(a.is_empty(), "{a:?}");
    }
    assert_ne!(
        summary_of(
            ISSUE_147_BEFORE,
            ISSUE_147_AFTER,
            crate::code::Language::Python
        ),
        Some(DiffSummary::WhitespaceOnly)
    );
}

/// The other way round: a line indented into a block gains its four columns `Insert`.
#[test]
fn a_python_line_indented_into_a_block_is_painted_by_minimal() {
    let [b, a] = painted_rows(
        ISSUE_147_AFTER,
        ISSUE_147_BEFORE,
        crate::code::Language::Python,
        RenderOptions::MINIMAL,
    );
    assert!(b.is_empty(), "{b:?}");
    assert_eq!(a, vec![(3, 0, 4, TextOperation::Insert)]);
}

/// A new `if` wrapping kept lines: the opener paints its own indentation with it, the wrapped
/// lines the four columns they gained (`settings-example-python`).
#[test]
fn a_new_python_block_opener_paints_its_indentation_under_minimal() {
    let before = "def f(xs):\n    for x in xs:\n        print(x)\n";
    let after = "def f(xs):\n    if xs:\n        for x in xs:\n            print(x)\n";
    let [_, a] = painted_rows(
        before,
        after,
        crate::code::Language::Python,
        RenderOptions::MINIMAL,
    );
    assert!(a.contains(&(1, 0, 4, TextOperation::Insert)), "{a:?}");
    assert!(a.contains(&(2, 0, 4, TextOperation::Insert)), "{a:?}");
    assert!(a.contains(&(3, 0, 4, TextOperation::Insert)), "{a:?}");
}

/// A whole file re-indented keeps every block: whitespace only, nothing painted under `Minimal`.
#[test]
fn a_python_file_reindented_whole_stays_whitespace_only() {
    let before = "def f(x):\n  if x:\n    return 1\n  return 2\n";
    let after = "def f(x):\n    if x:\n        return 1\n    return 2\n";
    let [b, a] = painted_rows(
        before,
        after,
        crate::code::Language::Python,
        RenderOptions::MINIMAL,
    );
    assert!(b.is_empty() && a.is_empty(), "{b:?} {a:?}");
    assert_eq!(
        summary_of(before, after, crate::code::Language::Python),
        Some(DiffSummary::WhitespaceOnly)
    );
}

/// A continuation line inside brackets is not syntax, however its indentation changes.
#[test]
fn a_python_continuation_line_is_not_painted_under_minimal() {
    let before = "x = f(\n    1,\n)\n";
    let after = "x = f(\n        1,\n)\n";
    let [b, a] = painted_rows(
        before,
        after,
        crate::code::Language::Python,
        RenderOptions::MINIMAL,
    );
    assert!(b.is_empty() && a.is_empty(), "{b:?} {a:?}");
}

/// YAML: a key moved under a new mapping changes what it configures.
#[test]
fn a_yaml_key_moved_under_a_new_mapping_is_painted_under_minimal() {
    let before = "strategy:\n  os: linux\n";
    let after = "strategy:\n  matrix:\n    os: linux\n";
    let [_, a] = painted_rows(
        before,
        after,
        crate::code::Language::YAML,
        RenderOptions::MINIMAL,
    );
    assert!(a.contains(&(2, 0, 2, TextOperation::Insert)), "{a:?}");
    assert!(a.contains(&(1, 0, 2, TextOperation::Insert)), "{a:?}");
}

/// Elsewhere indentation stays `Extended`'s: a Rust block dedented paints nothing under `Minimal`.
#[test]
fn a_rust_dedent_is_not_painted_under_minimal() {
    let before = "fn f(a: bool) {\n    if a {\n        g();\n    }\n}\n";
    let after = "fn f(a: bool) {\n    if a {\n    }\n    g();\n}\n";
    let [b, _] = painted_rows(
        before,
        after,
        crate::code::Language::Rust,
        RenderOptions::MINIMAL,
    );
    assert!(!b.iter().any(|range| range.1 == 0), "{b:?}");
}
