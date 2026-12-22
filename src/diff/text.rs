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

use rustc_hash::FxHashMap as HashMap;

use tree_sitter::{Node, Point, Range};

use crate::{
    code::{Code, metadata::compute_row_byte_lengths},
    diff::{
        ASTDiff, ASTMappingOperation, ASTMappingReason, NodeCache, nodes,
        text_range::{SourceText, TextRange},
    },
};

mod edit_spacing;
mod glued_words;
mod new_line_breaks;
mod plain_text_diff;
mod reindented_moves;
mod render_options;
mod summary;
pub(crate) mod syntax_indentation;
pub(crate) mod trailing_whitespace;

pub use plain_text_diff::{
    LineDiffCore, WholeFileClass, class_list_diff, line_diff_core, line_match_count,
    plain_text_line_diff, plain_text_line_diff_with_options, plain_text_token_diff,
    text_layer_diff, text_layer_diff_with_options, token_edit_count, whole_file_text_class,
};
pub use render_options::{
    OPTION_INFO, OptionInfo, RangeMatch, RenderOptions, TextOperation, is_structural_only,
    ranges_for_options, ranges_for_options_pair,
};
pub use summary::{
    ChangeCounts, DiffSummary, change_counts, is_comment_only_diff, line_operations,
    summarize_diff, summarize_diff_with_comment_check,
};

use summary::whitespace_stripped_equal;

/// The painted ranges of an [`ASTDiff`], one list per side, as a text editor would show them.
///
/// Whitespace is ignored except where it changes the parsed AST (e.g. inside a string constant).
#[derive(Debug, Clone, Default)]
pub struct TextDiff {
    before_ranges: Vec<RangeMatch>,
    after_ranges: Vec<RangeMatch>,
}

/// The text of `node` not covered by any *direct* child, concatenated: a `line_comment`'s words
/// after its `//` child, or a container's whitespace and punctuation between children.
///
/// Comparing this, not the whole text, separates "this node's own content changed" (a comment)
/// from "something inside this container changed" without per-language node-kind rules.
pub(crate) fn own_content(node: Node, source: &[u8]) -> String {
    let mut gap_bytes: Vec<u8> = Vec::new();
    let mut pos = node.start_byte();
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.start_byte() > pos {
            gap_bytes.extend_from_slice(&source[pos..child.start_byte()]);
        }
        pos = pos.max(child.end_byte());
    }
    if node.end_byte() > pos {
        gap_bytes.extend_from_slice(&source[pos..node.end_byte()]);
    }
    String::from_utf8_lossy(&gap_bytes).into_owned()
}

/// The start point and byte range of `node`'s own content when it is one contiguous gap; `None`
/// when it is split across several gaps (or there is none), since a sub-node range can only be
/// placed on one span.
fn own_content_span(node: Node) -> Option<(Point, usize, usize)> {
    let mut pos = node.start_byte();
    let mut gap_start_point = node.start_position();
    let mut gap: Option<(Point, usize, usize)> = None;
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.start_byte() > pos {
            if gap.is_some() {
                return None;
            }
            gap = Some((gap_start_point, pos, child.start_byte()));
        }
        pos = pos.max(child.end_byte());
        gap_start_point = child.end_position();
    }
    if node.end_byte() > pos {
        if gap.is_some() {
            return None;
        }
        gap = Some((gap_start_point, pos, node.end_byte()));
    }
    gap
}

/// One stretch of a node's own text, `from..to` in its file, starting at `start`.
#[derive(Debug, Clone, Copy)]
struct Gap {
    from: usize,
    to: usize,
    start: Point,
}

/// `node`'s gaps in byte order, empty ones included, each with the ids of the children either
/// side of it (`None` at the node's edges): `gap₀ child₀ gap₁ … childₙ gapₙ₊₁`. The ids are what
/// [`pair_gaps`] lines the two sides up by.
fn gaps_between_children(node: Node) -> Vec<(Option<usize>, Gap, Option<usize>)> {
    let mut gaps = Vec::new();
    let mut pos = node.start_byte();
    let mut start = node.start_position();
    let mut left = None;
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        let to = child.start_byte().max(pos);
        gaps.push((
            left,
            Gap {
                from: pos,
                to,
                start,
            },
            Some(child.id()),
        ));
        pos = pos.max(child.end_byte());
        start = child.end_position();
        left = Some(child.id());
    }
    let to = node.end_byte().max(pos);
    gaps.push((
        left,
        Gap {
            from: pos,
            to,
            start,
        },
        None,
    ));
    gaps
}

/// `gap` without its leading and trailing whitespace, or `None` if that is all it holds.
fn trimmed_gap(gap: Gap, source: &str) -> Option<Gap> {
    let text = &source[gap.from..gap.to];
    let leading = text.len() - text.trim_start().len();
    let core = text.trim();
    if core.is_empty() {
        return None;
    }
    Some(Gap {
        from: gap.from + leading,
        to: gap.from + leading + core.len(),
        start: point_at_byte_offset(text, gap.start, leading),
    })
}

/// Each gap of `node` whose text differs beyond whitespace from the counterpart's gap between the
/// same matched children, in byte order: the pairs [`NodeChange::GapsChanged`] narrows. A gap is
/// bounded by its two neighbouring children, or the node's edges; it pairs with the counterpart's
/// gap bounded by those children's partners, so only where both neighbours are matched to
/// neighbouring children of `other` (or are the same edge). A gap beside an inserted or deleted
/// child has no counterpart and is left to that child, as
/// `vimscript-neovim-neovim-add-one-dict-entry`'s `\` continuations are.
fn pair_gaps(
    node: Node,
    other: Node,
    diff: &ASTDiff,
    own_text: &str,
    other_text: &str,
) -> Vec<(Gap, Gap)> {
    let partner = |id: Option<usize>| -> Option<Option<usize>> {
        match id {
            None => Some(None),
            Some(id) => diff
                .mapping_for_node(&id)
                .map(|(mapped, _)| mapped)
                .filter(|&mapped| mapped != 0)
                .map(Some),
        }
    };
    let other_gaps = gaps_between_children(other);
    gaps_between_children(node)
        .into_iter()
        .filter_map(|(left, gap, right)| {
            let (left, right) = (partner(left)?, partner(right)?);
            let (_, other_gap, _) = other_gaps
                .iter()
                .find(|(l, _, r)| *l == left && *r == right)?;
            let changed = !whitespace_stripped_equal(
                &own_text[gap.from..gap.to],
                &other_text[other_gap.from..other_gap.to],
            );
            changed.then_some((gap, *other_gap))
        })
        .collect()
}

/// Byte length of the longest common prefix of `a` and `b`, compared by character, so the result
/// is a char boundary in *both* strings.
fn common_prefix_byte_len(a: &str, b: &str) -> usize {
    let mut len = 0;
    let mut a_chars = a.char_indices();
    let mut b_chars = b.chars();
    loop {
        match (a_chars.next(), b_chars.next()) {
            (Some((i, ca)), Some(cb)) if ca == cb => len = i + ca.len_utf8(),
            _ => break,
        }
    }
    len
}

/// [`common_prefix_byte_len`] from the end. Callers pass strings already trimmed of their common
/// prefix, so the two never overlap.
fn common_suffix_byte_len(a: &str, b: &str) -> usize {
    let mut len = 0;
    let mut a_chars = a.chars().rev();
    let mut b_chars = b.chars().rev();
    loop {
        match (a_chars.next(), b_chars.next()) {
            (Some(ca), Some(cb)) if ca == cb => len += ca.len_utf8(),
            _ => break,
        }
    }
    len
}

/// The point `offset` bytes into `text`, which starts at `start`. Columns are bytes, tree-sitter's
/// convention. `offset` must be a char boundary of `text`.
fn point_at_byte_offset(text: &str, start: Point, offset: usize) -> Point {
    let mut row = start.row;
    let mut column = start.column;
    for &b in &text.as_bytes()[..offset] {
        if b == b'\n' {
            row += 1;
            column = 0;
        } else {
            column += 1;
        }
    }
    Point { row, column }
}

/// A `TextRange` for a span that is not a node's own range (e.g. the changed middle of a string).
/// The byte fields are left 0 because `TextRange::from_treesitter_range` reads only the points.
fn text_range_from_points(start: Point, end: Point, columns_per_row: &[usize]) -> TextRange {
    let ts_range = Range {
        start_byte: 0,
        end_byte: 0,
        start_point: start,
        end_point: end,
    };
    TextRange::from_treesitter_range(ts_range, columns_per_row)
}

/// One side's text, where it starts in its file, and that file's row lengths. Bundled only to keep
/// `intra_node_update_ranges` under clippy's argument-count limit.
struct TextSpan<'a> {
    text: &'a str,
    start: Point,
    columns: &'a [usize],
}

/// Whether a node's own text is content a reader reads (a literal or comment) rather than a name
/// or grammar glue. Content is never a renamed name ([`is_renamed_name`]): `Fetch` becoming
/// `FetchAll` in a docstring is an insertion even though both read like identifiers.
fn is_content_node(kind: &str) -> bool {
    // Not folded into `nodes::is_literal_kind`: that list also drives the APTED rename cost and
    // `code::hash`, and widening it for a rendering choice would change matching too. Python's
    // docstring is `string` and HTML's content is `raw_text`, hence the substring tests.
    nodes::is_literal_kind(kind)
        || nodes::is_comment(kind)
        || kind.contains("string")
        || kind.contains("comment")
        || kind.contains("raw_text")
}

/// The tokens a painting always marks whole, under both presets. Shared with the ground-truth
/// invariant `tokens_are_painted_whole` so the two cannot disagree.
///
/// A list rather than a character class so what counts as one symbol is written down. `.=` is `=`
/// grown at its front; `true`/`false` and `private`/`protected` share letters no reader sees as
/// surviving.
pub(crate) const WHOLE_TOKENS: &[&str] = &[
    "<",
    ">",
    "=",
    "==",
    "===",
    "!=",
    "!==",
    "<=",
    ">=",
    "+",
    "-",
    "++",
    "--",
    "+=",
    "-=",
    "*=",
    ">>",
    "<<",
    "/>",
    ".=",
    "true",
    "false",
    "private",
    "protected",
];

/// Whether a changed node of `kind` reading `a` and `b` is a renamed identifier, the shape
/// [`RenderOptions::whole_identifier_updates`] paints whole. Content nodes keep their word-level
/// reading, and so does HTML's `text` node: `office` there is prose without spaces.
fn is_renamed_identifier(kind: &str, a: &str, b: &str) -> bool {
    let identifier = |text: &str| {
        let mut chars = text.chars();
        chars
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '_' || c == '$')
            && chars.all(|c| c.is_alphanumeric() || c == '_' || c == '$')
    };
    !is_content_node(kind) && kind != "text" && identifier(a) && identifier(b)
}

/// Whether a changed node of `kind` reading `a` and `b` is a renamed name: a renamed identifier
/// ([`is_renamed_identifier`]) or a changed operator, both sides nothing but punctuation (`%%` ->
/// `%`). [`intra_node_update_ranges`] keeps its changed middle an `Update` even when one side of it
/// is empty, unless that middle is whole words of an identifier (`tee_options` gaining `tee_`).
fn is_renamed_name(kind: &str, a: &str, b: &str) -> bool {
    let operator = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_punctuation());
    is_renamed_identifier(kind, a, b)
        || (!is_content_node(kind) && kind != "text" && operator(a) && operator(b))
}

/// [`is_renamed_name`], but a CSS keyword value is a value, not a name, unless words are painted
/// whole: under `Minimal` `bold` -> `bolder` adds `er`, under `Extended` the word is replaced
/// (`settings-example-css`).
fn renamed_name(options: RenderOptions, kind: &str, a: &str, b: &str) -> bool {
    (kind != "plain_value" || options.whole_word_updates) && is_renamed_name(kind, a, b)
}

/// Whether an affix split of `a` against `b` would cut through one of [`WHOLE_TOKENS`]: `<=` to
/// `<` is a different comparison, not a kept `<`.
fn splits_a_whole_token(a: &str, b: &str) -> bool {
    [a, b]
        .iter()
        .any(|text| text.len() > 1 && WHOLE_TOKENS.contains(text))
}

/// How far an updated node of `kind` reading `source_text` and `destination_text` is narrowed:
/// whole under [`RenderOptions::whole_pair_updates`], for a [`WHOLE_TOKENS`] operator and,
/// under [`RenderOptions::whole_identifier_updates`], for a renamed identifier; to whole parts
/// under [`RenderOptions::whole_word_updates`] for content and numbers; to the differing
/// characters otherwise.
/// The kind [`narrowing`] reads for a YAML mapping's key ([`is_mapping_key`]), which the grammar
/// gives the kind of any scalar.
const MAPPING_KEY: &str = "mapping_key";

/// Whether `node` is the scalar a YAML mapping pair's key holds: `node` in `node: [16, 18, 20]`,
/// one name like a CSS property's (`node` -> `node-version`, `settings-example-yaml`).
fn is_mapping_key(node: Node) -> bool {
    let mut current = node;
    while let Some(parent) = current.parent() {
        match parent.kind() {
            "flow_node" | "plain_scalar" | "double_quote_scalar" | "single_quote_scalar" => {
                current = parent;
            }
            "block_mapping_pair" | "flow_pair" => {
                return parent
                    .child_by_field_name("key")
                    .is_some_and(|key| key.id() == current.id());
            }
            _ => return false,
        }
    }
    false
}

fn narrowing(
    options: RenderOptions,
    kind: &str,
    source_text: &str,
    destination_text: &str,
) -> Narrowing {
    if options.whole_pair_updates
        || splits_a_whole_token(source_text, destination_text)
        || (options.whole_identifier_updates
            && (is_renamed_identifier(kind, source_text, destination_text)
                // A CSS property is one name, hyphens and all (`background` ->
                // `background-image`, `settings-example-css`), but for a vendor prefix added or
                // dropped (`-webkit-transform` -> `transform`,
                // `css-wordpress-wordpress-remove-webkit-prefix`).
                || ((kind == "property_name" || kind == MAPPING_KEY)
                    && source_text.starts_with('-') == destination_text.starts_with('-'))))
    {
        Narrowing::Whole
    } else if options.whole_word_updates
        // Lowercased: XML's comment node is `Comment`. An XML attribute value is a quoted
        // value like a string's, though its kind does not say so.
        && (is_content_node(&kind.to_ascii_lowercase())
            || kind == "AttValue"
            || is_number(source_text)
            || is_number(destination_text))
    {
        Narrowing::Parts
    } else {
        Narrowing::Characters {
            digits_whole: options.whole_word_updates,
        }
    }
}

/// How far to slide an inserted or deleted middle `start..end` of `text` left so that neither of
/// its edges cuts through a part, or `None` when no slide does. The other side has nothing there,
/// so every slide is the same edit read another way, as in
/// [`edit_spacing::slide_to_leading_spacing`]: `a,@x/ic_b,@x/ic_c` losing an item reads
/// `@x/ic_b,`, not `b,@x/ic_`, which [`widened_to_whole_parts`] would otherwise grow into an
/// `Update` of two items. Among the slides that cut no part, the first whose middle starts or ends
/// at a list separator wins, as the paintings delimit an item; else the shortest. A middle that
/// spans rows is left alone: whole inserted rows are placed by their line breaks, not by parts.
fn slide_to_whole_parts(text: &[u8], start: usize, end: usize) -> Option<usize> {
    if text[start..end].contains(&b'\n') {
        return None;
    }
    let part_at = |at: usize| text.get(at).copied().is_some_and(is_part_byte);
    let boundary = |at: usize| at == 0 || !(part_at(at - 1) && part_at(at));
    let separator = |byte: u8| matches!(byte, b',' | b';');
    let mut first = None;
    let mut slid = 0;
    loop {
        let (from, to) = (start - slid, end - slid);
        if boundary(from) && boundary(to) {
            if separator(text[from]) || separator(text[to - 1]) {
                return Some(slid);
            }
            first.get_or_insert(slid);
        }
        if from == 0 || text[from - 1] != text[to - 1] {
            return first;
        }
        slid += 1;
    }
}

/// How far to slide a one-sided middle `start..end` of the identifier `text` left so both its
/// edges fall on word boundaries ([`is_word_boundary`]), or `None` when no slide does. Every slide
/// is the same edit read another way: `Decision` -> `DownloadSpecDecision` first reads as
/// `ownloadSpecD` inserted, and one slide left makes it `DownloadSpec`.
fn slide_to_whole_words(text: &str, start: usize, end: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    if start >= end || !bytes.iter().all(|&byte| is_part_byte(byte) || byte == b'$') {
        return None;
    }
    let mut slid = 0;
    loop {
        let (from, to) = (start - slid, end - slid);
        if is_word_boundary(bytes, from) && is_word_boundary(bytes, to) {
            return Some(slid);
        }
        if from == 0 || bytes[from - 1] != bytes[to - 1] {
            return None;
        }
        slid += 1;
    }
}

/// Whether a word of an identifier starts or ends at `at`: the text's edges, either side of a `_`,
/// and a camel-case step (`fooBar` before `B`, `HTTPServer` before `S`).
fn is_word_boundary(bytes: &[u8], at: usize) -> bool {
    if at == 0 || at >= bytes.len() {
        return true;
    }
    let (left, right) = (bytes[at - 1], bytes[at]);
    left == b'_'
        || right == b'_'
        || ((left.is_ascii_lowercase() || left.is_ascii_digit()) && right.is_ascii_uppercase())
        || (left.is_ascii_uppercase()
            && right.is_ascii_uppercase()
            && bytes.get(at + 1).is_some_and(u8::is_ascii_lowercase))
}

/// The common prefix and suffix of a name replaced by another (both middles non-empty), or none
/// when the two share letters but no word ([`is_word_boundary`], or a digit or punctuation step):
/// `largest` -> `biggest` shares `gest`, `first` -> `front` an `f` and a `t`, and the `Minimal`
/// paintings mark each name whole (as `const` -> `let` and `val` -> `var`). A shared word keeps
/// the letters around it too (`minMiddleIndex` -> `maxMiddleIndex` paints `in` and `ax`), and so
/// does one word respelled. A name that only gained or lost letters (one middle empty) is left to
/// [`slide_to_whole_words`].
///
/// Some renames keep one shared letter - `pos` -> `pt` and `PermanentFailure` -> `NonRetryable` -
/// where the settings examples' `pack` -> `person_new` and `title` -> `name` do not.
fn word_aligned_rename_affixes(
    a: &str,
    b: &str,
    prefix_len: usize,
    suffix_len: usize,
) -> (usize, usize) {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if prefix_len + suffix_len >= a.len().min(b.len()) {
        return (prefix_len, suffix_len);
    }
    // One word respelled keeps its letters: a stem of three or more (`childs` -> `children`,
    // `recieve` -> `receive`) or a change of case alone (`Imaging` -> `imaging`).
    // So does a name that gained or lost a word and the case of the next (`chromosomes` ->
    // `getChromosomes`).
    let same = |(x, y): (&u8, &u8)| x.eq_ignore_ascii_case(y);
    let stem = a.iter().zip(b).take_while(|&pair| same(pair)).count();
    let tail = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|&pair| same(pair))
        .count();
    if stem >= 3 || stem + tail >= a.len().min(b.len()) {
        return (prefix_len, suffix_len);
    }
    let boundary = |text: &[u8], at: usize| {
        is_word_boundary(text, at)
            || text[at - 1].is_ascii_digit() != text[at].is_ascii_digit()
            || !is_part_byte(text[at - 1])
            || !is_part_byte(text[at])
    };
    let (mut word_prefix, mut word_suffix) = (prefix_len, suffix_len);
    while word_prefix > 0 && !(boundary(a, word_prefix) && boundary(b, word_prefix)) {
        word_prefix -= 1;
    }
    while word_suffix > 0
        && !(boundary(a, a.len() - word_suffix) && boundary(b, b.len() - word_suffix))
    {
        word_suffix -= 1;
    }
    // Names that still share a whole word keep their letters around it too: `minMiddleIndex` ->
    // `maxMiddleIndex` paints `in` and `ax`.
    if word_prefix > 0 || word_suffix > 0 {
        (prefix_len, suffix_len)
    } else {
        (0, 0)
    }
}

/// The common prefix and suffix of a text whose one replaced stretch sits inside words, widened to
/// those words when they share only letters ([`word_aligned_rename_affixes`]): `square units` ->
/// `square metres` replaces the word `units` whole rather than keeping its `s`, as every
/// settings example's painting marks it. A stretch on word edges, or words sharing a stem or a
/// word part, keeps its narrow reading.
/// The run of digits holding a changed middle of digits, widened whole when the two sides' runs
/// differ in length: `1.25rem` -> `1.5rem` replaces `25` with `5` rather than deleting the `2`,
/// and `0.15` -> `0.2` replaces `15` (`settings-example-css`). Runs of one length keep their
/// shared digits (`100` -> `120` replaces the `0`, `settings-example-sql`), and zeros added or
/// removed alone stay inserted or deleted (`0.01` -> `0.1`, `"\\0"` -> `"\\000"`). `None` when
/// the middle is not all digits, or the runs are one length.
///
/// With `digits_whole` ([`RenderOptions::whole_word_updates`]) runs of one length are widened too:
/// `'2024-01-01'` -> `'2025-01-01'` replaces the year (`settings-example-sql`, `Extended`), while
/// `Minimal` paintings keep the shared digits, a copyright year's `202` among them.
fn resized_number(
    x: &[u8],
    y: &[u8],
    prefix_len: usize,
    suffix_len: usize,
    digits_whole: bool,
) -> Option<(usize, usize)> {
    if prefix_len + suffix_len > x.len().min(y.len()) {
        return None;
    }
    let (x_middle, y_middle) = (
        &x[prefix_len..x.len() - suffix_len],
        &y[prefix_len..y.len() - suffix_len],
    );
    if x_middle.is_empty() && y_middle.is_empty()
        || !x_middle.iter().chain(y_middle).all(u8::is_ascii_digit)
        || x_middle.iter().chain(y_middle).all(|&digit| digit == b'0')
    {
        return None;
    }
    let mut start = prefix_len;
    while start > 0 && x[start - 1].is_ascii_digit() {
        start -= 1;
    }
    let mut tail = suffix_len;
    while tail > 0 && x[x.len() - tail].is_ascii_digit() {
        tail -= 1;
    }
    let (x_run, y_run) = (x.len() - start - tail, y.len() - start - tail);
    (x_run > 0 && y_run > 0 && (x_run != y_run || digits_whole)).then_some((start, tail))
}

pub(super) fn whole_replaced_words(
    a: &str,
    b: &str,
    prefix_len: usize,
    suffix_len: usize,
    digits_whole: bool,
) -> (usize, usize) {
    let (x, y) = (a.as_bytes(), b.as_bytes());
    if let Some(widened) = resized_number(x, y, prefix_len, suffix_len, digits_whole) {
        return widened;
    }
    if prefix_len + suffix_len >= x.len().min(y.len()) {
        return (prefix_len, suffix_len);
    }
    let word = |byte: u8| byte.is_ascii_alphabetic();
    // Under `Extended` a kept end inside a word on either side goes with the word: `today` ->
    // `all day` replaces `today` whole (`settings-example-vue`).
    let either = digits_whole;
    // A digit beside the kept end is no word boundary: a hash's letters stay kept.
    let joins = |a: u8, b: u8| {
        if either {
            (word(a) || word(b)) && !a.is_ascii_digit() && !b.is_ascii_digit()
        } else {
            word(a) && word(b)
        }
    };
    let mut start = prefix_len;
    while start > 0 && word(x[start - 1]) && joins(x[start], y[start]) {
        start -= 1;
    }
    let mut tail = suffix_len;
    while tail > 0 && word(x[x.len() - tail]) && joins(x[x.len() - tail - 1], y[y.len() - tail - 1])
    {
        tail -= 1;
    }
    // Words sharing two letters at an end, or half their letters, are one word respelled
    // (`bottons` -> `buttons`, `js` -> `ts`), whose letters stay kept under `Minimal`.
    let (shared_head, shared_tail) = (prefix_len - start, suffix_len - tail);
    let shortest = (x.len() - start - tail).min(y.len() - start - tail);
    // Not under `Extended` (`digits_whole`), whose paintings take a word replaced by one sharing
    // letters whole: `Saturday` -> `Sunday` (`settings-example-html`). Under `Minimal` only a
    // respelling of at most one letter on one side (`o` -> `u`, `j` -> `t`): `Saturday` ->
    // `Sunday` is another word there too (`settings-example-html`, `-vue`).
    let middle = (x.len() - prefix_len - suffix_len).min(y.len() - prefix_len - suffix_len);
    let respelled = !digits_whole
        && middle <= 1
        && (shared_head >= 2 || shared_tail >= 2 || (shared_head + shared_tail) * 2 >= shortest);
    if (start == prefix_len && tail == suffix_len) || respelled {
        return (prefix_len, suffix_len);
    }
    let (inner_prefix, inner_suffix) = word_aligned_rename_affixes(
        &a[start..a.len() - tail],
        &b[start..b.len() - tail],
        prefix_len - start,
        suffix_len - tail,
    );
    (start + inner_prefix, tail + inner_suffix)
}

/// [`segmented_update_ranges`]' stretches with each replaced one widened over the letters of
/// the kept text either side of it that belong to its words, when [`whole_replaced_words`] says
/// the words are replaced whole.
fn segments_on_whole_words(
    mut segments: Vec<(std::ops::Range<usize>, std::ops::Range<usize>, bool)>,
    before: &str,
    after: &str,
    // Under `Extended` a format directive's `%` belongs to its word: `%d` -> `%ld` is replaced
    // whole (`settings-example-c`).
    whole: bool,
) -> Vec<(std::ops::Range<usize>, std::ops::Range<usize>, bool)> {
    let word = |byte: &u8| byte.is_ascii_alphabetic() || (whole && *byte == b'%');
    for i in 0..segments.len() {
        let (b, a, kept) = segments[i].clone();
        if kept || b.is_empty() || a.is_empty() {
            continue;
        }
        let left = match i.checked_sub(1).map(|j| &segments[j]) {
            Some((kb, _, true)) => before.as_bytes()[kb.clone()]
                .iter()
                .rev()
                .take_while(|byte| word(byte))
                .count(),
            _ => 0,
        };
        let right = match segments.get(i + 1) {
            Some((kb, _, true)) => before.as_bytes()[kb.clone()]
                .iter()
                .take_while(|byte| word(byte))
                .count(),
            _ => 0,
        };
        if left == 0 && right == 0 {
            continue;
        }
        let (keep_left, keep_right) = whole_replaced_words(
            &before[b.start - left..b.end + right],
            &after[a.start - left..a.end + right],
            left,
            right,
            whole,
        );
        let (mut grow_left, grow_right) = (left - keep_left, right - keep_right);
        if whole && grow_left == 0 && left > 0 && before.as_bytes()[b.start - 1] == b'%' {
            grow_left = 1;
        }
        if grow_left > 0 {
            let previous = &mut segments[i - 1];
            previous.0.end -= grow_left;
            previous.1.end -= grow_left;
        }
        if grow_right > 0 {
            let next = &mut segments[i + 1];
            next.0.start += grow_right;
            next.1.start += grow_right;
        }
        segments[i].0 = b.start - grow_left..b.end + grow_right;
        segments[i].1 = a.start - grow_left..a.end + grow_right;
    }
    segments.retain(|(b, a, kept)| !(*kept && b.is_empty() && a.is_empty()));
    segments
}

/// How [`intra_node_update_ranges`] narrows a changed text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Narrowing {
    /// To the characters that differ; with `digits_whole`
    /// ([`RenderOptions::whole_word_updates`]), a changed run of digits whole
    /// ([`resized_number`]).
    Characters { digits_whole: bool },
    /// To the whole parts (words and numbers) the differing characters sit in, see
    /// [`widened_to_whole_parts`].
    Parts,
    /// Not at all: the whole text is one `Update`.
    Whole,
}

/// Whether `text` is a number: digits, possibly with a sign, a decimal point or a version's dots.
fn is_number(text: &str) -> bool {
    text.bytes().any(|byte| byte.is_ascii_digit())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'.' | b'-' | b'+' | b'_'))
}

/// Whether `byte` belongs to a part: a word or a number, as ground-truth invariant 31 reads them.
/// Every byte of a non-ASCII character is one, so a part boundary is always a char boundary.
fn is_part_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80
}

/// The common prefix and suffix lengths of `a` and `b`, shrunk so neither ends inside a part:
/// a part that changed is painted whole, not from its first differing character
/// ([`RenderOptions::whole_word_updates`], ground-truth invariant 31). A part only one side has
/// (`1.2` -> `1.2.3`'s `3`) does not split any, so an insertion keeps its narrow reading.
///
/// A date's `/` or a time's `:` between two numbers goes with the number on its right
/// (`2022/04` -> `2022/09` paints `/04`, `10:07` -> `10:08` paints `:07`), as the paintings do.
fn widened_to_whole_parts(
    a: &str,
    b: &str,
    mut prefix_len: usize,
    mut suffix_len: usize,
) -> (usize, usize) {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if prefix_len + suffix_len == a.len().min(b.len()) && a.len() != b.len() {
        let longer = if a.len() > b.len() { a } else { b };
        if let Some(slid) = slide_to_whole_parts(longer, prefix_len, longer.len() - suffix_len) {
            return (prefix_len - slid, suffix_len + slid);
        }
    }
    let part_at = |text: &[u8], at: usize| text.get(at).copied().is_some_and(is_part_byte);
    // The prefix ends inside a part when its last byte and either side's next byte are parts.
    while prefix_len > 0
        && is_part_byte(a[prefix_len - 1])
        && (part_at(a, prefix_len) || part_at(b, prefix_len))
    {
        prefix_len -= 1;
    }
    let shorter = a.len().min(b.len());
    while suffix_len > 0
        && is_part_byte(a[a.len() - suffix_len])
        && ((a.len() > suffix_len && part_at(a, a.len() - suffix_len - 1))
            || (b.len() > suffix_len && part_at(b, b.len() - suffix_len - 1)))
    {
        suffix_len -= 1;
    }
    let middles_nonempty = prefix_len + suffix_len < shorter;
    if middles_nonempty
        && prefix_len >= 2
        && matches!(a[prefix_len - 1], b'/' | b':')
        && a[prefix_len - 2].is_ascii_digit()
        && a[prefix_len].is_ascii_digit()
        && b[prefix_len].is_ascii_digit()
    {
        prefix_len -= 1;
    }
    (prefix_len, suffix_len)
}

/// [`intra_node_update_ranges`] for a one-row text edited in two or more places
/// ([`plain_text_diff::content_edit_segments`]): `"{label}: {total} square units"` ->
/// `"{label}: {total_area} square metres"` adds `_area` and replaces `units`, with `} square `
/// kept between them (`settings-example-rust`). Each changed stretch is narrowed as a lone
/// middle is: to its differing characters, a word that shares only letters with its replacement
/// whole ([`word_aligned_rename_affixes`]), or to whole parts under
/// [`RenderOptions::whole_word_updates`]; a middle one side lacks is added or removed text.
fn segmented_update_ranges(
    last_non_move_range: &mut TextRange,
    source: &TextSpan,
    destination: &TextSpan,
    source_is_before: bool,
    narrowing: Narrowing,
    segments: Vec<(std::ops::Range<usize>, std::ops::Range<usize>, bool)>,
) -> Vec<RangeMatch> {
    let span = |side: &TextSpan, range: std::ops::Range<usize>| {
        text_range_from_points(
            point_at_byte_offset(side.text, side.start, range.start),
            point_at_byte_offset(side.text, side.start, range.end),
            side.columns,
        )
    };
    let identical = |s: std::ops::Range<usize>, d: std::ops::Range<usize>| RangeMatch {
        source: span(source, s),
        destination: span(destination, d),
        operation: TextOperation::Identical,
    };
    let (before_text, after_text) = if source_is_before {
        (source.text, destination.text)
    } else {
        (destination.text, source.text)
    };
    let whole = matches!(
        narrowing,
        Narrowing::Characters { digits_whole: true } | Narrowing::Parts
    );
    let segments = segments_on_whole_words(segments, before_text, after_text, whole);
    let mut result = Vec::new();
    for (before_range, after_range, kept) in segments {
        let (s, d) = if source_is_before {
            (before_range, after_range)
        } else {
            (after_range, before_range)
        };
        if kept {
            result.push(identical(s, d));
            continue;
        }
        let (old, new) = (&source.text[s.clone()], &destination.text[d.clone()]);
        let (mut prefix, mut suffix) = (0, 0);
        if !old.is_empty() && !new.is_empty() {
            prefix = common_prefix_byte_len(old, new);
            suffix = common_suffix_byte_len(&old[prefix..], &new[prefix..]);
            (prefix, suffix) = match narrowing {
                Narrowing::Parts => widened_to_whole_parts(old, new, prefix, suffix),
                _ => word_aligned_rename_affixes(old, new, prefix, suffix),
            };
            let letter_at = |text: &str, at: usize| {
                text.as_bytes().get(at).is_some_and(u8::is_ascii_alphabetic)
            };
            if whole
                && prefix > 0
                && old.as_bytes()[prefix - 1] == b'%'
                && letter_at(old, prefix)
                && letter_at(new, prefix)
            {
                prefix -= 1;
            }
        }
        if prefix > 0 {
            result.push(identical(
                s.start..s.start + prefix,
                d.start..d.start + prefix,
            ));
        }
        let (s_middle, d_middle) = (
            s.start + prefix..s.end - suffix,
            d.start + prefix..d.end - suffix,
        );
        let operation = match (s_middle.is_empty(), d_middle.is_empty(), source_is_before) {
            (true, _, true) | (_, true, false) => TextOperation::Insert,
            (true, _, false) | (_, true, true) => TextOperation::Delete,
            _ => TextOperation::Update,
        };
        if !s_middle.is_empty() || !d_middle.is_empty() {
            result.push(advance_and_build_range_with_source(
                last_non_move_range,
                span(source, s_middle),
                operation,
            ));
        }
        if suffix > 0 {
            result.push(identical(s.end - suffix..s.end, d.end - suffix..d.end));
        }
    }
    result
}

/// Splits a changed node's own text into an `Identical` common prefix, a changed middle, and an
/// `Identical` common suffix, so a small edit inside a long string or name paints only what
/// changed. One whole-span `Update` when there is no common affix or `whole_pair_updates` is set.
///
/// When one side's middle is empty, nothing was replaced: the middle is an `Insert`/`Delete`,
/// chosen by `source_is_before`, since the texts alone cannot say which. That holds for every node
/// but a renamed name (`renamed_name`, see [`is_renamed_name`]), whose middle stays `Update` -
/// unless it is whole words of the longer name ([`slide_to_whole_words`]): the `Minimal` paintings
/// mark `tee_` inserted in `options` -> `tee_options` (most such renames are an insertion or a
/// deletion; `c` -> `constructor` is not word-aligned). The line
/// is drawn by the text, not the node kind: a number, a preprocessor argument, a markup value or a
/// path gaining a part is an insertion, as in a string or comment (`xml-godotengine-godot-update-
/// element-value`).
///
/// Only ever one middle: the painted corpus never marks two separate runs inside one updated node.
///
/// The prefix and suffix carry the counterpart's real positions; the middle is anchored at
/// `last_non_move_range` like every other placed range. A fabricated destination on an
/// `Identical` range could corrupt `extend_into` when it merges with a real neighbour.
///
/// The sub-range count and order are the same whichever side is `source` (only the middle's
/// operation mirrors), which is why [`RangeWalk::push`] must not merge a multi-range result.
fn intra_node_update_ranges(
    last_non_move_range: &mut TextRange,
    whole_source_range: TextRange,
    source: TextSpan,
    destination: TextSpan,
    source_is_before: bool,
    renamed_name: bool,
    narrowing: Narrowing,
) -> Vec<RangeMatch> {
    if !renamed_name && narrowing != Narrowing::Whole {
        let (before_text, after_text) = if source_is_before {
            (source.text, destination.text)
        } else {
            (destination.text, source.text)
        };
        if let Some(segments) = plain_text_diff::content_edit_segments(before_text, after_text) {
            return segmented_update_ranges(
                last_non_move_range,
                &source,
                &destination,
                source_is_before,
                narrowing,
                segments,
            );
        }
    }
    // A bracket doubled or halved, `[` -> `[[` (`settings-example-bash`), gained or lost one on
    // the outside: an opening bracket in front, a closing one behind. The other is kept.
    let doubled_bracket = |text: &str| -> Option<char> {
        let first = text.chars().next()?;
        (matches!(first, '(' | ')' | '[' | ']' | '{' | '}') && text.chars().all(|c| c == first))
            .then_some(first)
    };
    let (mut prefix_len, mut suffix_len, renamed_name) = match (
        doubled_bracket(source.text),
        doubled_bracket(destination.text),
    ) {
        (Some(a), Some(b)) if a == b && source.text.len() != destination.text.len() => {
            let shared = source.text.len().min(destination.text.len());
            if matches!(a, '(' | '[' | '{') {
                (0, shared, false)
            } else {
                (shared, 0, false)
            }
        }
        _ => {
            let prefix_len = common_prefix_byte_len(source.text, destination.text);
            let suffix_len =
                common_suffix_byte_len(&source.text[prefix_len..], &destination.text[prefix_len..]);
            (prefix_len, suffix_len, renamed_name)
        }
    };
    let bracket_doubled = prefix_len + suffix_len > 0
        && doubled_bracket(source.text).is_some()
        && doubled_bracket(destination.text).is_some()
        && source.text.len() != destination.text.len();
    if narrowing == Narrowing::Parts {
        (prefix_len, suffix_len) =
            widened_to_whole_parts(source.text, destination.text, prefix_len, suffix_len);
    }
    if matches!(narrowing, Narrowing::Characters { .. }) && renamed_name {
        (prefix_len, suffix_len) =
            word_aligned_rename_affixes(source.text, destination.text, prefix_len, suffix_len);
    } else if let Narrowing::Characters { digits_whole } = narrowing {
        (prefix_len, suffix_len) = whole_replaced_words(
            source.text,
            destination.text,
            prefix_len,
            suffix_len,
            digits_whole,
        );
    }
    // A middle only one side has is an insertion or a deletion, which leads with its blank.
    let longer = if source.text.len() >= destination.text.len() {
        source.text
    } else {
        destination.text
    };
    if !renamed_name
        && !bracket_doubled
        && prefix_len + suffix_len == source.text.len().min(destination.text.len())
    {
        let slid =
            edit_spacing::slide_to_leading_spacing(longer, prefix_len, longer.len() - suffix_len);
        prefix_len -= slid;
        suffix_len += slid;
    }
    if narrowing == Narrowing::Whole || (prefix_len == 0 && suffix_len == 0) {
        return vec![advance_and_build_range_with_source(
            last_non_move_range,
            whole_source_range,
            TextOperation::Update,
        )];
    }
    // A name that gained or lost whole words kept the rest: `options` -> `tee_options` inserts
    // `tee_`, as the `Minimal` paintings mark it. Only when the one-sided middle can sit on word
    // boundaries of the longer name; `c` -> `constructor` or `nums` -> `num` stays a rename.
    let mut renamed_name = renamed_name;
    if renamed_name
        && prefix_len + suffix_len == source.text.len().min(destination.text.len())
        && let Some(slid) = slide_to_whole_words(longer, prefix_len, longer.len() - suffix_len)
    {
        prefix_len -= slid;
        suffix_len += slid;
        renamed_name = false;
    }

    let mut result = Vec::with_capacity(3);

    if prefix_len > 0 {
        let source_end = point_at_byte_offset(source.text, source.start, prefix_len);
        let destination_end = point_at_byte_offset(destination.text, destination.start, prefix_len);
        result.push(RangeMatch {
            source: text_range_from_points(source.start, source_end, source.columns),
            destination: text_range_from_points(
                destination.start,
                destination_end,
                destination.columns,
            ),
            operation: TextOperation::Identical,
        });
    }

    let source_mid_len = source.text.len() - prefix_len - suffix_len;
    let destination_mid_len = destination.text.len() - prefix_len - suffix_len;
    // `source` is the painted side: "no text here, text there" is an insertion seen from before
    // and a deletion seen from after.
    let middle_operation = match (source_mid_len, destination_mid_len, source_is_before) {
        _ if renamed_name => TextOperation::Update,
        (0, _, true) | (_, 0, false) => TextOperation::Insert,
        (0, _, false) | (_, 0, true) => TextOperation::Delete,
        _ => TextOperation::Update,
    };
    if source_mid_len > 0 || destination_mid_len > 0 {
        let source_mid_start = point_at_byte_offset(source.text, source.start, prefix_len);
        let source_mid_end =
            point_at_byte_offset(source.text, source.start, source.text.len() - suffix_len);
        result.push(advance_and_build_range_with_source(
            last_non_move_range,
            text_range_from_points(source_mid_start, source_mid_end, source.columns),
            middle_operation,
        ));
    }

    if suffix_len > 0 {
        let source_start_point =
            point_at_byte_offset(source.text, source.start, source.text.len() - suffix_len);
        let source_end_point = point_at_byte_offset(source.text, source.start, source.text.len());
        let destination_start_point = point_at_byte_offset(
            destination.text,
            destination.start,
            destination.text.len() - suffix_len,
        );
        let destination_end_point =
            point_at_byte_offset(destination.text, destination.start, destination.text.len());
        result.push(RangeMatch {
            source: text_range_from_points(source_start_point, source_end_point, source.columns),
            destination: text_range_from_points(
                destination_start_point,
                destination_end_point,
                destination.columns,
            ),
            operation: TextOperation::Identical,
        });
    }

    result
}

/// How one source node renders, decided from its mapping alone. Shared by [`walk_ranges`] (which turns
/// it into painted ranges) and `summary::scan` (which only asks whether it is a visible change),
/// so the two cannot disagree about what counts as one.
pub(crate) enum NodeChange<'c> {
    /// Mapped `Identical` - the counterpart, when the cache knows it. [`walk_ranges`] still has to
    /// decide whether the node's *position* makes it a `Move`.
    Identical(Option<Node<'c>>),
    /// The whole subtree was deleted or inserted: one range, never descended.
    PrunedSubtree(TextOperation),
    /// A childless node deleted or inserted; the walk still descends (there is nothing below).
    Leaf(TextOperation),
    /// Mapped `Update` - the counterpart, when the cache knows it.
    Update(Option<Node<'c>>),
    /// Mapped `MatchButNotIdentical` with its *own* gap text changed beyond whitespace (see
    /// [`own_content`]): the counterpart. A container whose children changed but whose own gaps
    /// did not is [`NodeChange::Descend`] instead, so the walk finds the smaller real change.
    OwnContentChanged(Node<'c>),
    /// Like [`NodeChange::OwnContentChanged`], but some side's own text is split across several
    /// gaps (an escape inside a string, an entity in an XML attribute value): the counterpart.
    /// Each gap is narrowed against the counterpart's gap between the same matched children (see
    /// [`pair_gaps`]), and the children still decide for themselves.
    GapsChanged(Node<'c>),
    /// Deleted or inserted on its own, its children not included, with own text beyond whitespace
    /// (`InDualCone` between an XML attribute value's quotes, the `100` of a CSS `100%`): each such
    /// gap is painted with the operation, and the children decide for themselves.
    GapsPlaced(TextOperation),
    /// Nothing to paint at this node; its children decide.
    Descend,
}

/// Classifies `node` by its mapping `operation` to `mapped_id`. `own_bytes`/`other_bytes` are
/// the two files' contents.
///
/// `MatchButNotIdentical` compares [`own_content`], not the whole text: a container that gained a
/// statement differs as a whole but not in its own gaps, so it descends to the smaller change.
/// Comparing the children's mapping operations instead misses a statement moved one level deeper
/// (still `Identical` in the AST) and paints the whole block `Update`.
///
/// `OwnContentChanged` also requires each side's own content to be one contiguous gap, the only
/// shape it can paint as one span. Own content split across several gaps is `GapsChanged`, painted
/// gap by gap and still descended into: a `\`-continued vim `dictionnary` or shell `command` has a
/// marker in every gap, so gaining a child changes its own content, and painting it whole would
/// bury the new child (`vimscript-neovim-neovim-add-one-dict-entry`).
///
/// A leaf matched to a node with children is `Update`: it has no gaps to narrow.
///
/// A deleted or inserted node with children is `GapsPlaced` when it has own content beyond
/// whitespace, so text its children do not cover is painted too; `Descend` otherwise.
pub(crate) fn classify_node<'c>(
    node: Node,
    mapped_id: usize,
    operation: &ASTMappingOperation,
    reason: ASTMappingReason,
    node_cache: &'c NodeCache,
    own_bytes: &[u8],
    other_bytes: &[u8],
) -> NodeChange<'c> {
    let counterpart = || node_cache.get_in_any(&mapped_id).copied();
    match operation {
        ASTMappingOperation::Identical => NodeChange::Identical(counterpart()),
        ASTMappingOperation::DeleteWithChildren => NodeChange::PrunedSubtree(TextOperation::Delete),
        ASTMappingOperation::InsertWithChildren => NodeChange::PrunedSubtree(TextOperation::Insert),
        ASTMappingOperation::Delete if node.child_count() == 0 => {
            NodeChange::Leaf(TextOperation::Delete)
        }
        ASTMappingOperation::Insert if node.child_count() == 0 => {
            NodeChange::Leaf(TextOperation::Insert)
        }
        ASTMappingOperation::Update => match counterpart() {
            // A whitespace-only leaf updated (its indentation changed; the node mapping says
            // `Update`, settings-example-xml's `CharData`): paint it like the `Identical` pair it
            // used to be, so an ancestor's range and this leaf do not both claim the bytes.
            Some(other)
                if node.child_count() == 0
                    && other.child_count() == 0
                    && own_bytes
                        .get(node.start_byte()..node.end_byte())
                        .is_some_and(|text| text.iter().all(|b| b.is_ascii_whitespace()))
                    && other_bytes
                        .get(other.start_byte()..other.end_byte())
                        .is_some_and(|text| text.iter().all(|b| b.is_ascii_whitespace())) =>
            {
                NodeChange::Identical(Some(other))
            }
            other => NodeChange::Update(other),
        },
        ASTMappingOperation::MatchButNotIdentical => match counterpart() {
            // A leaf paired with a whole construct, the one old token of a replaced-value group
            // (`c` becoming `"&#xa0;"`, `solve_replaced_atoms`): it has no gaps to narrow against
            // the construct's, so it changed as a whole.
            Some(other) if node.child_count() == 0 && other.child_count() > 0 => {
                NodeChange::Update(Some(other))
            }
            // Two leaves with byte-identical text paired across kinds - a map entry's string
            // content with the call argument's label (`"city": city` -> `city: city`,
            // settings-example-swift): the text relocated, so let the walk judge it as a `Move`
            // like any identical pair.
            Some(other)
                if reason == ASTMappingReason::EntryAsArgument
                    && node.child_count() == 0
                    && other.child_count() == 0
                    && own_bytes.get(node.start_byte()..node.end_byte())
                        == other_bytes.get(other.start_byte()..other.end_byte()) =>
            {
                NodeChange::Identical(Some(other))
            }
            Some(other)
                if !whitespace_stripped_equal(
                    &own_content(node, own_bytes),
                    &own_content(other, other_bytes),
                ) =>
            {
                if own_content_span(node).is_some() && own_content_span(other).is_some() {
                    NodeChange::OwnContentChanged(other)
                } else {
                    NodeChange::GapsChanged(other)
                }
            }
            _ => NodeChange::Descend,
        },
        ASTMappingOperation::Delete if !own_content(node, own_bytes).trim().is_empty() => {
            NodeChange::GapsPlaced(TextOperation::Delete)
        }
        ASTMappingOperation::Insert if !own_content(node, own_bytes).trim().is_empty() => {
            NodeChange::GapsPlaced(TextOperation::Insert)
        }
        _ => NodeChange::Descend,
    }
}

/// One item of [`RangeWalk::visit_tree`]'s stack: a node to visit, or a gap of an already visited
/// node, painted when the walk reaches it in byte order.
enum Step<'t> {
    Visit(Node<'t>),
    /// A changed gap of a [`NodeChange::GapsChanged`] node and its counterpart's gap.
    NarrowGap {
        kind: &'static str,
        source: Gap,
        destination: Gap,
    },
    /// A gap of a [`NodeChange::GapsPlaced`] node.
    PlaceGap {
        gap: Gap,
        operation: TextOperation,
    },
}

/// What [`RangeWalk::visit`] has the traversal do after painting a node.
enum Descent<'t> {
    No,
    Children,
    /// The children, interleaved with the node's gap steps in byte order.
    ChildrenAndGaps(Vec<Step<'t>>),
}

/// `node`'s children as [`Step::Visit`]s with `gaps` slotted in by where they start: a gap goes
/// before the first child starting at or after it.
fn interleave_gaps<'t, T>(
    node: Node<'t>,
    gaps: Vec<T>,
    to_step: impl Fn(T) -> Step<'t>,
) -> Vec<Step<'t>>
where
    T: GapStart,
{
    let mut gaps = gaps.into_iter().peekable();
    let mut steps = Vec::new();
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        while let Some(gap) = gaps.next_if(|gap| gap.gap_start() <= child.start_byte()) {
            steps.push(to_step(gap));
        }
        steps.push(Step::Visit(child));
    }
    steps.extend(gaps.map(to_step));
    steps
}

/// Where a gap item starts, for [`interleave_gaps`].
trait GapStart {
    fn gap_start(&self) -> usize;
}

impl GapStart for Gap {
    fn gap_start(&self) -> usize {
        self.from
    }
}

impl GapStart for (Gap, Gap) {
    fn gap_start(&self) -> usize {
        self.0.from
    }
}

/// The state of one [`walk_ranges`] traversal.
struct RangeWalk<'a> {
    source: &'a Code,
    destination: &'a Code,
    diff: &'a ASTDiff,
    node_cache: &'a NodeCache<'a>,
    source_columns: Vec<usize>,
    destination_columns: Vec<usize>,
    // Built once per walk: `RangeMatch::extends` reads them on every merge decision.
    source_text: SourceText<'a>,
    destination_text: SourceText<'a>,
    // Only `intra_node_update_ranges` reads it, to tell an insertion from a deletion; everything
    // else here is symmetric.
    source_is_before: bool,
    // Only the construction-time options are read; see [`TextDiff::from_with_options`].
    options: RenderOptions,
    /// Where the last in-sequence range ended on the destination side. A deleted, inserted or
    /// updated node has no destination counterpart and is anchored here; a `Move`'s destination is
    /// out of sequence and never becomes the anchor.
    last_non_move_range: TextRange,
    ranges: Vec<RangeMatch>,
    current_range: RangeMatch,
    /// This side's ranges for each host string holding an embedded layer, keyed by the host node
    /// id and already in this file's coordinates (see [`embedded_ranges`]).
    embedded: &'a HashMap<usize, Vec<RangeMatch>>,
    /// Every node [`RangeWalk::identical_or_move`] painted `Move`, so a closing bracket can follow
    /// its opening one.
    moved: rustc_hash::FxHashSet<usize>,
    /// Whether the `Move` [`RangeWalk::identical_or_move`] built last is of a node whose parents
    /// are unpaired on both sides, and whether the range [`RangeWalk::push`] holds ends in one.
    next_move_dissolved: bool,
    current_move_dissolved: bool,
    /// Changed single-row constructs that swapped places with a neighbour
    /// ([`RangeWalk::crossed_as_a_row`]): their kept pieces paint `Move` with them.
    rows_crossed: rustc_hash::FxHashSet<usize>,
    /// Each of those constructs' extent on this side and the other, on their rows.
    crossed_extents: Vec<(TextRange, TextRange)>,
    /// The last row pair [`RangeWalk::row_pair`] built, which the next node usually shares.
    row_pair: Option<std::rc::Rc<RowPair>>,
}

/// [`walk_ranges`] for a diff with no embedded layers.
#[cfg(test)]
fn ranges(
    source: &Code,
    destination: &Code,
    diff: &ASTDiff,
    node_cache: &NodeCache,
    source_is_before: bool,
    options: RenderOptions,
) -> Vec<RangeMatch> {
    walk_ranges(
        source,
        destination,
        diff,
        node_cache,
        source_is_before,
        options,
        &HashMap::default(),
    )
}

/// The ranges of `source`, painted against `destination`, before merging in the other side's
/// insertions (see [`merge_ranges`]). `embedded` holds this side's ranges for each host string
/// with an embedded layer.
fn walk_ranges(
    source: &Code,
    destination: &Code,
    diff: &ASTDiff,
    node_cache: &NodeCache,
    source_is_before: bool,
    options: RenderOptions,
    embedded: &HashMap<usize, Vec<RangeMatch>>,
) -> Vec<RangeMatch> {
    let mut walk = RangeWalk {
        source,
        destination,
        diff,
        node_cache,
        source_columns: compute_row_byte_lengths(&source.contents),
        destination_columns: compute_row_byte_lengths(&destination.contents),
        source_text: SourceText::new(&source.contents),
        destination_text: SourceText::new(&destination.contents),
        source_is_before,
        options,
        last_non_move_range: TextRange::zero(),
        ranges: Vec::new(),
        current_range: RangeMatch::zero(),
        embedded,
        moved: rustc_hash::FxHashSet::default(),
        next_move_dissolved: false,
        current_move_dissolved: false,
        rows_crossed: rustc_hash::FxHashSet::default(),
        crossed_extents: Vec::new(),
        row_pair: None,
    };

    match (&source.ast, &destination.ast) {
        (None, None) => {}
        (Some(source_tree), None) => {
            let source_root = source_tree.root_node();
            walk.ranges.push(RangeMatch {
                source: TextRange::from_treesitter_range(source_root.range(), &walk.source_columns),
                destination: TextRange::zero(),
                operation: TextOperation::Delete,
            });
        }
        (None, Some(destination_tree)) => {
            let destination_root = destination_tree.root_node();
            walk.ranges.push(RangeMatch {
                source: TextRange::zero(),
                destination: TextRange::from_treesitter_range(
                    destination_root.range(),
                    &walk.destination_columns,
                ),
                operation: TextOperation::Insert,
            });
        }
        (Some(source_tree), Some(_destination_tree)) => {
            walk.visit_tree(source_tree.root_node());
            edit_spacing::widen_over_added_spacing(
                &mut walk.ranges,
                &walk.source_text,
                &walk.destination_text,
            );
        }
    }

    walk.ranges
}

/// Which tree a node handed to [`RangeWalk`]'s family lookups belongs to.
#[derive(Clone, Copy)]
enum WalkSide {
    Source,
    Destination,
}

impl<'a> RangeWalk<'a> {
    /// `side`'s code and its nodes by id.
    fn family(&self, side: WalkSide) -> (&'a Code, &'a rustc_hash::FxHashMap<usize, Node<'a>>) {
        let source_is_before = matches!(side, WalkSide::Source) == self.source_is_before;
        let cache = if source_is_before {
            &self.node_cache.before
        } else {
            &self.node_cache.after
        };
        match side {
            WalkSide::Source => (self.source, cache),
            WalkSide::Destination => (self.destination, cache),
        }
    }

    /// `node`'s parent, from the metadata's `node_to_parent` and the node cache. tree-sitter's
    /// `Node::parent` descends from the root and scans every child on the way, so asking it per
    /// node painted cost 7% of the whole pipeline on files with many top-level statements. Falls
    /// back to tree-sitter for a tree without metadata or a node the metadata does not know.
    fn parent(&self, side: WalkSide, node: Node<'a>) -> Option<Node<'a>> {
        let (code, nodes) = self.family(side);
        let Some(metadata) = code.metadata.ast_metadata.as_ref() else {
            return node.parent();
        };
        match metadata.node_to_parent.get(&node.id()) {
            Some(parent) => nodes.get(parent).copied().or_else(|| node.parent()),
            None if metadata.node_info.contains_key(&node.id()) => None,
            None => node.parent(),
        }
    }

    /// `node`'s earlier siblings, nearest first, anonymous ones included, as `Node::prev_sibling`
    /// would give them one by one; read from the metadata's child lists for the reason given at
    /// [`Self::parent`].
    fn preceding_siblings(
        &self,
        side: WalkSide,
        node: Node<'a>,
    ) -> impl Iterator<Item = Node<'a>> + 'a {
        let (code, nodes) = self.family(side);
        let listed = code.metadata.ast_metadata.as_ref().and_then(|metadata| {
            let parent = metadata.node_to_parent.get(&node.id())?;
            let children = &metadata.node_info.get(parent)?.children;
            let position = children.iter().position(|&child| child == node.id())?;
            Some(&children[..position])
        });
        let unlisted = if listed.is_none() {
            node.prev_sibling()
        } else {
            None
        };
        listed
            .into_iter()
            .flat_map(|children| children.iter().rev())
            .filter_map(|child| nodes.get(child).copied())
            .chain(std::iter::successors(unlisted, |sibling| {
                sibling.prev_sibling()
            }))
    }

    /// Pre-order traversal of the source tree, painting every node with a known mapping and
    /// descending only where [`Self::visit`] says the children still have to decide.
    fn visit_tree(&mut self, root: Node<'a>) {
        let mut stack = vec![Step::Visit(root)];
        while let Some(step) = stack.pop() {
            let node = match step {
                Step::Visit(node) => node,
                Step::NarrowGap {
                    kind,
                    source,
                    destination,
                } => {
                    let new_ranges = self.narrowed_gap_ranges(kind, source, destination);
                    self.push(new_ranges);
                    continue;
                }
                Step::PlaceGap { gap, operation } => {
                    let new_ranges = self.placed_gap(gap, operation).into_iter().collect();
                    self.push(new_ranges);
                    continue;
                }
            };
            match self.visit(node) {
                Descent::No => {}
                Descent::Children => {
                    let mut child_cursor = node.walk();
                    let children: Vec<_> = node.children(&mut child_cursor).collect();
                    stack.extend(children.into_iter().rev().map(Step::Visit));
                }
                // In byte order, so each gap's range is built when the walk reaches it: a range
                // pushed ahead of the children before it would corrupt every later
                // `last_non_move_range` anchor (see `own_gap_ranges`).
                Descent::ChildrenAndGaps(steps) => stack.extend(steps.into_iter().rev()),
            }
        }
        if !self.current_range.is_zero() {
            let finished = std::mem::replace(&mut self.current_range, RangeMatch::zero());
            self.ranges.push(finished);
        }
        if !self.crossed_extents.is_empty() {
            self.fill_crossed_rows();
        }
    }

    /// Paints one node, and says what the traversal visits next.
    fn visit(&mut self, node: Node<'a>) -> Descent<'a> {
        if let Some(projected) = self.embedded.get(&node.id()) {
            self.push_embedded(node, projected);
            return Descent::No;
        }
        let Some((mapped_id, mapping)) = self.diff.mapping_for_node(&node.id()) else {
            return Descent::Children;
        };
        let change = classify_node(
            node,
            mapped_id,
            &mapping.operation,
            mapping.reason,
            self.node_cache,
            self.source.contents.as_bytes(),
            self.destination.contents.as_bytes(),
        );
        if !matches!(
            change,
            NodeChange::Identical(_) | NodeChange::PrunedSubtree(_) | NodeChange::Leaf(_)
        ) && let Some(extents) = self.crossed_as_a_row(node, mapped_id)
        {
            self.rows_crossed.insert(node.id());
            self.crossed_extents.push(extents);
        }
        let (new_ranges, descend) = match change {
            NodeChange::Identical(Some(destination_node))
                if self.in_group(node) && !self.group_is_a_merge(node) =>
            {
                (vec![self.group_member_move(node, destination_node)], false)
            }
            // A kept leaf inside a merged group's member subtree relocated with it:
            // `3`/`4` of `int width = 3, height = 4;` -> `int size[] = {3, 4};` paint as Move
            // in the ground truth (settings-example-c), though a bare row shift alone is not
            // a move.
            NodeChange::Identical(Some(destination_node))
                if !self.in_group(node)
                    && self.is_value_leaf(node)
                    && self.inside_merge_group_member(node) =>
            {
                (vec![self.group_member_move(node, destination_node)], false)
            }
            // The counterpart sits inside a merged group's member subtree (`3, 4` landing in
            // `{3, 4}` of `int size[] = {3, 4};`, settings-example-c): the punctuation between
            // the moved values stays bare in the ground truth.
            NodeChange::Identical(Some(destination_node))
                if !self.is_value_leaf(node)
                    && self.destination_inside_merge_group_member(destination_node) =>
            {
                (Vec::new(), false)
            }
            NodeChange::Identical(Some(destination_node)) => (
                vec![self.identical_or_move(node, destination_node, mapping.reason)],
                false,
            ),
            NodeChange::Identical(None) => (Vec::new(), true),
            NodeChange::PrunedSubtree(operation) => (vec![self.placed(node, operation)], false),
            NodeChange::Leaf(operation) => (vec![self.placed(node, operation)], true),
            NodeChange::Update(Some(destination_node)) => {
                (self.update_ranges(node, destination_node), true)
            }
            NodeChange::Update(None) => (vec![self.placed(node, TextOperation::Update)], true),
            NodeChange::OwnContentChanged(destination_node) => (
                self.own_content_update_ranges(node, destination_node),
                false,
            ),
            NodeChange::GapsChanged(destination_node) => {
                return Descent::ChildrenAndGaps(self.narrowed_gap_steps(node, destination_node));
            }
            NodeChange::GapsPlaced(operation) => {
                match self.whole_content_prune(node, &mapping.operation) {
                    Some(operation) => (self.own_gap_ranges(node, operation), false),
                    None => {
                        return Descent::ChildrenAndGaps(self.placed_gap_steps(node, operation));
                    }
                }
            }
            NodeChange::Descend => (Vec::new(), true),
        };
        let new_ranges = if self.rows_crossed.contains(&node.id()) || self.in_a_crossed_row(node) {
            new_ranges
                .into_iter()
                .map(|mut range| {
                    if range.operation == TextOperation::Identical {
                        range.operation = TextOperation::Move;
                    }
                    range
                })
                .collect()
        } else {
            new_ranges
        };
        self.push(new_ranges);
        if descend {
            Descent::Children
        } else {
            Descent::No
        }
    }

    /// A host string's embedded ranges, appended as they are: they are already one walk of a
    /// finished pair of walks, so merging them with a neighbour would break the matching range
    /// counts [`merge_ranges`] relies on, as in [`Self::push`]. The host pair is in sequence, so
    /// its partner becomes the anchor.
    fn push_embedded(&mut self, node: Node, projected: &[RangeMatch]) {
        if !self.current_range.is_zero() {
            let finished = std::mem::replace(&mut self.current_range, RangeMatch::zero());
            self.ranges.push(finished);
        }
        self.ranges.extend(projected.iter().cloned());
        let destination_nodes = if self.source_is_before {
            &self.node_cache.after
        } else {
            &self.node_cache.before
        };
        if let Some((mapped_id, _)) = self.diff.mapping_for_node(&node.id())
            && let Some(destination_node) = destination_nodes.get(&mapped_id)
        {
            self.last_non_move_range = TextRange::from_treesitter_range(
                destination_node.range(),
                &self.destination_columns,
            );
        }
    }

    /// `node`'s children interleaved with a [`Step::NarrowGap`] for each gap [`pair_gaps`] pairs
    /// with `destination_node`'s, in byte order.
    fn narrowed_gap_steps<'t>(&self, node: Node<'t>, destination_node: Node) -> Vec<Step<'t>> {
        let pairs = pair_gaps(
            node,
            destination_node,
            self.diff,
            &self.source.contents,
            &self.destination.contents,
        );
        interleave_gaps(node, pairs, |(source, destination)| Step::NarrowGap {
            kind: node.kind(),
            source,
            destination,
        })
    }

    /// `node`'s children interleaved with a [`Step::PlaceGap`] for each gap holding more than
    /// whitespace, in byte order.
    fn placed_gap_steps<'t>(&self, node: Node<'t>, operation: TextOperation) -> Vec<Step<'t>> {
        let gaps = gaps_between_children(node)
            .into_iter()
            .filter_map(|(_, gap, _)| trimmed_gap(gap, &self.source.contents))
            .collect();
        interleave_gaps(node, gaps, |gap| Step::PlaceGap {
            gap,
            operation: operation.clone(),
        })
    }

    /// One changed gap of a [`NodeChange::GapsChanged`] node, split like an update into an
    /// identical prefix, a changed middle and an identical suffix.
    fn narrowed_gap_ranges(
        &mut self,
        kind: &str,
        source: Gap,
        destination: Gap,
    ) -> Vec<RangeMatch> {
        let source_text = &self.source.contents[source.from..source.to];
        let destination_text = &self.destination.contents[destination.from..destination.to];
        let source_end = point_at_byte_offset(source_text, source.start, source_text.len());
        intra_node_update_ranges(
            &mut self.last_non_move_range,
            text_range_from_points(source.start, source_end, &self.source_columns),
            TextSpan {
                text: source_text,
                start: source.start,
                columns: &self.source_columns,
            },
            TextSpan {
                text: destination_text,
                start: destination.start,
                columns: &self.destination_columns,
            },
            self.source_is_before,
            renamed_name(self.options, kind, source_text, destination_text),
            narrowing(self.options, kind, source_text, destination_text),
        )
    }

    /// One gap of a [`NodeChange::GapsPlaced`] node, painted with the node's operation.
    fn placed_gap(&mut self, gap: Gap, operation: TextOperation) -> Option<RangeMatch> {
        self.gap_range(gap.from, gap.to, gap.start, &operation)
    }

    /// Whether `node` is a member of an N:M group ([`ASTDiff::add_group`]) on its own side.
    fn in_group(&self, node: Node) -> bool {
        if self.source_is_before {
            self.diff.before_group(node.id()).is_some()
        } else {
            self.diff.after_group(node.id()).is_some()
        }
    }

    /// Whether `node`'s group is a merge - more before members than after ones. A merged
    /// group's kept member is not a move (`int width = 3, height = 4;` -> `int size[] = {3, 4};`
    /// leaves the `=` bare in the ground truth, settings-example-c); only copies paint their
    /// members as moves.
    fn group_is_a_merge(&self, node: Node) -> bool {
        let group = if self.source_is_before {
            self.diff.before_group(node.id())
        } else {
            self.diff.after_group(node.id())
        };
        group.is_some_and(|g| g.before.len() > g.after.len())
    }

    /// Whether `node` is a value leaf - a literal or an identifier - not punctuation or a
    /// keyword, which a merge group's subtree also contains.
    fn is_value_leaf(&self, node: Node) -> bool {
        let kind = node.kind();
        node.child_count() == 0
            && (kind.contains("literal")
                || kind.contains("scalar")
                || crate::diff::nodes::is_identifier_kind(kind))
    }

    /// Whether some ancestor of `destination_node` (a node of the *other* tree) is a member
    /// of a merge group on that side.
    fn destination_inside_merge_group_member(&self, destination_node: Node) -> bool {
        let mut current = destination_node.parent();
        while let Some(ancestor) = current {
            let group = if self.source_is_before {
                self.diff.after_group(ancestor.id())
            } else {
                self.diff.before_group(ancestor.id())
            };
            if group.is_some_and(|g| g.before.len() > g.after.len()) {
                return true;
            }
            current = ancestor.parent();
        }
        false
    }

    /// Whether some ancestor of `node` is a member of a merge group (more before than after
    /// members), i.e. `node` sits inside a merged-away declarator or copy.
    fn inside_merge_group_member(&self, node: Node) -> bool {
        let mut current = node.parent();
        while let Some(ancestor) = current {
            let group = if self.source_is_before {
                self.diff.before_group(ancestor.id())
            } else {
                self.diff.after_group(ancestor.id())
            };
            if group.is_some_and(|g| g.before.len() > g.after.len()) {
                return true;
            }
            current = ancestor.parent();
        }
        false
    }

    /// An identical group member is a `Move` wherever it sits: the group records that verbatim
    /// code became several copies or several became one, and the ground truth paints every member
    /// that way, the one still in place too. Its destination is its representative partner; like
    /// any `Move`, it is out of sequence and never becomes the anchor.
    fn group_member_move(&self, node: Node, destination_node: Node) -> RangeMatch {
        RangeMatch {
            source: TextRange::from_treesitter_range(node.range(), &self.source_columns),
            destination: TextRange::from_treesitter_range(
                destination_node.range(),
                &self.destination_columns,
            ),
            operation: TextOperation::Move,
        }
    }

    /// The range for a node with no destination counterpart; see [`advance_and_build_range`].
    fn placed(&mut self, node: Node, operation: TextOperation) -> RangeMatch {
        advance_and_build_range(
            &mut self.last_non_move_range,
            node,
            &self.source_columns,
            operation,
        )
    }

    /// Appends a node's ranges to the output, merging same-operation neighbours.
    ///
    /// A multi-range result bypasses merging. Merging reads each side's own surrounding
    /// whitespace, which differs between the two walks, and would break the matching sub-range
    /// counts [`intra_node_update_ranges`] guarantees.
    fn push(&mut self, new_ranges: Vec<RangeMatch>) {
        if new_ranges.len() > 1 {
            if !self.current_range.is_zero() {
                let finished = std::mem::replace(&mut self.current_range, RangeMatch::zero());
                self.ranges.push(finished);
            }
            self.ranges.extend(new_ranges);
            return;
        }
        for new_range in new_ranges {
            // Two updates a blank apart are two words renamed (`int largest` -> `long biggest`),
            // which the `Minimal` paintings mark apart, the blank left alone.
            // Under every preset when a line break parts them (`local total` and `total=` on
            // the next row).
            let words_apart = new_range.operation == TextOperation::Update
                && self.current_range.operation == TextOperation::Update
                && !new_range.source.extends(&self.current_range.source)
                && (!self.options.interior_whitespace || {
                    // A range ending its row ends at the next row's column 0.
                    let current = &self.current_range.source;
                    let last_row = if current.end_column == 0 && current.end_row > current.start_row
                    {
                        current.end_row - 1
                    } else {
                        current.end_row
                    };
                    new_range.source.start_row != last_row
                });
            let dissolved = std::mem::take(&mut self.next_move_dissolved)
                && new_range.operation == TextOperation::Move;
            // Two moved pieces of a construct gone on both sides (a dictionary entry become an
            // argument) a blank apart are two moves under `Minimal`, the blank left alone
            // (`settings-example-swift`).
            let moves_apart = !self.options.interior_whitespace
                && dissolved
                && self.current_move_dissolved
                && new_range.operation == TextOperation::Move
                && self.current_range.operation == TextOperation::Move
                && !new_range.source.extends(&self.current_range.source)
                && new_range.source.start_row == self.current_range.source.end_row;
            if !words_apart
                && !moves_apart
                && new_range.extends(
                    &self.current_range,
                    &self.source_text,
                    &self.destination_text,
                )
            {
                self.current_range.extend_into(&new_range);
                self.current_move_dissolved = dissolved;
            } else {
                self.current_move_dissolved = dissolved;
                if !self.current_range.is_zero() {
                    let finished = std::mem::replace(&mut self.current_range, RangeMatch::zero());
                    self.ranges.push(finished);
                }
                self.current_range = new_range;
            }
        }
    }

    /// An `Identical`-mapped node paints `Identical` where the sequential flow puts it and `Move`
    /// where its position says it relocated. Only an `Identical` result advances the anchor.
    /// The [`RowPair`] of `source_row` and `destination_row`, built only when the last one was of
    /// other rows.
    fn row_pair(&mut self, source_row: usize, destination_row: usize) -> std::rc::Rc<RowPair> {
        if let Some(pair) = &self.row_pair
            && pair.rows == (source_row, destination_row)
        {
            return pair.clone();
        }
        let pair = std::rc::Rc::new(RowPair::new(
            &self.source_text,
            &self.destination_text,
            source_row,
            destination_row,
        ));
        self.row_pair = Some(pair.clone());
        pair
    }

    fn identical_or_move(
        &mut self,
        node: Node<'a>,
        destination_node: Node<'a>,
        reason: ASTMappingReason,
    ) -> RangeMatch {
        let s = TextRange::from_treesitter_range(node.range(), &self.source_columns);
        let d =
            TextRange::from_treesitter_range(destination_node.range(), &self.destination_columns);
        // A node ending its row ends at `(row + 1, 0)`; the geometry below reads it on its row.
        let s_on_its_row = on_its_row(&s, &self.source_columns);
        let d_on_its_row = on_its_row(&d, &self.destination_columns);

        // A column change means a relocation (e.g. reindented into a new block); a row-only shift
        // is an unrelated edit above. A multi-row node landing before the anchor crossed earlier
        // content: a sibling reorder, which otherwise paints nothing at all. So did a named node
        // that opens its row on both sides and lands rows above the anchor: two declarations
        // swapped (`font-size` and `font-weight`, `settings-example-css`). Other sub-line tokens
        // are exempt because imperfect
        // matching can pair a `}` with an earlier twin.
        let crossed_backwards = (s.end_row > s.start_row
            && (d.start_row, d.start_column)
                < (
                    self.last_non_move_range.start_row,
                    self.last_non_move_range.start_column,
                ))
            || (node.is_named()
                && d.start_row < self.last_non_move_range.start_row
                && starts_its_row(&self.source_text, &s)
                && starts_its_row(&self.destination_text, &d));
        // A multi-row node still on its own starting row was pushed right by an edit earlier on
        // that row; only its first row moved (`cpp-add-const-correctness`). Single-row nodes, and
        // multi-row nodes that also changed rows (a block moved into a new `if`), still count.
        //
        // "Its own starting row" means content, not index: an insertion above can also push it
        // down (`rust-adding-a-variable-and-test-with-comments`). Under both presets this holds
        // when the node stays in the construct that held it (its parent is paired with its
        // partner's parent), every row after its first reads the same, indentation included, and
        // its first row's tail is unchanged: a block whose `if` condition shrank from three rows
        // to one (`rust-rustdesk-rustdesk-actual-logic-change-in-io-loop-medium-sized-file`), a
        // closure pushed down a row with an edit before it. The `Extended` paintings leave such a
        // body alone wherever it shifted (`cpp-mongodb-mongo-add-and-rename`,
        // `java-genymobile-scrcpy-switch-from-three-exceptions-to-one`); `rust-add-if`, whose `if`
        // moves into a new `else`, fails the parent test and stays a `Move`. A node that ends its
        // row by its newline is single-row here (`s_on_its_row`), so a trailing comment slid by an
        // edit before it is still [`RenderOptions::paint_displaced_moves`]'s.
        //
        // Without `paint_displaced_moves` (`MINIMAL`) the older, looser test applies too: every
        // row shifted by the same count, the end column held, the first row's tail unchanged.
        let displaced_beside_an_edit_on_its_first_row = (!self.options.paint_displaced_moves
            && d.end_row as i64 - s.end_row as i64 == d.start_row as i64 - s.start_row as i64
            && s.end_column == d.end_column
            && node_first_row_tail_untouched(&self.row_pair(s.start_row, d.start_row), &s, &d))
            || (s_on_its_row.is_none()
                && self.parents_paired(node, destination_node)
                && later_rows_read_the_same(&self.source_text, &self.destination_text, &s, &d)
                && node_first_row_tail_untouched(&self.row_pair(s.start_row, d.start_row), &s, &d));
        // Under [`RenderOptions::paint_resized_moves`] a node ending its row by its newline is no
        // multi-row node: `age` in `"age", age` joined onto `return person_new(name, age);`, both
        // rows index 7, moved on both sides (`settings-example-c`). Without it the looser reading
        // stays, which the `Minimal` paintings share, and the move shows on one side at most.
        let shifted_within_its_own_line = s.end_row > s.start_row
            && (!self.options.paint_resized_moves || s_on_its_row.is_none())
            && (s.start_row == d.start_row || displaced_beside_an_edit_on_its_first_row);
        // Likewise a single-row node slid sideways by an edit beside it on its row (`int x` in
        // `process(int x)` -> `process(const int x)`). A node inside the rewritten part of the row
        // keeps `Move` (`function fetchData(` in `typescript-async-await`). Reindented nodes are
        // excluded so they still reach `paint_reindent_only_moves`. Under `MINIMAL` the row index
        // may differ, since `node_untouched_on_its_row` compares the rows' content. Under
        // `EXTENDED` it may differ when the two rows also open on the same text past their
        // indentation, so they read as one row an edit above pushed down: without that head, a
        // shared tail is a call relocated into another statement (`return f(x);` -> `y = f(x);`,
        // `java-defects4j-codec-6-base64inputstream`), which the `Extended` paintings mark moved.
        //
        // Under `EXTENDED` a closing bracket whose opening bracket moved keeps `Move`: a pair
        // shares its fate (`text_painting_findings.md` rule 2), and `calculateArea(w, h)` ->
        // `shape.area()` leaves the `)` in an untouched tail although its call moved
        // (`kotlin-refactor-function`).
        let shifted_by_an_edit_beside_it = s_on_its_row.is_some()
            && (s.start_row == d.start_row
                || !self.options.paint_displaced_moves
                || rows_share_a_head(
                    self.source_text.row(s.start_row).unwrap_or_default(),
                    self.destination_text.row(d.start_row).unwrap_or_default(),
                )
                || ((d.start_row, d.start_column)
                    >= (
                        self.last_non_move_range.start_row,
                        self.last_non_move_range.start_column,
                    )
                    && self.parents_paired(node, destination_node)
                    && self.rows_begin_with_partners(s.start_row, d.start_row)
                    && {
                        let indentation = |row: &str| row.len() - row.trim_start().len();
                        indentation(self.source_text.row(s.start_row).unwrap_or_default())
                            == indentation(
                                self.destination_text.row(d.start_row).unwrap_or_default(),
                            )
                    }))
            && node_untouched_on_its_row(
                &self.row_pair(s.start_row, d.start_row),
                s_on_its_row.as_ref().unwrap_or(&s),
                d_on_its_row.as_ref().unwrap_or(&d),
                !self.options.paint_displaced_moves,
                !self
                    .source
                    .metadata
                    .language
                    .is_some_and(crate::code::language::indentation_is_syntax),
                self.source_is_before,
                self.parents_paired(node, destination_node),
            );
        // Under `MINIMAL`, a single-row node structurally in place is not a `Move`, whatever slid
        // it: still a child of its partner's parent, in sequence after the anchor, not wrapped
        // into a new statement or block ([`Self::wrapped_anew`]), and not on a row re-indented
        // whole ([`row_reindented`]) or a minified one. A renamed declarator before it (`int
        // first = area(..)` -> `long front = area(..)`) and arguments or a body joined onto one row
        // (`pack(\n name,\n);` -> `person_new(name, age);`) leave it where it was. A row's first
        // token on both sides is left to the reindent tests below, and on one side only when the
        // other row is not rewritten in front of it
        // ([`Self::preceded_on_its_row_by_a_removed_sibling`]). Not under `EXTENDED`, whose
        // paintings mark such displaced nodes moved: there the rule does worse. Under `MINIMAL`,
        // the worse cases are a rewritten `if` condition and calls restructured around a kept
        // fragment, which their paintings mark moved.
        // The row and anchor tests first: they read text, and the structural ones walk the tree.
        let in_place_in_its_construct = !self.options.paint_displaced_moves
            && s_on_its_row.is_some()
            && d_on_its_row.is_some()
            && [
                self.source_text.row(s.start_row),
                self.destination_text.row(d.start_row),
            ]
            .iter()
            .all(|row| row.unwrap_or_default().len() <= MAX_ROW_FOR_IN_PLACE_READING)
            && (d.start_row, d.start_column)
                >= (
                    self.last_non_move_range.start_row,
                    self.last_non_move_range.start_column,
                )
            && !row_reindented(
                self.source_text.row(s.start_row).unwrap_or_default(),
                self.destination_text.row(d.start_row).unwrap_or_default(),
            )
            && (self.parents_paired(node, destination_node)
                || self.wrapped_in_place(node, destination_node)
                || self.in_a_replaced_construct(node, destination_node)
                || self.wrapper_replaced(node, destination_node)
                || self.bracketed_in_place(node, destination_node)
                || self.anchors_paired(node, destination_node))
            && !self.wrapped_anew(node, destination_node)
            && match (
                starts_its_row(&self.source_text, &s),
                starts_its_row(&self.destination_text, &d),
            ) {
                (true, true) => false,
                (true, false) => !self.preceded_on_its_row_by_a_removed_sibling(
                    WalkSide::Destination,
                    destination_node,
                ),
                (false, true) => {
                    !self.preceded_on_its_row_by_a_removed_sibling(WalkSide::Source, node)
                }
                (false, false) => true,
            };
        let column_shift_is_meaningful = s.start_column != d.start_column
            && !shifted_within_its_own_line
            && !in_place_in_its_construct
            && !self.terminates_its_statement(node, destination_node)
            && !(self.options.paint_displaced_moves
                && self.parents_paired(node, destination_node)
                && self.opening_bracket_kept(node, destination_node))
            && (!shifted_by_an_edit_beside_it
                || (self.options.paint_displaced_moves
                    && (self.opening_bracket_moved(node)
                        || self.sole_survivor(node, destination_node))));
        // These reasons are verified pure reindents (see their solvers). Trusted by reason only:
        // position alone cannot tell a reindent from a relocation (`rust-add-if`).
        let known_pure_reindent = !self.options.paint_reindent_only_moves
            && matches!(
                reason,
                ASTMappingReason::NestedConditionCollapse | ASTMappingReason::WrapGrowth
            );
        // Ungated: a byte-identical body shifted only by a new heritage clause is never a `Move`
        // under either preset (`typescript-refactor-interface`).
        let known_pure_relocation = reason == ASTMappingReason::HeritageClauseGrowth;
        let operation = if !self.in_a_crossed_row(node)
            && ((!column_shift_is_meaningful && !crossed_backwards)
                || known_pure_reindent
                || known_pure_relocation)
        {
            self.last_non_move_range = d.clone();
            TextOperation::Identical
        } else {
            self.moved.insert(node.id());
            self.next_move_dissolved = self.parent_unpaired(WalkSide::Source, node)
                && self.parent_unpaired(WalkSide::Destination, destination_node);
            TextOperation::Move
        };
        RangeMatch {
            source: s,
            destination: d,
            operation,
        }
    }

    /// Whether `node` and `destination_node` are all that is left of their paired parents on one
    /// side: every other named child there is deleted or inserted, and the other parent holds
    /// nothing named besides. A value that lost its key in place, `d = 4` -> `4` in
    /// `{ w = 3, d = 4 }` -> `{ 3, 4 }` (`settings-example-lua`), is no longer where it was in its
    /// construct, which the `Extended` paintings mark moved even with the row's tail unchanged.
    fn sole_survivor(&self, node: Node<'a>, destination_node: Node<'a>) -> bool {
        if !node.is_named() || !self.parents_paired(node, destination_node) {
            return false;
        }
        let (Some(parent), Some(destination_parent)) = (
            self.parent(WalkSide::Source, node),
            self.parent(WalkSide::Destination, destination_node),
        ) else {
            return false;
        };
        let others = |parent: Node<'a>, keep: Node<'a>| -> Vec<Node<'a>> {
            let mut cursor = parent.walk();
            parent
                .named_children(&mut cursor)
                .filter(|child| child.id() != keep.id())
                .collect()
        };
        let removed = |child: &Node<'a>| {
            self.diff
                .mapping_for_node(&child.id())
                .is_none_or(|(mapped, _)| mapped == 0)
        };
        // One entry among others of its kind on its row: an alias dropped from a lone import
        // (`validator "gopkg.in/.."` -> `"gopkg.in/.."`, `go-gin-change-import`) or a modifier
        // added in front (`mod` -> `pub mod`) stays where it was.
        let row = parent.start_position().row;
        let among_entries = parent.parent().is_some_and(|list| {
            let mut cursor = list.walk();
            list.named_children(&mut cursor).any(|entry| {
                entry.id() != parent.id()
                    && entry.kind() == parent.kind()
                    && entry.start_position().row == row
            })
        });
        let (mine, theirs) = (
            others(parent, node),
            others(destination_parent, destination_node),
        );
        // The side that lost them: a key removed, never one added (`.a:hover` -> `.b, .a:hover`).
        let lost = if self.source_is_before {
            theirs.is_empty() && !mine.is_empty() && mine.iter().all(removed)
        } else {
            mine.is_empty() && !theirs.is_empty() && theirs.iter().all(removed)
        };
        among_entries && lost
    }

    /// Whether `node`'s parent on `side` has no partner.
    fn parent_unpaired(&self, side: WalkSide, node: Node<'a>) -> bool {
        self.parent(side, node).is_some_and(|parent| {
            self.diff
                .mapping_for_node(&parent.id())
                .is_none_or(|(mapped_id, _)| mapped_id == 0)
        })
    }

    /// Whether `node`'s parent is mapped to `destination_node`'s parent: the node stayed in the
    /// construct that holds it, rather than relocating into another one.
    fn parents_paired(&self, node: Node<'a>, destination_node: Node<'a>) -> bool {
        let (Some(parent), Some(destination_parent)) = (
            self.parent(WalkSide::Source, node),
            self.parent(WalkSide::Destination, destination_node),
        ) else {
            return false;
        };
        self.diff
            .mapping_for_node(&parent.id())
            .is_some_and(|(mapped_id, _)| mapped_id == destination_parent.id())
    }

    /// Whether the first token of source row `source_row` and that of destination row
    /// `destination_row` are paired with each other: the rows open on the same construct, renamed
    /// or not (`int first` -> `long front`), rather than one gaining a word in front of it (`func
    /// f` -> `public func f`, `swift-swiftlang-swift-insert-only`; `function` -> `async function`,
    /// `typescript-async-await`), which the paintings mark the rest of the row moved for.
    fn rows_begin_with_partners(&self, source_row: usize, destination_row: usize) -> bool {
        fn first_leaf<'t>(code: &'t Code, text: &SourceText, row: usize) -> Option<Node<'t>> {
            let line = text.row(row)?;
            let column = line.len() - line.trim_start().len();
            let point = Point { row, column };
            code.ast
                .as_ref()?
                .root_node()
                .descendant_for_point_range(point, point)
        }
        let (Some(source), Some(destination)) = (
            first_leaf(self.source, &self.source_text, source_row),
            first_leaf(self.destination, &self.destination_text, destination_row),
        ) else {
            return false;
        };
        self.diff
            .mapping_for_node(&source.id())
            .is_some_and(|(mapped_id, _)| mapped_id == destination.id())
    }

    /// Whether the nearest paired ancestors of `node` and of `destination_node`, every node
    /// between them and it unpaired, are paired with each other: the construct around the node
    /// was rewritten, but the node stayed in the one that holds it (`size.first` -> `size[0]` in
    /// `Rectangle(..)`'s arguments, `"name" to name` -> `Person(name, age)`).
    fn anchors_paired(&self, node: Node<'a>, destination_node: Node<'a>) -> bool {
        let paired = |id: usize| {
            self.diff
                .mapping_for_node(&id)
                .is_some_and(|(mapped_id, _)| mapped_id != 0)
        };
        // The anchor, and how many calls and statements the unpaired nodes below it hold.
        let anchor = |side: WalkSide, start: Node<'a>| {
            let mut current = self.parent(side, start)?;
            let (mut calls, mut statements) = (0, 0);
            while !paired(current.id()) {
                let kind = current.kind();
                calls += usize::from(kind.contains("call") || kind.contains("invocation"));
                // A new group gathering several values counts as a call: its values moved into
                // it (`int width = 3, height = 4` -> `int size[] = {3, 4}`, `settings-example-c`).
                calls += usize::from(
                    current.named_child_count() > 1
                        && current.start_position().row == current.end_position().row
                        && current
                            .child(0)
                            .is_some_and(|open| matches!(open.kind(), "(" | "[" | "{"))
                        && !kind.contains("argument")
                        && !kind.contains("parameter"),
                );
                statements += usize::from(kind.contains("statement") || kind.contains("block"));
                current = self.parent(side, current)?;
            }
            Some((current.id(), calls, statements))
        };
        // A value wrapped into a call or out of one (`numbers[0]` -> `max(numbers)`,
        // `python-refactoring`), or lifted out of a statement (`return n * 2` -> `n => n * 2`,
        // `javascript-refactor-arrow-func`), moved: the paintings mark it so.
        anchor(WalkSide::Source, node)
            .zip(anchor(WalkSide::Destination, destination_node))
            .is_some_and(|((a, a_calls, a_statements), (b, b_calls, b_statements))| {
                a_calls == b_calls
                    && a_statements == b_statements
                    && self
                        .diff
                        .mapping_for_node(&a)
                        .is_some_and(|(mapped_id, _)| mapped_id == b)
            })
    }

    /// Whether one of `node` and `destination_node` gained or lost a bracket group of its own
    /// on one row, right inside its partner's parent: `size.1` -> `size[1]` in a macro's token
    /// tree (`settings-example-rust`), where the `1` moved into a new `[1]` but stayed where it
    /// was in the construct around it.
    fn bracketed_in_place(&self, node: Node<'a>, destination_node: Node<'a>) -> bool {
        let unpaired = |id: usize| {
            self.diff
                .mapping_for_node(&id)
                .is_none_or(|(mapped_id, _)| mapped_id == 0)
        };
        let paired_with = |a: usize, b: usize| {
            self.diff
                .mapping_for_node(&a)
                .is_some_and(|(mapped_id, _)| mapped_id == b)
        };
        let group = |wrapper: Node| {
            wrapper.start_position().row == wrapper.end_position().row
                && wrapper
                    .child(0)
                    .is_some_and(|open| matches!(open.kind(), "(" | "[" | "{"))
        };
        let (Some(parent), Some(destination_parent)) = (
            self.parent(WalkSide::Source, node),
            self.parent(WalkSide::Destination, destination_node),
        ) else {
            return false;
        };
        let wrapped = |wrapper: Node<'a>, side: WalkSide, other_parent: Node<'a>| {
            unpaired(wrapper.id())
                && group(wrapper)
                && self.parent(side, wrapper).is_some_and(|outer| {
                    if matches!(side, WalkSide::Source) {
                        paired_with(outer.id(), other_parent.id())
                    } else {
                        paired_with(other_parent.id(), outer.id())
                    }
                })
        };
        wrapped(destination_parent, WalkSide::Destination, parent)
            || wrapped(parent, WalkSide::Source, destination_parent)
    }

    /// Whether `node` and `destination_node` sit in a list rebracketed by another construct:
    /// `List.of(3, 4)` -> `{3, 4}`, `make_pair(3, 4)` -> `{3, 4}`, `(3, 4)` -> `[3, 4]`
    /// (`settings-example-java`, `-cpp`, `-csharp`). Both parents are unpaired and of different
    /// kinds, hold the same two or more named children paired pairwise in order, and the nearest
    /// paired ancestors above them are paired with each other (`List.of(..)` is two unpaired
    /// levels). Not one kind on both sides: `gen.writeObject(_value)` ->
    /// `ctxt.defaultSerializeValue(_value, gen)` is a call rewritten around its argument
    /// (`java-defects4j-jacksondatabind-97-pojonode`). Not one value kept alone: `numbers[0]` ->
    /// `max(numbers)` (`python-refactoring`) and `typeof payload` -> `isObject(payload)`
    /// (`javascript-axios-axios-real-small-change`) rewrite an expression around it, which
    /// paintings mark moved.
    fn wrapper_replaced(&self, node: Node<'a>, destination_node: Node<'a>) -> bool {
        let (Some(parent), Some(destination_parent)) = (
            self.parent(WalkSide::Source, node),
            self.parent(WalkSide::Destination, destination_node),
        ) else {
            return false;
        };
        let unpaired = |id: usize| {
            self.diff
                .mapping_for_node(&id)
                .is_none_or(|(mapped_id, _)| mapped_id == 0)
        };
        // The list survives whole: two or more named children, paired pairwise in order.
        let (mut cursor, mut destination_cursor) = (parent.walk(), destination_parent.walk());
        let items: Vec<Node> = parent.named_children(&mut cursor).collect();
        let destination_items: Vec<Node> = destination_parent
            .named_children(&mut destination_cursor)
            .collect();
        let contents_kept = items.len() >= 2
            && items.len() == destination_items.len()
            && items
                .iter()
                .zip(&destination_items)
                .all(|(item, destination_item)| {
                    self.diff
                        .mapping_for_node(&item.id())
                        .is_some_and(|(mapped_id, _)| mapped_id == destination_item.id())
                });
        // The nearest paired ancestor, every node between it and `node` unpaired.
        let anchor = |side: WalkSide, start: Node<'a>| {
            let mut current = start;
            loop {
                if !unpaired(current.id()) {
                    return Some(current.id());
                }
                current = self.parent(side, current)?;
            }
        };
        contents_kept
            && parent.kind() != destination_parent.kind()
            && unpaired(parent.id())
            && unpaired(destination_parent.id())
            && anchor(WalkSide::Source, parent)
                .zip(anchor(WalkSide::Destination, destination_parent))
                .is_some_and(|(a, b)| {
                    self.diff
                        .mapping_for_node(&a)
                        .is_some_and(|(mapped_id, _)| mapped_id == b)
                })
    }

    /// Whether `node` is a terminator (`;`) ending its row on both sides behind the statement it
    /// ended before: whatever reshaped the statement, its end stayed its end. `GROUP BY c.name;`
    /// -> `SELECT * FROM recent;` keeps the `;` of `CREATE VIEW` (`settings-example-sql`).
    fn terminates_its_statement(&self, node: Node<'a>, destination_node: Node<'a>) -> bool {
        // A terminator standing beside its statement at the top of the file, or ending a paired
        // statement that is one row on both sides (`List<Integer> size = List.of(3, 4);` ->
        // `int[] size = {3, 4};`, `settings-example-java`). One inside a statement that changed
        // shape (`return pack(\n..\n);` joined onto one row in C) moves with what it became.
        if node.kind() != ";" {
            return false;
        }
        let one_row = |n: Node| n.start_position().row == n.end_position().row;
        let in_a_kept_row_statement = match (node.parent(), destination_node.parent()) {
            (Some(parent), Some(destination_parent)) => {
                parent.parent().is_some()
                    && one_row(parent)
                    && one_row(destination_parent)
                    && parent.start_position().column == destination_parent.start_position().column
                    && !node.prev_sibling().is_some_and(|previous| {
                        // The token right before it moved: the terminator goes along.
                        let mut last = previous;
                        while let Some(child) = last.child(last.child_count().saturating_sub(1)) {
                            if self.moved.contains(&last.id()) {
                                break;
                            }
                            last = child;
                        }
                        self.moved.contains(&last.id())
                    })
                    && self
                        .diff
                        .mapping_for_node(&parent.id())
                        .is_some_and(|(mapped_id, _)| mapped_id == destination_parent.id())
            }
            _ => false,
        };
        if !in_a_kept_row_statement
            && node
                .parent()
                .is_some_and(|parent| parent.parent().is_some())
        {
            return false;
        }
        let ends_row = |text: &str, at: usize| {
            text[at..]
                .trim_start_matches([' ', '\t', '\r'])
                .chars()
                .next()
                .is_none_or(|c| c == '\n')
        };
        if !ends_row(&self.source.contents, node.end_byte())
            || !ends_row(&self.destination.contents, destination_node.end_byte())
        {
            return false;
        }
        let (Some(previous), Some(destination_previous)) =
            (node.prev_sibling(), destination_node.prev_sibling())
        else {
            return false;
        };
        self.diff
            .mapping_for_node(&previous.id())
            .is_some_and(|(mapped_id, _)| mapped_id == destination_previous.id())
    }

    /// Whether `node` sits in a construct replaced by one of another kind where it stood: the
    /// nearest paired ancestors on both sides, above one or more unpaired levels, are partners.
    /// `size.get(0)` -> `size[0]` keeps `size` and `0` (`settings-example-java`), which the
    /// `Minimal` paintings leave unmoved.
    fn in_a_replaced_construct(&self, node: Node<'a>, destination_node: Node<'a>) -> bool {
        let paired = |id: usize| {
            self.diff
                .mapping_for_node(&id)
                .and_then(|(mapped_id, _)| (mapped_id != 0).then_some(mapped_id))
        };
        let levels = MAX_REPLACED_LEVELS;
        // The nearest paired ancestor above at least one unpaired level.
        let nearest_paired = |side: WalkSide, start: Node<'a>| {
            let mut current = self.parent(side, start)?;
            for level in 0..=levels {
                if let Some(partner) = paired(current.id()) {
                    return (level > 0).then_some((current, partner));
                }
                current = self.parent(side, current)?;
            }
            None
        };
        let (Some((source_ancestor, partner)), Some((destination_ancestor, _))) = (
            nearest_paired(WalkSide::Source, node),
            nearest_paired(WalkSide::Destination, destination_node),
        ) else {
            return false;
        };
        if partner != destination_ancestor.id() {
            return false;
        }
        // Deeper than one level, a kept name must precede the node inside the replaced construct
        // on both sides (`size` of `size.get(0)` -> `size[0]`); one wrapped behind new code moved
        // (`numbers[0]` -> `max(numbers)`, `python-refactoring`).
        let depth = |side: WalkSide, start: Node<'a>, ancestor: Node<'a>| {
            let mut current = start;
            let mut depth = 0;
            while current.id() != ancestor.id() {
                depth += 1;
                let Some(parent) = self.parent(side, current) else {
                    return (depth, false);
                };
                current = parent;
            }
            (depth, true)
        };
        let kept_before = |side: WalkSide, start: Node<'a>, ancestor: Node<'a>| {
            let mut current = start;
            while let Some(parent) = self.parent(side, current) {
                // The paired ancestor's own children are outside the replaced construct.
                if parent.id() == ancestor.id() {
                    return false;
                }
                let mut sibling = current.prev_named_sibling();
                while let Some(previous) = sibling {
                    if paired(previous.id()).is_some() {
                        return true;
                    }
                    sibling = previous.prev_named_sibling();
                }
                current = parent;
            }
            false
        };
        let shallow = depth(WalkSide::Source, node, source_ancestor).0 <= 2
            && depth(
                WalkSide::Destination,
                destination_node,
                destination_ancestor,
            )
            .0 <= 2;
        shallow
            || (kept_before(WalkSide::Source, node, source_ancestor)
                && kept_before(
                    WalkSide::Destination,
                    destination_node,
                    destination_ancestor,
                ))
    }

    /// Whether `node` was wrapped where it stood into a new expression, or unwrapped out of one:
    /// its parent is paired with an ancestor of its partner, every level between them new, or the
    /// mirror image. `return { ... }` -> `return setmetatable({ ... }, Item)` leaves the table in
    /// its `return` (`settings-example-lua`), which the `Minimal` paintings leave unmoved.
    fn wrapped_in_place(&self, node: Node<'a>, destination_node: Node<'a>) -> bool {
        let paired = |id: usize| {
            self.diff
                .mapping_for_node(&id)
                .and_then(|(mapped_id, _)| (mapped_id != 0).then_some(mapped_id))
        };
        // `parent`'s partner, reached from `start` up through new levels only.
        let reached = |parent: Option<Node<'a>>, side: WalkSide, start: Node<'a>| {
            let Some(target) = parent.and_then(|p| paired(p.id())) else {
                return false;
            };
            let mut current = self.parent(side, start);
            for levels in 0..=MAX_WRAPPING_LEVELS {
                let Some(ancestor) = current else {
                    return false;
                };
                if ancestor.id() == target {
                    return levels > 0;
                }
                if paired(ancestor.id()).is_some() {
                    return false;
                }
                current = self.parent(side, ancestor);
            }
            false
        };
        reached(
            self.parent(WalkSide::Source, node),
            WalkSide::Destination,
            destination_node,
        ) || reached(
            self.parent(WalkSide::Destination, destination_node),
            WalkSide::Source,
            node,
        )
    }

    /// Whether a sibling before `node` on its row is deleted or inserted: the row was rewritten
    /// in front of it (`function fetchData(` -> `async function fetchData()`,
    /// `typescript-async-await`), rather than joined to the rows before it (`{\n return x;\n}` ->
    /// `{ return x; }`).
    fn preceded_on_its_row_by_a_removed_sibling(&self, side: WalkSide, node: Node<'a>) -> bool {
        let row = node.start_position().row;
        // A list item added in front, with its separator, is no rewrite of the row: `'active'`
        // behind an added `'ada@example.com', ` (`settings-example-sql`).
        let mut after_a_new_separator = false;
        for current in self.preceding_siblings(side, node) {
            if current.end_position().row < row {
                return false;
            }
            if !self
                .diff
                .mapping_for_node(&current.id())
                .is_some_and(|(mapped, _)| mapped != 0)
            {
                if current.kind() == "," {
                    after_a_new_separator = true;
                    continue;
                }
                if after_a_new_separator && current.is_named() {
                    after_a_new_separator = false;
                    continue;
                }
                return true;
            }
            after_a_new_separator = false;
        }
        false
    }

    /// Whether the after side of the pair `node`/`destination_node` sits inside a construct the
    /// after file inserted that opens its own row: it was wrapped into a new statement or block,
    /// as into a new `if` (`java-defects4j-jacksondatabind-10-anygetterwriter`), and moved with
    /// it. An inserted expression around it (`Map.of(..)` -> `new Person(..)`) does not count.
    fn wrapped_anew(&self, node: Node<'a>, destination_node: Node<'a>) -> bool {
        let (side, mut ancestor, text) = if self.source_is_before {
            (
                WalkSide::Destination,
                self.parent(WalkSide::Destination, destination_node),
                &self.destination_text,
            )
        } else {
            (
                WalkSide::Source,
                self.parent(WalkSide::Source, node),
                &self.source_text,
            )
        };
        while let Some(current) = ancestor {
            let start = current.start_position();
            let opens_its_row = text
                .row(start.row)
                .and_then(|row| row.get(..start.column))
                .is_some_and(|head| head.trim().is_empty());
            if opens_its_row
                && !self
                    .diff
                    .mapping_for_node(&current.id())
                    .is_some_and(|(mapped, _)| mapped != 0)
            {
                return true;
            }
            ancestor = self.parent(side, current);
        }
        false
    }

    /// Whether the changed `node`, mapped to `mapped_id`, is one of two neighbouring constructs
    /// that swapped places: a named construct opening its row on both sides, whose next or
    /// previous named sibling is paired with its partner's sibling on the other hand
    /// (`font-size: 1.25rem;` and `font-weight: bold;`, `settings-example-css`). The paintings
    /// mark both whole rows moved, their edits aside, so both walks name both.
    fn crossed_as_a_row(&self, node: Node<'a>, mapped_id: usize) -> Option<(TextRange, TextRange)> {
        if !node.is_named() || node.start_position().row != node.end_position().row {
            return None;
        }
        let destination_nodes = if self.source_is_before {
            &self.node_cache.after
        } else {
            &self.node_cache.before
        };
        let destination_node = destination_nodes.get(&mapped_id).copied()?;
        let s = TextRange::from_treesitter_range(node.range(), &self.source_columns);
        let d =
            TextRange::from_treesitter_range(destination_node.range(), &self.destination_columns);
        if destination_node.start_position().row != destination_node.end_position().row
            || !starts_its_row(&self.source_text, &s)
            || !starts_its_row(&self.destination_text, &d)
        {
            return None;
        }
        let partner_of = |sibling: Option<Node<'a>>| {
            let sibling = sibling?;
            let (partner, _) = self.diff.mapping_for_node(&sibling.id())?;
            Some(partner)
        };
        let id_of = |sibling: Option<Node<'a>>| sibling.map(|sibling| sibling.id());
        let swapped = (partner_of(node.next_named_sibling()).is_some()
            && partner_of(node.next_named_sibling())
                == id_of(destination_node.prev_named_sibling()))
            || (partner_of(node.prev_named_sibling()).is_some()
                && partner_of(node.prev_named_sibling())
                    == id_of(destination_node.next_named_sibling()));
        let on_its_row = |range: TextRange, node: Node| {
            TextRange::new(
                range.start_row,
                range.start_column,
                range.start_row,
                range.start_column + (node.end_byte() - node.start_byte()),
            )
        };
        swapped.then(|| (on_its_row(s, node), on_its_row(d, destination_node)))
    }

    /// Paints every byte of each swapped construct ([`Self::crossed_as_a_row`]) that no edit
    /// covers `Move`: the paintings mark the whole row moved, the text the walk leaves unpainted
    /// between its pieces (`rem` in `1.25rem` -> `1.5rem`) included.
    fn fill_crossed_rows(&mut self) {
        // `Extended` paints the row's indentation with it, as it does a reindented block's.
        if self.options.leading_whitespace {
            for (source, destination) in &mut self.crossed_extents {
                source.start_column = 0;
                destination.start_column = 0;
            }
        }
        let crossed_rows: rustc_hash::FxHashSet<usize> = self
            .crossed_extents
            .iter()
            .map(|(source, _)| source.start_row)
            .collect();
        for (source, destination) in std::mem::take(&mut self.crossed_extents) {
            let row = source.start_row;
            let on_row = |range: &TextRange| {
                let end = if range.end_row > row {
                    usize::MAX
                } else {
                    range.end_column
                };
                (range.start_column, end)
            };
            let mut covered: Vec<(usize, usize)> = Vec::new();
            let mut edits: Vec<usize> = Vec::new();
            self.ranges.retain_mut(|range| {
                if range.source.start_row != row || range.source.is_empty() {
                    return true;
                }
                let (from, to) = on_row(&range.source);
                if to <= source.start_column || from >= source.end_column {
                    return true;
                }
                if range.operation == TextOperation::Identical {
                    return false;
                }
                covered.push((from, to.min(source.end_column)));
                if range.operation != TextOperation::Move {
                    edits.push(from);
                }
                true
            });
            covered.sort_unstable();
            let first_edit = covered
                .iter()
                .filter(|range_match| {
                    !self.ranges.is_empty() && range_match.0 >= source.start_column
                })
                .map(|(from, _)| *from)
                .next();
            let mut at = source.start_column;
            let mut gaps = Vec::new();
            for (from, to) in covered
                .iter()
                .copied()
                .chain([(source.end_column, source.end_column)])
            {
                if from > at {
                    gaps.push((at, from));
                }
                at = at.max(to);
            }
            let line = self.source_text.row(row).unwrap_or_default().as_bytes();
            for (from, to) in gaps {
                // `Extended` gives the blank before an edit to the edit (` bold` -> ` bolder`).
                if self.options.interior_whitespace
                    && edits.contains(&to)
                    && line
                        .get(from..to)
                        .is_some_and(|gap| gap.iter().all(u8::is_ascii_whitespace))
                {
                    continue;
                }
                // Before the first edit the two sides line up from the start, after it from the end.
                let (destination_from, destination_to) = if first_edit.is_none_or(|edit| to <= edit)
                {
                    (
                        destination.start_column + (from - source.start_column),
                        destination.start_column + (to - source.start_column),
                    )
                } else {
                    (
                        destination
                            .end_column
                            .saturating_sub(source.end_column - from),
                        destination
                            .end_column
                            .saturating_sub(source.end_column - to),
                    )
                };
                self.ranges.push(RangeMatch {
                    source: TextRange::new(row, from, row, to),
                    destination: TextRange::new(
                        destination.start_row,
                        destination_from,
                        destination.start_row,
                        destination_to,
                    ),
                    operation: TextOperation::Move,
                });
            }
        }
        self.ranges.sort_by_key(|range| {
            (
                range.source.start_row,
                range.source.start_column,
                range.source.end_row,
                range.source.end_column,
            )
        });
        // One `Move` per run of touching pieces, so no piece reads as a lone `;` or space that
        // the display filters drop.
        let mut merged: Vec<RangeMatch> = Vec::with_capacity(self.ranges.len());
        for range in std::mem::take(&mut self.ranges) {
            if let Some(last) = merged.last_mut()
                && last.operation == TextOperation::Move
                && range.operation == TextOperation::Move
                && crossed_rows.contains(&last.source.start_row)
                && range.source.start_row == last.source.start_row
                && (last.source.end_row, last.source.end_column)
                    == (range.source.start_row, range.source.start_column)
                && last.destination.end_row == range.destination.start_row
            {
                last.source.end_row = range.source.end_row;
                last.source.end_column = range.source.end_column;
                last.destination.end_row = range.destination.end_row;
                last.destination.end_column = range.destination.end_column;
                continue;
            }
            merged.push(range);
        }
        self.ranges = merged;
    }

    /// Whether an ancestor of `node` on its row crossed ([`Self::crossed_as_a_row`]).
    fn in_a_crossed_row(&self, node: Node<'a>) -> bool {
        let row = node.start_position().row;
        let mut ancestor = self.parent(WalkSide::Source, node);
        while let Some(current) = ancestor
            && current.start_position().row == row
            && current.end_position().row == row
        {
            if self.rows_crossed.contains(&current.id()) {
                return true;
            }
            ancestor = self.parent(WalkSide::Source, current);
        }
        false
    }

    /// Whether `node` is a closing bracket whose opening bracket, the nearest earlier sibling of
    /// the matching kind, is paired and was not painted `Move`, when a fold joined the two onto one
    /// row: a pair shares its fate, so a closing bracket the fold pulled up stays where its
    /// construct is (`VALUES (\n  7,\n);` ->
    /// `VALUES (7, ..);`, `settings-example-sql`).
    fn opening_bracket_kept(&self, node: Node<'a>, destination_node: Node<'a>) -> bool {
        let opener = match node.kind() {
            ")" => "(",
            "]" => "[",
            "}" => "{",
            _ => return false,
        };
        let Some(candidate) = self
            .preceding_siblings(WalkSide::Source, node)
            .find(|candidate| candidate.kind() == opener)
        else {
            return false;
        };
        let Some((partner, _)) = self.diff.mapping_for_node(&candidate.id()) else {
            return false;
        };
        // The pair spans rows on one side only. Read from the before side, only a fold: the
        // before `)` of a split (`spy(instance)` -> `mock(\n..\n)`,
        // `java-defects4j-mockito-32-spyannotationengine`) stays a `Move`.
        let source_one_row = candidate.start_position().row == node.start_position().row;
        !self.moved.contains(&candidate.id())
            && self
                .preceding_siblings(WalkSide::Destination, destination_node)
                .find(|sibling| sibling.id() == partner)
                .is_some_and(|sibling| {
                    let destination_one_row =
                        sibling.start_position().row == destination_node.start_position().row;
                    source_one_row != destination_one_row
                        && !(self.source_is_before && source_one_row)
                })
    }

    /// Whether `node` is a closing bracket whose opening bracket, the nearest earlier sibling of
    /// the matching kind, was painted `Move`: a pair shares its fate, so the closing half moved
    /// too however untouched its row reads.
    fn opening_bracket_moved(&self, node: Node<'a>) -> bool {
        let opener = match node.kind() {
            ")" => "(",
            "]" => "[",
            "}" => "{",
            _ => return false,
        };
        self.preceding_siblings(WalkSide::Source, node)
            .find(|candidate| candidate.kind() == opener)
            .is_some_and(|candidate| self.moved.contains(&candidate.id()))
    }

    /// An `Update` node, split by [`intra_node_update_ranges`].
    fn update_ranges(&mut self, node: Node, destination_node: Node) -> Vec<RangeMatch> {
        let source_text = node
            .utf8_text(self.source.contents.as_bytes())
            .unwrap_or("");
        let destination_text = destination_node
            .utf8_text(self.destination.contents.as_bytes())
            .unwrap_or("");
        intra_node_update_ranges(
            &mut self.last_non_move_range,
            TextRange::from_treesitter_range(node.range(), &self.source_columns),
            TextSpan {
                text: source_text,
                start: node.start_position(),
                columns: &self.source_columns,
            },
            TextSpan {
                text: destination_text,
                start: destination_node.start_position(),
                columns: &self.destination_columns,
            },
            self.source_is_before,
            renamed_name(self.options, node.kind(), source_text, destination_text),
            narrowing(
                self.options,
                if is_mapping_key(node) {
                    MAPPING_KEY
                } else {
                    node.kind()
                },
                source_text,
                destination_text,
            ),
        )
    }

    /// A node whose own content ([`own_content`]) changed, e.g. a Rust `line_comment`, whose words
    /// belong to the node itself rather than to a leaf child. Split like an update when both sides'
    /// content is one gap; otherwise the whole node is an `Update`.
    fn own_content_update_ranges(&mut self, node: Node, destination_node: Node) -> Vec<RangeMatch> {
        match (own_content_span(node), own_content_span(destination_node)) {
            (Some((s_start, s_from, s_to)), Some((d_start, d_from, d_to))) => {
                // A gap between two children (an XML attribute value between its quotes) is the
                // whole of what changed: the delimiters stay unpainted even when nothing of the
                // text survived. A gap with a child on one side only (`1px`'s unit, a comment's
                // `//`) still paints the node whole, as the paintings do.
                // A number's unit kept beside it (`16px` -> `24px`) leaves the unit alone too,
                // but for whole words, which paint the number with its unit.
                let kept_unit = !self.options.whole_word_updates && {
                    let mut cursor = node.walk();
                    let children: Vec<Node> = node.children(&mut cursor).collect();
                    children.len() == 1
                        && children[0].kind() == "unit"
                        && self.diff.mapping_for_node(&children[0].id()).is_some_and(
                            |(_, mapping)| mapping.operation == ASTMappingOperation::Identical,
                        )
                };
                // So does a colour's `#` (`#444` -> `#333` replaces the digits,
                // `settings-example-css`).
                let kept_hash =
                    node.kind() == "color_value" && destination_node.kind() == "color_value";
                let whole = if (s_from > node.start_byte() && s_to < node.end_byte())
                    || kept_unit
                    || kept_hash
                {
                    let s_text = &self.source.contents[s_from..s_to];
                    let s_end = point_at_byte_offset(s_text, s_start, s_text.len());
                    text_range_from_points(s_start, s_end, &self.source_columns)
                } else {
                    TextRange::from_treesitter_range(node.range(), &self.source_columns)
                };
                intra_node_update_ranges(
                    &mut self.last_non_move_range,
                    whole,
                    TextSpan {
                        text: &self.source.contents[s_from..s_to],
                        start: s_start,
                        columns: &self.source_columns,
                    },
                    TextSpan {
                        text: &self.destination.contents[d_from..d_to],
                        start: d_start,
                        columns: &self.destination_columns,
                    },
                    self.source_is_before,
                    renamed_name(
                        self.options,
                        node.kind(),
                        &self.source.contents[s_from..s_to],
                        &self.destination.contents[d_from..d_to],
                    ),
                    narrowing(
                        self.options,
                        node.kind(),
                        &self.source.contents[s_from..s_to],
                        &self.destination.contents[d_from..d_to],
                    ),
                )
            }
            _ => vec![self.placed(node, TextOperation::Update)],
        }
    }

    /// Whether a non-leaf `Insert`/`Delete` node is a wholly new or removed content node, such as a
    /// comment split into a `//` leaf plus its own words, and so is painted by
    /// [`Self::own_gap_ranges`]. Descending would paint only the `//` (`rust-cost-optimization`).
    ///
    /// Three guards:
    ///
    /// * every child is a leaf, so nothing with real structure is re-decided here;
    /// * `is_content_node`, so a container gaining a child still descends;
    /// * a non-blank own gap. A node its children fully cover (a `"` / fragment / `"` string)
    ///   would take the multi-range bypass in [`Self::push`] and lose the whitespace merge with
    ///   its sibling, as in the spaces around `+` in `"Dividing " + a`.
    fn whole_content_prune(
        &self,
        node: Node,
        operation: &ASTMappingOperation,
    ) -> Option<TextOperation> {
        let operation = match operation {
            ASTMappingOperation::Insert => TextOperation::Insert,
            ASTMappingOperation::Delete => TextOperation::Delete,
            _ => return None,
        };
        let fires = node.child_count() > 0
            && is_content_node(node.kind())
            && node
                .children(&mut node.walk())
                .all(|c| c.child_count() == 0)
            && own_content_span(node)
                .is_some_and(|(_, from, to)| !self.source.contents[from..to].trim().is_empty());
        fires.then_some(operation)
    }

    /// The ranges of a [`Self::whole_content_prune`] node: its children and its non-blank gaps, in
    /// byte order. Built in one pass because the pre-order walk would visit the children after the
    /// gap was pushed, out of order, corrupting every later `last_non_move_range` anchor.
    fn own_gap_ranges(&mut self, node: Node, operation: TextOperation) -> Vec<RangeMatch> {
        let mut new_ranges = Vec::new();
        let mut pos = node.start_byte();
        let mut gap_start_point = node.start_position();
        let mut child_cursor = node.walk();
        for child in node.children(&mut child_cursor) {
            if child.start_byte() > pos {
                new_ranges.extend(self.gap_range(
                    pos,
                    child.start_byte(),
                    gap_start_point,
                    &operation,
                ));
            }
            new_ranges.push(self.placed(child, operation.clone()));
            pos = pos.max(child.end_byte());
            gap_start_point = child.end_position();
        }
        if node.end_byte() > pos {
            new_ranges.extend(self.gap_range(pos, node.end_byte(), gap_start_point, &operation));
        }
        new_ranges
    }

    /// The range for the gap text `from..to` starting at `start`, if it holds anything but
    /// whitespace.
    fn gap_range(
        &mut self,
        from: usize,
        to: usize,
        start: Point,
        operation: &TextOperation,
    ) -> Option<RangeMatch> {
        let gap_text = &self.source.contents[from..to];
        if gap_text.trim().is_empty() {
            return None;
        }
        let gap_end = point_at_byte_offset(gap_text, start, gap_text.len());
        Some(advance_and_build_range_with_source(
            &mut self.last_non_move_range,
            text_range_from_points(start, gap_end, &self.source_columns),
            operation.clone(),
        ))
    }
}

/// True if the single-row node at `s`/`d` lies wholly inside the common prefix or suffix of its two
/// rows, so the row's one edit is beside it. Columns are characters; a missing row reads as empty.
/// Two rows, one a side, as characters, with their common prefix and suffix: what
/// [`node_untouched_on_its_row`] and [`node_first_row_tail_untouched`] read about the rows of a
/// node and its counterpart.
///
/// Built once per row pair a walk meets ([`RangeWalk::row_pair`]), not once per node: every node
/// on a row reads the same pair, and rebuilding it per node is quadratic in a row's length. A
/// 16,384-element list on one line took 6.5 s under `EXTENDED` and 18 s under `MINIMAL` that way,
/// 0.1 s split one element a line.
struct RowPair {
    rows: (usize, usize),
    source: Vec<char>,
    destination: Vec<char>,
    /// Whether each row exists; a missing one reads as empty, and has no tail.
    present: (bool, bool),
    prefix: usize,
    /// The common suffix, not capped at the prefix.
    suffix: usize,
}

impl RowPair {
    fn new(
        source: &SourceText,
        destination: &SourceText,
        source_row: usize,
        destination_row: usize,
    ) -> Self {
        let chars = |text: &SourceText, row: usize| -> Option<Vec<char>> {
            text.row(row).map(|line| line.chars().collect())
        };
        let (source_chars, destination_chars) = (
            chars(source, source_row),
            chars(destination, destination_row),
        );
        let present = (source_chars.is_some(), destination_chars.is_some());
        let (source_chars, destination_chars) = (
            source_chars.unwrap_or_default(),
            destination_chars.unwrap_or_default(),
        );
        let prefix = source_chars
            .iter()
            .zip(destination_chars.iter())
            .take_while(|(a, b)| a == b)
            .count();
        let suffix = source_chars
            .iter()
            .rev()
            .zip(destination_chars.iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        RowPair {
            rows: (source_row, destination_row),
            source: source_chars,
            destination: destination_chars,
            present,
            prefix,
            suffix,
        }
    }
}

/// Whether only whitespace precedes `range` on its first row.
fn starts_its_row(text: &SourceText, range: &TextRange) -> bool {
    text.row(range.start_row)
        .and_then(|row| row.get(..range.start_column))
        .is_some_and(|head| head.trim().is_empty())
}

fn node_untouched_on_its_row(
    rows: &RowPair,
    s: &TextRange,
    d: &TextRange,
    // `!paint_displaced_moves`.
    read_rows_carrying_several_edits: bool,
    // Whether a re-indented row's head may be read past its indentation: not where indentation
    // is syntax, where a row moved into a block moved (`python-api-change`'s `try:`).
    read_past_indentation: bool,
    // Whether `s` is on the before side, which says which way a re-indented row went.
    source_is_before: bool,
    // Whether the node's parent is paired with its partner's ([`RangeWalk::parents_paired`]).
    stays_in_its_construct: bool,
) -> bool {
    let (source_row, destination_row) = (&rows.source, &rows.destination);
    let prefix = rows.prefix;
    let suffix = rows
        .suffix
        .min(source_row.len() - prefix)
        .min(destination_row.len() - prefix);
    let in_prefix = s.end_column <= prefix && d.end_column <= prefix;
    // The suffix is capped so it never overlaps the prefix, which can leave a node in a repeated
    // tail outside it (`f(a)` -> `f(a, a)`); under `MINIMAL` an identical tail from the node on
    // reads the same.
    // Uncapped when the prefix took only the node's own head: `'todo'` behind an added `'draft', `
    // (`settings-example-vim`) shares its opening `'` with the prefix, and sits in the row's
    // untouched tail all the same.
    let whole_suffix = rows.suffix <= source_row.len().min(destination_row.len())
        && s.start_column + rows.suffix >= source_row.len()
        && d.start_column + rows.suffix >= destination_row.len()
        && s.start_column < prefix;
    let in_suffix = (s.start_column + suffix >= source_row.len()
        && d.start_column + suffix >= destination_row.len())
        || whole_suffix
        || (read_rows_carrying_several_edits && node_first_row_tail_untouched(rows, s, d));
    // Under `MINIMAL` the head of a row indented deeper whole reads past the indentation:
    // `SELECT c.` in `SELECT c.name` -> `  SELECT c.full_name`, the query wrapped into a new
    // `WITH` (`settings-example-sql`), sits where it was on its row.
    let in_indented_prefix = read_rows_carrying_several_edits && read_past_indentation && {
        let indentation =
            |row: &[char]| row.iter().take_while(|c| **c == ' ' || **c == '\t').count();
        let (source_indent, destination_indent) =
            (indentation(source_row), indentation(destination_row));
        let shared = source_row[source_indent..]
            .iter()
            .zip(&destination_row[destination_indent..])
            .take_while(|(a, b)| a == b)
            .count();
        // Only a row indented deeper, wrapped into something new: one unwrapped out of its
        // construct moved (`options.closurePass = true;` out of an `if`,
        // `java-defects4j-closure-101-commandlinerunner`).
        (destination_indent > source_indent) == source_is_before
            && destination_indent != source_indent
            && s.start_column >= source_indent
            && d.start_column >= destination_indent
            && s.start_column - source_indent == d.start_column - destination_indent
            && s.end_column <= source_indent + shared
            && d.end_column <= destination_indent + shared
    };
    in_prefix
        || in_suffix
        || in_indented_prefix
        || (read_rows_carrying_several_edits
            && read_past_indentation
            && stays_in_its_construct
            && aligned_past_indentation(source_row, destination_row, s, d, source_is_before))
        // Same row index required: uniqueness places the node within each row but cannot say the
        // two rows are one row. A statement split in two whose unique call lands rows below is a
        // real `Move` (`java-defects4j-chart-25-statisticalbarrenderer`).
        || (read_rows_carrying_several_edits
            && s.start_row == d.start_row
            && row_was_edited_rather_than_rewritten(source_row, destination_row, prefix, suffix)
            && node_uniquely_placed_on_its_row(source_row, destination_row, s, d))
}

/// `range` as a span of one row, its end written `(row, row_len)` rather than `(row + 1, 0)`, or
/// `None` if it covers more than one row. `columns` holds each row's length in bytes.
fn on_its_row(range: &TextRange, columns: &[usize]) -> Option<TextRange> {
    if range.end_row == range.start_row {
        return Some(range.clone());
    }
    let row_len = *columns.get(range.start_row)?;
    (range.end_row == range.start_row + 1 && range.end_column == 0).then(|| {
        TextRange::new(
            range.start_row,
            range.start_column,
            range.start_row,
            row_len,
        )
    })
}

/// Whether every row of a multi-row node after its first reads the same on both sides, indentation
/// included: the node's body did not move, only its first row's position did.
fn later_rows_read_the_same(
    source: &SourceText,
    destination: &SourceText,
    s: &TextRange,
    d: &TextRange,
) -> bool {
    if s.end_row - s.start_row != d.end_row - d.start_row || s.end_column != d.end_column {
        return false;
    }
    (1..=s.end_row - s.start_row).all(|offset| {
        let (Some(source_row), Some(destination_row)) = (
            source.row(s.start_row + offset),
            destination.row(d.start_row + offset),
        ) else {
            return false;
        };
        if offset == s.end_row - s.start_row {
            source_row.get(..s.end_column) == destination_row.get(..d.end_column)
        } else {
            source_row == destination_row
        }
    })
}

/// The widest row the structural in-place reading in [`RangeWalk::identical_or_move`] trusts. A
/// minified or one-line stylesheet reflowed against its expanded form is painted moved
/// (`css-wordpress-wordpress-minified`, `css-wordpress-wordpress-one-line-to-multi-line`): the
/// reflow, not an edit beside it, is the change there.
const MAX_ROW_FOR_IN_PLACE_READING: usize = 120;

/// True if two rows open on the same text but are indented differently: one row moved into or
/// out of a construct, and everything on it moved with it (`python-api-change`'s call wrapped in
/// a `try:`). Rows that open differently were joined or split instead.
fn row_reindented(source_row: &str, destination_row: &str) -> bool {
    let indentation = |row: &str| row.len() - row.trim_start().len();
    let (source, destination) = (source_row.trim_start(), destination_row.trim_start());
    let prefix = source
        .bytes()
        .zip(destination.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let ends_a_word = |row: &str| {
        !word(row.as_bytes()[prefix - 1]) || row.as_bytes().get(prefix).is_none_or(|&b| !word(b))
    };
    indentation(source_row) != indentation(destination_row)
        && source.as_bytes()[..prefix].iter().any(|&b| word(b))
        && ends_a_word(source)
        && ends_a_word(destination)
}

/// True if two rows open on the same text past their indentation.
fn rows_share_a_head(source_row: &str, destination_row: &str) -> bool {
    let prefix = source_row
        .bytes()
        .zip(destination_row.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    let indentation = |row: &str| row.len() - row.trim_start().len();
    prefix > indentation(source_row).max(indentation(destination_row))
}

/// True if the two rows read as one edited row rather than one row replaced by another: the
/// changes are bounded on both sides by unchanged text, and the unchanged head is more than
/// indentation. Uniqueness alone would call `function fetchData(` untouched in
/// `typescript-async-await`, where nothing else on the row survived.
///
/// A row whose middle was rewritten between a real head and tail still passes
/// (`javascript-add-event-listener`, which paints the displaced `handleClick` moved). Separating
/// it would take a share-of-the-row threshold, a tuned sweep rather than a structural rule.
fn row_was_edited_rather_than_rewritten(
    source_row: &[char],
    destination_row: &[char],
    prefix: usize,
    suffix: usize,
) -> bool {
    let indentation = |row: &[char]| row.iter().take_while(|c| c.is_whitespace()).count();
    suffix > 0 && prefix > indentation(source_row).max(indentation(destination_row))
}

/// Whether a node on a row indented deeper whole (the before side's row wrapped into something
/// new) is paired with itself by a character diff of the two rows past their indentation: it sat
/// between the row's edits, where it was (`" id="` between `day` -> `date` and `plan` ->
/// `scheme` on a `<p>` wrapped into a new `<section>`, `settings-example-vue`). Under `Minimal`
/// such a row is edited in place, as [`node_untouched_on_its_row`]'s indented prefix reads its
/// head; only while the node stays in its construct, since an expression pulled out of a call
/// onto a row of its own moved (`cpp-mongodb-mongo-test-changes`).
fn aligned_past_indentation(
    source_row: &[char],
    destination_row: &[char],
    s: &TextRange,
    d: &TextRange,
    source_is_before: bool,
) -> bool {
    if s.start_row != s.end_row
        || d.start_row != d.end_row
        || source_row.len() > MAX_ROW_FOR_UNIQUENESS_SCAN
        || destination_row.len() > MAX_ROW_FOR_UNIQUENESS_SCAN
    {
        return false;
    }
    let indentation = |row: &[char]| row.iter().take_while(|c| **c == ' ' || **c == '\t').count();
    let (source_indent, destination_indent) =
        (indentation(source_row), indentation(destination_row));
    if (destination_indent > source_indent) != source_is_before
        || destination_indent == source_indent
        || s.start_column < source_indent
        || d.start_column < destination_indent
        || s.end_column - s.start_column != d.end_column - d.start_column
    {
        return false;
    }
    let codes = |row: &[char]| row.iter().map(|c| *c as u64).collect::<Vec<u64>>();
    let Some(pairs) = crate::diff::apted::myers_lcs(
        &codes(&source_row[source_indent..]),
        &codes(&destination_row[destination_indent..]),
        MAX_ROW_FOR_UNIQUENESS_SCAN,
    ) else {
        return false;
    };
    let (from, to) = (
        s.start_column - source_indent,
        d.start_column - destination_indent,
    );
    let length = s.end_column - s.start_column;
    let Ok(at) = pairs.binary_search(&(from, to)) else {
        return false;
    };
    (0..length).all(|k| pairs.get(at + k) == Some(&(from + k, to + k)))
}

/// How many unpaired levels [`RangeWalk::in_a_replaced_construct`] climbs on each side: an index
/// `range.1` -> `range[1]` sits under one in Swift's before tree and several in its after tree
/// (`settings-example-swift`). Past one, a kept name must precede the node in the construct.
/// Without the kept-name test the pairing reads worse.
const MAX_REPLACED_LEVELS: usize = 4;

/// How many new levels [`RangeWalk::wrapped_in_place`] reads between a node and its old parent's
/// partner: a call and its argument list, or a few such.
const MAX_WRAPPING_LEVELS: usize = 3;

/// The longest row [`node_uniquely_placed_on_its_row`] scans; the scan is quadratic, and rows
/// tens of thousands of characters wide are minified or broken files, not code a reader diffs.
const MAX_ROW_FOR_UNIQUENESS_SCAN: usize = 2_000;

/// True if the node's text is the same on both sides and occurs exactly once on each row, at the
/// node's own columns. Reads rows carrying more than one edit, which the prefix/suffix test cannot
/// (`void printVector(std::vector<int> vec)` gaining both `const ` and `&`).
///
/// Uniqueness is what makes this a reading rather than a guess, the standard
/// [`crate::diff::solve_orphaned_leaves`] also uses: if the text repeats on the row, "it stayed"
/// and "it swapped with its twin" both fit the bytes, so this declines.
fn node_uniquely_placed_on_its_row(
    source_row: &[char],
    destination_row: &[char],
    s: &TextRange,
    d: &TextRange,
) -> bool {
    if source_row.len() > MAX_ROW_FOR_UNIQUENESS_SCAN
        || destination_row.len() > MAX_ROW_FOR_UNIQUENESS_SCAN
    {
        return false;
    }
    let (Some(text), Some(other)) = (
        source_row.get(s.start_column..s.end_column),
        destination_row.get(d.start_column..d.end_column),
    ) else {
        return false;
    };
    if text.is_empty() || text != other {
        return false;
    }
    fn only_occurrence_of(row: &[char], text: &[char]) -> Option<usize> {
        let mut found = None;
        for (at, window) in row.windows(text.len()).enumerate() {
            if window == text {
                if found.is_some() {
                    return None;
                }
                found = Some(at);
            }
        }
        found
    }
    only_occurrence_of(source_row, text) == Some(s.start_column)
        && only_occurrence_of(destination_row, text) == Some(d.start_column)
}

/// True if a multi-row node's first-row tail, from its start column to the end of the line, is
/// identical on both sides, so the row's edit sits before it. The multi-row counterpart of
/// [`node_untouched_on_its_row`]'s suffix case.
///
/// `rows` is the pair of the two nodes' start rows. Two tails are equal when they are as long and
/// the rows' common suffix covers them, which needs no copy of either.
fn node_first_row_tail_untouched(rows: &RowPair, s: &TextRange, d: &TextRange) -> bool {
    debug_assert_eq!(rows.rows, (s.start_row, d.start_row));
    let (source_len, destination_len) = (rows.source.len(), rows.destination.len());
    rows.present.0
        && rows.present.1
        && s.start_column <= source_len
        && d.start_column <= destination_len
        && source_len - s.start_column == destination_len - d.start_column
        && rows.suffix >= source_len - s.start_column
}

/// The range for a node with no destination counterpart (not `Identical`, not `Move`): advances
/// `last_non_move_range` to its right limit and anchors the destination there.
fn advance_and_build_range(
    last_non_move_range: &mut TextRange,
    node: Node,
    columns: &[usize],
    operation: TextOperation,
) -> RangeMatch {
    advance_and_build_range_with_source(
        last_non_move_range,
        TextRange::from_treesitter_range(node.range(), columns),
        operation,
    )
}

/// [`advance_and_build_range`] for a span that is not a whole node.
fn advance_and_build_range_with_source(
    last_non_move_range: &mut TextRange,
    source_range: TextRange,
    operation: TextOperation,
) -> RangeMatch {
    *last_non_move_range = last_non_move_range.right_limit();
    RangeMatch {
        source: source_range,
        destination: last_non_move_range.clone(),
        operation,
    }
}

/// Interleaves the other side's insertions into `source_ranges` as `Delete` placeholders. An
/// inserted node does not exist in the source tree, so this is what makes the two lists symmetric.
fn merge_ranges(
    source_ranges: &[RangeMatch],
    destination_ranges: &[RangeMatch],
) -> Vec<RangeMatch> {
    let mut result = Vec::new();

    let mut i = 0;
    let mut j = 0;

    while i < source_ranges.len() {
        while j < destination_ranges.len()
            && destination_ranges[j].operation == TextOperation::Insert
        {
            result.push(RangeMatch {
                source: destination_ranges[j].destination.clone(),
                destination: destination_ranges[j].source.clone(),
                operation: TextOperation::Delete,
            });
            j += 1;
        }

        result.push(source_ranges[i].clone());

        i += 1;
        j += 1;
    }

    result
}

/// Rows a range covers, as `line_operations` counts them: an end column of 0 excludes the end row.
/// Never zero.
fn rows_covered(range: &TextRange) -> usize {
    let end_row = if range.end_column == 0 {
        range.end_row
    } else {
        range.end_row + 1
    };
    end_row.saturating_sub(range.start_row).max(1)
}

/// True if `inner` lies wholly inside `outer`.
fn range_contains(outer: &TextRange, inner: &TextRange) -> bool {
    (outer.start_row, outer.start_column) <= (inner.start_row, inner.start_column)
        && (inner.end_row, inner.end_column) <= (outer.end_row, outer.end_column)
}

/// Makes the two sides agree on which matched pair relocated, by believing whichever side blames
/// fewer rows.
///
/// `crossed_backwards` asks about each walk's own order, so on a reorder the two walks can name
/// different pairs: moving one import below five, the before walk flags the five and the after
/// walk flags the one. The intersection is empty, losing the reorder, and the union paints all
/// six. One line past five is one move, so the smaller account of the disagreeing pairs wins and
/// the other side is rewritten to match. Agreed pairs are never touched.
///
/// Under [`RenderOptions::paint_resized_moves`] a pair is agreed when the other side has any
/// `Move` nested either way with its destination: the walks decompose one subtree differently, and
/// treating extents a few columns apart as a conflict withdraws a correct claim with nothing to
/// promote in its place.
///
/// Limits: the verdict is per file, not per reorder, so of two opposite reorders the minority one
/// is decided wrongly; and a counterpart is found by exact extent only, so one that is not found
/// stays unpainted rather than being invented.
fn reconcile_moves(before: &mut [RangeMatch], after: &mut [RangeMatch], options: RenderOptions) {
    use rustc_hash::FxHashMap as HashMap;

    let key = |r: &TextRange| (r.start_row, r.start_column, r.end_row, r.end_column);
    let index_of = |ranges: &[RangeMatch]| -> HashMap<(usize, usize, usize, usize), usize> {
        let mut map = HashMap::default();
        for (index, range_match) in ranges.iter().enumerate() {
            if range_match.source.is_empty() {
                continue;
            }
            map.entry(key(&range_match.source)).or_insert(index);
        }
        map
    };
    let before_index = index_of(before);
    let after_index = index_of(after);

    // `(index, counterpart's index on the other side)` for every `Move` whose counterpart is not
    // also a `Move`.
    let disagreements = |side: &[RangeMatch],
                         other: &[RangeMatch],
                         other_index: &HashMap<(usize, usize, usize, usize), usize>|
     -> Vec<(usize, Option<usize>)> {
        side.iter()
            .enumerate()
            .filter(|(_, range_match)| {
                range_match.operation == TextOperation::Move && !range_match.destination.is_empty()
            })
            .filter_map(|(index, range_match)| {
                match other_index.get(&key(&range_match.destination)).copied() {
                    Some(other_index) if other[other_index].operation == TextOperation::Move => {
                        None
                    }
                    // `rust-next-font-imports-generator`: both walks call a de-indented chain
                    // `Move` over extents four columns apart. `None if`, not `_ if`: an
                    // `Identical` range at this exact extent is the counterpart to promote.
                    None if options.paint_resized_moves
                        && other.iter().any(|other| {
                            other.operation == TextOperation::Move
                                && !other.source.is_empty()
                                && (range_contains(&range_match.destination, &other.source)
                                    || range_contains(&other.source, &range_match.destination))
                        }) =>
                    {
                        None
                    }
                    counterpart => Some((index, counterpart)),
                }
            })
            .collect()
    };

    let before_disagreed = disagreements(before, after, &after_index);
    let after_disagreed = disagreements(after, before, &before_index);
    if before_disagreed.is_empty() && after_disagreed.is_empty() {
        return;
    }

    let blamed_rows = |ranges: &[RangeMatch], disagreed: &[(usize, Option<usize>)]| -> usize {
        disagreed
            .iter()
            .map(|&(index, _)| rows_covered(&ranges[index].source))
            .sum()
    };
    let before_rows = blamed_rows(before, &before_disagreed);
    let after_rows = blamed_rows(after, &after_disagreed);

    // Ties go to the before side: arbitrary, but fixed so the result is a function of the input.
    let (winner, loser) = if before_rows <= after_rows {
        (&before_disagreed, &mut *after)
    } else {
        (&after_disagreed, &mut *before)
    };

    // The loser's claims are withdrawn: their counterparts on the winning side are `Identical`.
    for &(index, _) in if before_rows <= after_rows {
        &after_disagreed
    } else {
        &before_disagreed
    } {
        loser[index].operation = TextOperation::Identical;
    }
    // ...and the winner's counterparts painted, so a `Move` leads to a highlighted node. None of
    // them was a `Move`, so none was just withdrawn.
    for &(_, counterpart) in winner {
        if let Some(counterpart) = counterpart {
            loser[counterpart].operation = TextOperation::Move;
        }
    }
}

/// Both sides' walks, reconciled but not yet merged ([`merge_ranges`]): the form an embedded
/// layer's ranges are spliced into its host's walks in.
fn plain_ranges(
    before: &Code,
    after: &Code,
    diff: &ASTDiff,
    node_cache: &NodeCache,
    options: RenderOptions,
) -> (Vec<RangeMatch>, Vec<RangeMatch>) {
    let (before_embedded, after_embedded) = embedded_ranges(before, after, diff, options);
    let mut before_ranges = walk_ranges(
        before,
        after,
        diff,
        node_cache,
        true,
        options,
        &before_embedded,
    );
    let mut after_ranges = walk_ranges(
        after,
        before,
        diff,
        node_cache,
        false,
        options,
        &after_embedded,
    );
    reconcile_moves(&mut before_ranges, &mut after_ranges, options);
    (before_ranges, after_ranges)
}

/// Each side's ranges for every embedded layer of `diff` (`diff::embedded`), keyed by host node
/// id: the layer's own walks, built from its own diff and text, projected into the host files
/// through the decoded text's byte maps.
///
/// A source range loses any newline it ends on before it is projected: the renderer never paints
/// a line break, and an escaped one (`\n`) would otherwise be painted as two visible characters.
fn embedded_ranges(
    before: &Code,
    after: &Code,
    diff: &ASTDiff,
    options: RenderOptions,
) -> (
    HashMap<usize, Vec<RangeMatch>>,
    HashMap<usize, Vec<RangeMatch>>,
) {
    let mut before_map = HashMap::default();
    let mut after_map = HashMap::default();
    if diff.embedded.is_empty() {
        return (before_map, after_map);
    }
    let before_starts = line_starts(&before.contents);
    let after_starts = line_starts(&after.contents);
    for layer in &diff.embedded {
        // A plain-text layer has no trees: it is painted as a file without a grammar is.
        let (inner_before, inner_after) = if layer.before.ast.is_none() || layer.after.ast.is_none()
        {
            text_layer_ranges(layer, options)
        } else {
            let node_cache = NodeCache::build(&layer.before, &layer.after);
            plain_ranges(
                &layer.before,
                &layer.after,
                &layer.diff,
                &node_cache,
                options,
            )
        };
        let before_side = Projection {
            inner: &layer.before.contents,
            inner_starts: line_starts(&layer.before.contents),
            offsets: &layer.before_offsets,
            outer_starts: &before_starts,
        };
        let after_side = Projection {
            inner: &layer.after.contents,
            inner_starts: line_starts(&layer.after.contents),
            offsets: &layer.after_offsets,
            outer_starts: &after_starts,
        };
        let project = |ranges: Vec<RangeMatch>, source: &Projection, destination: &Projection| {
            ranges
                .into_iter()
                .map(|range_match| RangeMatch {
                    source: source.range(&range_match.source, true),
                    destination: destination.range(&range_match.destination, false),
                    operation: range_match.operation,
                })
                .collect::<Vec<_>>()
        };
        let (before_ranges, after_ranges) = (
            project(inner_before, &before_side, &after_side),
            project(inner_after, &after_side, &before_side),
        );
        let (before_ranges, after_ranges) = (
            interpolations_keep_their_delimiters(before_ranges, &before.contents, &after.contents),
            interpolations_keep_their_delimiters(after_ranges, &after.contents, &before.contents),
        );
        let (before_ranges, after_ranges) = (
            grown_interpolations_realigned(before_ranges, &before.contents, &after.contents),
            grown_interpolations_realigned(after_ranges, &after.contents, &before.contents),
        );
        before_map.insert(layer.before_id, before_ranges);
        after_map.insert(layer.after_id, after_ranges);
    }
    (before_map, after_map)
}

/// `ranges` (one side's projected layer ranges) with an interpolation that grew or shrank at its
/// end realigned: the layer reads an interpolation as filler, so `${total}` -> `${totalArea}` is
/// the first eight bytes kept and four added after them, `rea}` (`settings-example-javascript`).
/// An `Insert`/`Delete` ending on the `}` of an interpolation that the `Identical` range before it
/// opens is painted from the two interpolations' texts instead: the bytes past their common prefix
/// and suffix, `Area`.
fn grown_interpolations_realigned(
    ranges: Vec<RangeMatch>,
    source: &str,
    destination: &str,
) -> Vec<RangeMatch> {
    let source_lines: Vec<&str> = source.split('\n').collect();
    let destination_lines: Vec<&str> = destination.split('\n').collect();
    let opens = ["${", "#{", "\\(", "{"];
    let close_of = |open: &str| if open == "\\(" { ')' } else { '}' };
    // The interpolation `line[open_at..]` opens: its end past the close, if it closes on the row.
    let interpolation_end = |line: &str, open_at: usize, open: &str| -> Option<usize> {
        let close = close_of(open);
        let inner = line.get(open_at + open.len()..)?;
        let mut depth = 0usize;
        for (offset, c) in inner.char_indices() {
            match c {
                '{' | '(' => depth += 1,
                _ if c == close && depth == 0 => return Some(open_at + open.len() + offset + 1),
                '}' | ')' => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        None
    };
    let mut result = ranges.clone();
    let mut extra = Vec::new();
    for (index, range) in ranges.iter().enumerate() {
        if !matches!(
            range.operation,
            TextOperation::Insert | TextOperation::Delete
        ) {
            continue;
        }
        let r = &range.source;
        if r.start_row != r.end_row || r.start_column == r.end_column {
            continue;
        }
        let Some(line) = source_lines.get(r.start_row) else {
            continue;
        };
        let Some(kept_index) = ranges.iter().position(|other| {
            other.operation == TextOperation::Identical
                && other.source.end_row == r.start_row
                && other.source.end_column == r.start_column
                && other.source.start_row == r.start_row
        }) else {
            continue;
        };
        let kept = &ranges[kept_index];
        let Some(kept_text) = line.get(kept.source.start_column..kept.source.end_column) else {
            continue;
        };
        // The last opening delimiter in the kept text.
        let Some((open_offset, open)) = opens
            .iter()
            .filter_map(|open| kept_text.rfind(*open).map(|at| (at, *open)))
            .max_by_key(|(at, open)| (*at, open.len()))
        else {
            continue;
        };
        let open_at = kept.source.start_column + open_offset;
        if interpolation_end(line, open_at, open) != Some(r.end_column) {
            continue;
        }
        let d = &kept.destination;
        if d.start_row != d.end_row {
            continue;
        }
        let Some(other_line) = destination_lines.get(d.start_row) else {
            continue;
        };
        let other_open_at = d.start_column + open_offset;
        if other_line.get(other_open_at..other_open_at + open.len()) != Some(open) {
            continue;
        }
        let Some(other_end) = interpolation_end(other_line, other_open_at, open) else {
            continue;
        };
        let (a, b) = (
            &line.as_bytes()[open_at..r.end_column],
            &other_line.as_bytes()[other_open_at..other_end],
        );
        let prefix = a.iter().zip(b).take_while(|(x, y)| x == y).count();
        let shortest = a.len().min(b.len());
        let suffix = a
            .iter()
            .rev()
            .zip(b.iter().rev())
            .take_while(|(x, y)| x == y)
            .count()
            .min(shortest - prefix);
        if a.len() <= b.len() || prefix + suffix != b.len() {
            continue;
        }
        let row = r.start_row;
        let (changed_from, changed_to) = (open_at + prefix, r.end_column - suffix);
        let other_at = other_open_at + prefix;
        result[kept_index].source.end_column = changed_from;
        result[kept_index].destination.end_column = other_at;
        result[index].source = TextRange::new(row, changed_from, row, changed_to);
        result[index].destination = TextRange::new(d.start_row, other_at, d.start_row, other_at);
        extra.push(RangeMatch {
            source: TextRange::new(row, changed_to, row, r.end_column),
            destination: TextRange::new(d.start_row, other_at, d.start_row, other_at + suffix),
            operation: TextOperation::Identical,
        });
    }
    result.extend(extra);
    result
}

/// `ranges` (one side's projected layer ranges) with each `Update` of one whole interpolation for
/// another split around their shared delimiters: a layer reads an interpolation as filler, so a
/// renamed `${total}` -> `${totalArea}` is one changed run, but its `${` and `}` are kept code
/// around the renamed name (`settings-example-javascript`, `#{..}` in Ruby, `{..}` in a Python
/// f-string, `\(..)` in Swift, the `$` of a bare `$name`).
fn interpolations_keep_their_delimiters(
    ranges: Vec<RangeMatch>,
    source: &str,
    destination: &str,
) -> Vec<RangeMatch> {
    let text = |contents: &str, range: &TextRange| -> Option<String> {
        if range.start_row != range.end_row {
            return None;
        }
        let row = contents.split('\n').nth(range.start_row)?;
        row.get(range.start_column..range.end_column)
            .map(str::to_string)
    };
    // The opening and closing delimiter lengths of an interpolation's text.
    let delimiters = |text: &str| -> Option<(usize, usize)> {
        // A bare `$name` (shell, Perl, Kotlin): the `$` is kept, the name renamed, as Marko
        // ruled for `$total` -> `$total_area` and `$largest` -> `$biggest`
        // (`settings-example-bash`).
        if text.len() > 1
            && text.starts_with('$')
            && text[1..].chars().all(|c| c.is_alphanumeric() || c == '_')
        {
            return Some((1, 0));
        }
        let open = ["${", "#{", "\\(", "{"]
            .iter()
            .find(|open| text.starts_with(**open))?
            .len();
        let close = if text.starts_with("\\(") { ")" } else { "}" };
        (text.len() > open + close.len() && text.ends_with(close)).then_some((open, close.len()))
    };
    let mut result = Vec::with_capacity(ranges.len());
    for range in ranges {
        let split = (range.operation == TextOperation::Update)
            .then(|| {
                let (s, d) = (
                    text(source, &range.source)?,
                    text(destination, &range.destination)?,
                );
                let (open, close) = delimiters(&s)?;
                (delimiters(&d)? == (open, close) && s[..open] == d[..open])
                    .then_some((open, close))
            })
            .flatten();
        let Some((open, close)) = split else {
            result.push(range);
            continue;
        };
        let (s, d) = (&range.source, &range.destination);
        let piece = |source_from: usize,
                     source_to: usize,
                     destination_from: usize,
                     destination_to: usize,
                     operation: TextOperation| RangeMatch {
            source: TextRange::new(s.start_row, source_from, s.start_row, source_to),
            destination: TextRange::new(d.start_row, destination_from, d.start_row, destination_to),
            operation,
        };
        result.push(piece(
            s.start_column,
            s.start_column + open,
            d.start_column,
            d.start_column + open,
            TextOperation::Identical,
        ));
        result.push(piece(
            s.start_column + open,
            s.end_column - close,
            d.start_column + open,
            d.end_column - close,
            TextOperation::Update,
        ));
        result.push(piece(
            s.end_column - close,
            s.end_column,
            d.end_column - close,
            d.end_column,
            TextOperation::Identical,
        ));
    }
    result
}

/// A plain-text layer's ranges, by its tokens: a class list class by class, other text by
/// [`text_layer_diff`].
pub fn text_layer_ranges(
    layer: &crate::diff::embedded::EmbeddedDiff,
    options: RenderOptions,
) -> (Vec<RangeMatch>, Vec<RangeMatch>) {
    let (before, after) = (&layer.before.contents, &layer.after.contents);
    match layer.tokens {
        crate::diff::embedded::TextTokens::Classes => class_list_diff(before, after, options)
            .unwrap_or_else(|| text_layer_diff_with_options(before, after, options)),
        crate::diff::embedded::TextTokens::Lines => {
            text_layer_diff_with_options(before, after, options)
        }
    }
}

/// Byte offset of each row's first byte.
fn line_starts(text: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(text.match_indices('\n').map(|(at, _)| at + 1))
        .collect()
}

/// One side of an embedded layer: its decoded text and how it maps into the host file.
struct Projection<'a> {
    inner: &'a str,
    inner_starts: Vec<usize>,
    offsets: &'a [usize],
    outer_starts: &'a [usize],
}

impl Projection<'_> {
    /// `range`, in the decoded text's rows and columns, in the host file's.
    fn range(&self, range: &TextRange, trim_newline: bool) -> TextRange {
        let start = self.inner_offset(range.start_row, range.start_column);
        let mut end = self
            .inner_offset(range.end_row, range.end_column)
            .max(start);
        if trim_newline {
            let bytes = self.inner.as_bytes();
            while end > start && matches!(bytes[end - 1], b'\n' | b'\r') {
                end -= 1;
            }
        }
        let (start_row, start_column) = self.outer_point(start);
        let (end_row, end_column) = self.outer_point(end);
        TextRange::new(start_row, start_column, end_row, end_column)
    }

    fn inner_offset(&self, row: usize, column: usize) -> usize {
        match self.inner_starts.get(row) {
            Some(&row_start) => (row_start + column).min(self.inner.len()),
            None => self.inner.len(),
        }
    }

    fn outer_point(&self, inner_offset: usize) -> (usize, usize) {
        let offset = crate::diff::embedded::project_offset(self.offsets, inner_offset);
        let row = self
            .outer_starts
            .partition_point(|&row_start| row_start <= offset)
            .saturating_sub(1);
        (row, offset - self.outer_starts[row])
    }
}

impl TextDiff {
    /// [`Self::from_with_options`] under [`RenderOptions::EXTENDED`], for callers with no opinion
    /// on the construction-time options.
    pub fn from(before: &Code, after: &Code, diff: &ASTDiff, node_cache: &NodeCache) -> Self {
        Self::from_with_options(before, after, diff, node_cache, RenderOptions::EXTENDED)
    }

    /// Builds both sides' ranges under `options`. Only the construction-time options are read
    /// here; the rest filter a built list in [`ranges_for_options`], so each preset whose
    /// construction-time options differ needs its own `TextDiff`.
    pub fn from_with_options(
        before: &Code,
        after: &Code,
        diff: &ASTDiff,
        node_cache: &NodeCache,
        options: RenderOptions,
    ) -> Self {
        let (before_ranges_plain, after_ranges_plain) =
            plain_ranges(before, after, diff, node_cache, options);

        let mut before_ranges = merge_ranges(&before_ranges_plain, &after_ranges_plain);
        let mut after_ranges = merge_ranges(&after_ranges_plain, &before_ranges_plain);
        let before_breaks =
            new_line_breaks::removed_line_break_indentation(before, after, diff, node_cache);
        before_ranges = trailing_whitespace::merged_cutting_moves(
            new_line_breaks::without_indentation_runs(before_ranges, &before.contents),
            before_breaks,
        );
        let after_breaks =
            new_line_breaks::new_line_break_indentation(before, after, diff, node_cache);
        after_ranges = trailing_whitespace::merged_by_position(
            new_line_breaks::without_indentation_runs(after_ranges, &after.contents),
            after_breaks,
        );
        if options.whole_identifier_updates {
            glued_words::glued_words_as_updates(
                &mut before_ranges,
                &mut after_ranges,
                before,
                after,
            );
        }
        if options.interior_whitespace {
            let before_blanks = updates_beside_added_words(
                &before_ranges,
                &before.contents,
                &after_ranges,
                &after.contents,
            );
            let after_blanks = updates_beside_added_words(
                &after_ranges,
                &after.contents,
                &before_ranges,
                &before.contents,
            );
            widen_to_blanks(&mut before_ranges, before_blanks);
            widen_to_blanks(&mut after_ranges, after_blanks);
        }
        if options.changed_trailing_whitespace {
            let (before_extra, after_extra) =
                trailing_whitespace::changed_trailing_whitespace(&before.contents, &after.contents);
            before_ranges = trailing_whitespace::merged_by_position(
                trailing_whitespace::without_trailing_runs(before_ranges, &before.contents),
                before_extra,
            );
            after_ranges = trailing_whitespace::merged_by_position(
                trailing_whitespace::without_trailing_runs(after_ranges, &after.contents),
                after_extra,
            );
        }

        if options.leading_whitespace {
            before_ranges = reindented_moves::split_reindented_moves(
                before_ranges,
                &before.contents,
                &after.contents,
                true,
            );
            after_ranges = reindented_moves::split_reindented_moves(
                after_ranges,
                &after.contents,
                &before.contents,
                false,
            );
            // Where indentation is syntax, `syntax_indentation` paints it.
            if !after
                .metadata
                .language
                .is_some_and(crate::code::language::indentation_is_syntax)
            {
                after_ranges = reindented_moves::split_reindented_rows(
                    after_ranges,
                    &after.contents,
                    &before.contents,
                );
            }
        }

        let (before_runs, after_runs) =
            syntax_indentation::syntax_indentation_runs(before, after, diff, node_cache);
        before_ranges = trailing_whitespace::merged_by_position(before_ranges, before_runs);
        after_ranges = trailing_whitespace::merged_by_position(after_ranges, after_runs);

        Self {
            before_ranges,
            after_ranges,
        }
    }

    /// All ranges of `side` (0 is before, anything else after).
    pub fn all(&self, side: usize) -> Vec<RangeMatch> {
        if side == 0 {
            return self.before_ranges.clone();
        }
        self.after_ranges.clone()
    }
}

/// Each update of `ranges` that `blanks` names (by its start) starts at its blank instead.
fn widen_to_blanks(ranges: &mut [RangeMatch], blanks: Vec<RangeMatch>) {
    for blank in blanks {
        let starts_there = |range: &&mut RangeMatch| {
            range.operation == TextOperation::Update
                && (range.source.start_row, range.source.start_column)
                    == (blank.source.end_row, blank.source.end_column)
        };
        if let Some(range) = ranges.iter_mut().find(starts_there) {
            range.source.start_column = blank.source.start_column;
        }
    }
}

/// The blank before each one-row `Update` of `ranges` whose counterpart follows a word added or
/// removed on the other side, painted `Update`: there the blank before the counterpart goes with
/// it ([`render_options::fill_whitespace_between_painted`]), and the update is painted alike on
/// both sides. `let largest` -> `let mut biggest` paints ` largest` as ` biggest` is
/// (`settings-example-rust`). Only a single blank after a kept token, mid-row.
fn updates_beside_added_words(
    ranges: &[RangeMatch],
    text: &str,
    other_ranges: &[RangeMatch],
    other_text: &str,
) -> Vec<RangeMatch> {
    let lines: Vec<&str> = text.split('\n').collect();
    let other_lines: Vec<&str> = other_text.split('\n').collect();
    let one_blank_after_a_token = |line: &str, column: usize| {
        column >= 2
            && line.as_bytes().get(column - 1) == Some(&b' ')
            && !line.as_bytes()[column - 2].is_ascii_whitespace()
    };
    let painted_at = |ranges: &[RangeMatch], row: usize, column: usize| {
        ranges.iter().any(|range| {
            range.operation != TextOperation::Identical
                && range.operation != TextOperation::NotYetSet
                && (range.source.start_row, range.source.start_column) <= (row, column)
                && (row, column) < (range.source.end_row, range.source.end_column)
        })
    };
    let mut blanks = Vec::new();
    for range in ranges {
        let r = &range.source;
        if range.operation != TextOperation::Update || r.start_row != r.end_row {
            continue;
        }
        // An update's destination is only where it lands; its counterpart is the other side's
        // first update from there that lands back on this row.
        let landing = &range.destination;
        let Some(d) = other_ranges
            .iter()
            .filter(|other| {
                other.operation == TextOperation::Update
                    && other.source.start_row == landing.start_row
                    && other.source.end_row == landing.start_row
                    && other.source.start_column >= landing.start_column
                    && other.destination.start_row == r.start_row
            })
            .map(|other| &other.source)
            .min_by_key(|source| source.start_column)
        else {
            continue;
        };
        let (Some(line), Some(other_line)) = (lines.get(r.start_row), other_lines.get(d.start_row))
        else {
            continue;
        };
        if !one_blank_after_a_token(line, r.start_column)
            || painted_at(ranges, r.start_row, r.start_column - 1)
            || !one_blank_after_a_token(other_line, d.start_column)
        {
            continue;
        }
        // The word before the counterpart, added or removed, itself after a blank mid-row.
        let word_end = d.start_column - 1;
        let added = other_ranges.iter().find(|other| {
            matches!(
                other.operation,
                TextOperation::Insert | TextOperation::Delete
            ) && other.source.end_row == d.start_row
                // The walk may have given it the blank after it already.
                && (other.source.end_column == word_end || other.source.end_column == d.start_column)
                && other.source.start_row == d.start_row
                && other.source.start_column < word_end
        });
        let Some(added) = added else { continue };
        if !one_blank_after_a_token(other_line, added.source.start_column)
            || other_line[..word_end].ends_with(',')
            // Not a bracket, as `[String:` of a replaced type (`settings-example-swift`).
            || other_line[added.source.start_column..]
                .chars()
                .next()
                .is_none_or(|c| matches!(c, '(' | '[' | '{' | '<'))
        {
            continue;
        }
        blanks.push(RangeMatch {
            source: TextRange::new(r.start_row, r.start_column - 1, r.start_row, r.start_column),
            destination: TextRange::new(d.start_row, word_end, d.start_row, d.start_column),
            operation: TextOperation::Update,
        });
    }
    blanks
}

#[cfg(test)]
mod tests;
