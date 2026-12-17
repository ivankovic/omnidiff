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

//! The line-level diff for files without a tree-sitter grammar.

use crate::diff::text_range::TextRange;

use super::RenderOptions;
use super::render_options::{RangeMatch, TextOperation};
use super::{common_prefix_byte_len, common_suffix_byte_len};

/// The edit distance past which `myers_lcs` gives up and the whole file counts as replaced. Its
/// memory and work are quadratic in this only when the files really differ that much; an ordinary
/// edit stops at its actual distance. Far above `apted::common::FALLBACK_MAX_EDIT`, which bounds a
/// residual subtree forest rather than whole-file lines.
pub(crate) const PLAIN_TEXT_MAX_EDIT: usize = 10_000;

/// A line diff (Myers LCS over hashed lines) for files with no grammar, returning
/// `(before_ranges, after_ranges)` in the shape of [`super::TextDiff::all`], plus the ranges of
/// trailing whitespace that changed (`trailing_whitespace`). Built under
/// [`RenderOptions::MINIMAL`]'s construction-time options: changes narrowed to the characters that
/// differ, and never a `Move`. [`plain_text_line_diff_with_options`] builds under a preset's.
///
/// Rows in a hunk that read as one row rewritten are diffed word by word ([`row_ranges`]) instead
/// of rendering as a delete plus an insert.
pub fn plain_text_line_diff(before: &str, after: &str) -> (Vec<RangeMatch>, Vec<RangeMatch>) {
    plain_text_line_diff_with_options(before, after, RenderOptions::MINIMAL)
}

/// [`plain_text_line_diff`] honouring `options`' construction-time options, as the product renders
/// a pair with no grammar under each preset: see [`row_ranges`].
pub fn plain_text_line_diff_with_options(
    before: &str,
    after: &str,
    options: RenderOptions,
) -> (Vec<RangeMatch>, Vec<RangeMatch>) {
    plain_text_line_diff_with_max_edit(before, after, PLAIN_TEXT_MAX_EDIT, options)
}

/// [`plain_text_line_diff_with_options`] with the edit-distance cap as a parameter, so tests can
/// reach the give-up path cheaply.
pub(crate) fn plain_text_line_diff_with_max_edit(
    before: &str,
    after: &str,
    max_edit: usize,
    options: RenderOptions,
) -> (Vec<RangeMatch>, Vec<RangeMatch>) {
    let before_lines: Vec<&str> = before.lines().collect();
    let after_lines: Vec<&str> = after.lines().collect();
    // Paired on the rows' contents without their trailing whitespace, not through
    // `line_diff_core`, which the matching pipeline shares: a row that changed only after its last
    // visible character is the same row, and its trailing whitespace is a range of its own that
    // `ranges_for_options` keeps only under `RenderOptions::changed_trailing_whitespace`.
    let trimmed_hashes = |lines: &[&str]| -> Vec<u64> {
        hash_lines(&lines.iter().map(|line| line.trim_end()).collect::<Vec<_>>())
    };
    let pairs = crate::diff::apted::myers_lcs(
        &trimmed_hashes(&before_lines),
        &trimmed_hashes(&after_lines),
        max_edit,
    );
    match pairs {
        Some(pairs) => {
            let (before_ranges, after_ranges) =
                build_line_ranges(&before_lines, &after_lines, &pairs, options);
            let (before_extra, after_extra) =
                super::trailing_whitespace::changed_trailing_whitespace(before, after);
            (
                super::trailing_whitespace::merged_by_position(
                    super::trailing_whitespace::without_trailing_runs(before_ranges, before),
                    before_extra,
                ),
                super::trailing_whitespace::merged_by_position(
                    super::trailing_whitespace::without_trailing_runs(after_ranges, after),
                    after_extra,
                ),
            )
        }
        None => {
            let before_line_count = before.lines().count();
            let after_line_count = after.lines().count();
            whole_file_replaced(before_line_count, after_line_count)
        }
    }
}

/// The matched lines of a line diff, shared by [`plain_text_line_diff`] and the matching pipeline.
pub struct LineDiffCore {
    /// Matched `(before_row, after_row)` pairs, ascending in both.
    pub pairs: Vec<(usize, usize)>,
    pub before_line_count: usize,
    pub after_line_count: usize,
}

/// What kind of change a whole-file line diff is. Licenses a delete-free or insert-free resolver
/// downstream, so a class must never claim less than what changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WholeFileClass {
    /// No lines changed at all.
    Identical,
    /// Every before-line is matched (nothing deleted); at least one after-line is new.
    InsertOnly,
    /// Every after-line is matched (nothing inserted); at least one before-line is gone.
    DeleteOnly,
    /// Both insertions and deletions, or `myers_lcs` gave up: nothing safe can be licensed.
    Mixed,
}

impl LineDiffCore {
    pub fn whole_file_class(&self) -> WholeFileClass {
        let has_delete = self.pairs.len() < self.before_line_count;
        let has_insert = self.pairs.len() < self.after_line_count;
        match (has_delete, has_insert) {
            (false, false) => WholeFileClass::Identical,
            (true, false) => WholeFileClass::DeleteOnly,
            (false, true) => WholeFileClass::InsertOnly,
            (true, true) => WholeFileClass::Mixed,
        }
    }
}

/// [`LineDiffCore::whole_file_class`] at `PLAIN_TEXT_MAX_EDIT`; `Mixed` when `myers_lcs` gives up.
pub fn whole_file_text_class(before: &str, after: &str) -> WholeFileClass {
    match line_diff_core(before, after, PLAIN_TEXT_MAX_EDIT) {
        Some(core) => core.whole_file_class(),
        None => WholeFileClass::Mixed,
    }
}

/// The diff of an embedded text layer (`diff::embedded`): [`plain_text_line_diff`] for text of
/// several lines, [`plain_text_token_diff`] for one line, where a line diff can only paint one span
/// from the first change to the last.
pub fn text_layer_diff(before: &str, after: &str) -> (Vec<RangeMatch>, Vec<RangeMatch>) {
    text_layer_diff_with_options(before, after, RenderOptions::MINIMAL)
}

/// [`text_layer_diff`] under `options`: with [`RenderOptions::whole_word_updates`] a changed run
/// of one line is painted whole, words and all, rather than narrowed to the characters that
/// differ.
pub fn text_layer_diff_with_options(
    before: &str,
    after: &str,
    options: RenderOptions,
) -> (Vec<RangeMatch>, Vec<RangeMatch>) {
    if before.contains('\n') || after.contains('\n') {
        return plain_text_line_diff(before, after);
    }
    token_diff(
        before,
        after,
        options.whole_word_updates || options.whole_pair_updates,
    )
    .map(|(ranges, _)| (ranges.before, ranges.after))
    .unwrap_or_else(|| plain_text_line_diff(before, after))
}

/// How many separate edits [`plain_text_token_diff`] finds between two one-line texts: changed
/// runs with unchanged text between them that holds both whitespace and something else. Changes
/// with only a word or punctuation between them are one edit to a reader - `3.0.2` -> `4.0.0` is a
/// version bump, `swc-napi` -> `napi-bindings` one renamed word - and so are changes that keep only
/// the spaces between them (`Did you mean` -> `The most similar command`), however many tokens
/// they touch. `None` past `PLAIN_TEXT_MAX_EDIT`.
pub fn token_edit_count(before: &str, after: &str) -> Option<usize> {
    token_diff(before, after, false).map(|(_, edits)| edits)
}

/// A token diff of two one-line texts: Myers LCS over tokens - a run of letters, digits and `_`, a
/// run of whitespace, or any other single character - so that two edits far apart in one long line
/// (`'  no' ... '  yes'` -> `'--no---' ... '--yes--'`) are painted apart, with the text between
/// them `Identical`. A changed run between kept tokens is one `Update` of the characters that
/// differ when neither side of it is empty or only whitespace; otherwise its sides are a `Delete`
/// and an `Insert`, since whitespace replaced by `--` is not that whitespace edited. `None` past
/// `PLAIN_TEXT_MAX_EDIT`.
pub fn plain_text_token_diff(
    before: &str,
    after: &str,
) -> Option<(Vec<RangeMatch>, Vec<RangeMatch>)> {
    token_diff(before, after, false).map(|(ranges, _)| (ranges.before, ranges.after))
}

/// [`plain_text_token_diff`]'s ranges, and how many separate edits they hold.
fn token_diff(before: &str, after: &str, whole: bool) -> Option<(TokenRanges, usize)> {
    let (before_tokens, after_tokens) = (tokens(before), tokens(after));
    let hashes = |text: &str, tokens: &[(usize, usize)]| {
        let spelled: Vec<&str> = tokens.iter().map(|&(from, to)| &text[from..to]).collect();
        hash_lines(&spelled)
    };
    let pairs = crate::diff::apted::myers_lcs(
        &hashes(before, &before_tokens),
        &hashes(after, &after_tokens),
        PLAIN_TEXT_MAX_EDIT,
    )?;
    // Runs of kept tokens, `(before index, after index, length)`, then a sentinel at both ends.
    let mut kept: Vec<(usize, usize, usize)> = Vec::new();
    for &(b, a) in &pairs {
        match kept.last_mut() {
            Some((kb, ka, length)) if *kb + *length == b && *ka + *length == a => *length += 1,
            _ => kept.push((b, a, 1)),
        }
    }
    kept.push((before_tokens.len(), after_tokens.len(), 0));
    let byte = |tokens: &[(usize, usize)], index: usize, text: &str| {
        tokens.get(index).map_or(text.len(), |&(from, _)| from)
    };

    let mut ranges = TokenRanges::default();
    // Whether unchanged whitespace has been passed since the last edit counted.
    let (mut edits, mut apart) = (0, true);
    let (mut before_at, mut after_at) = (0, 0);
    for (b, a, length) in kept {
        let (gap_before, gap_after) = (
            before_at..byte(&before_tokens, b, before),
            after_at..byte(&after_tokens, a, after),
        );
        let (old, new) = (&before[gap_before.clone()], &after[gap_after.clone()]);
        if (!old.is_empty() || !new.is_empty()) && apart {
            edits += 1;
            apart = false;
        }
        if !old.trim().is_empty() && !new.trim().is_empty() {
            // Only the characters that differ: `21` -> `22` is `1` -> `2`, as a line's update is.
            // A word replaced by one sharing only letters is replaced whole (`units` -> `metres`).
            let prefix = common_prefix_byte_len(old, new);
            let (prefix, suffix) = if whole {
                (0, 0)
            } else {
                super::whole_replaced_words(
                    old,
                    new,
                    prefix,
                    common_suffix_byte_len(&old[prefix..], &new[prefix..]),
                    false,
                )
            };
            let (b, a) = (gap_before.start + prefix, gap_after.start + prefix);
            let (b_end, a_end) = (gap_before.end - suffix, gap_after.end - suffix);
            if prefix > 0 {
                ranges.pair(
                    gap_before.start..b,
                    gap_after.start..a,
                    TextOperation::Identical,
                );
            }
            // A word that only gained or lost letters (`total` -> `totalArea`) had them added or
            // removed.
            if b == b_end {
                ranges.after.push(RangeMatch {
                    source: one_row(a..a_end),
                    destination: one_row(b..b),
                    operation: TextOperation::Insert,
                });
            } else if a == a_end {
                ranges.before.push(RangeMatch {
                    source: one_row(b..b_end),
                    destination: one_row(a..a),
                    operation: TextOperation::Delete,
                });
            } else {
                ranges.pair(b..b_end, a..a_end, TextOperation::Update);
            }
            if suffix > 0 {
                ranges.pair(
                    b_end..gap_before.end,
                    a_end..gap_after.end,
                    TextOperation::Identical,
                );
            }
        } else {
            if !old.is_empty() {
                ranges.before.push(RangeMatch {
                    source: one_row(gap_before.clone()),
                    destination: one_row(gap_after.start..gap_after.start),
                    operation: TextOperation::Delete,
                });
            }
            if !new.is_empty() {
                ranges.after.push(RangeMatch {
                    source: one_row(gap_after.clone()),
                    destination: one_row(gap_before.start..gap_before.start),
                    operation: TextOperation::Insert,
                });
            }
        }
        before_at = byte(&before_tokens, b + length, before);
        after_at = byte(&after_tokens, a + length, after);
        if length > 0 {
            let between = &before[gap_before.end..before_at];
            apart |= between.contains(char::is_whitespace) && !between.trim().is_empty();
            ranges.pair(
                gap_before.end..before_at,
                gap_after.end..after_at,
                TextOperation::Identical,
            );
        }
    }
    Some((ranges, edits))
}

/// Both sides' ranges of [`plain_text_token_diff`], built together.
#[derive(Default)]
struct TokenRanges {
    before: Vec<RangeMatch>,
    after: Vec<RangeMatch>,
}

impl TokenRanges {
    /// One range on each side, each the other's destination.
    fn pair(
        &mut self,
        before: std::ops::Range<usize>,
        after: std::ops::Range<usize>,
        operation: TextOperation,
    ) {
        self.before.push(RangeMatch {
            source: one_row(before.clone()),
            destination: one_row(after.clone()),
            operation: operation.clone(),
        });
        self.after.push(RangeMatch {
            source: one_row(after),
            destination: one_row(before),
            operation,
        });
    }
}

/// Byte columns `columns` of row 0.
fn one_row(columns: std::ops::Range<usize>) -> TextRange {
    TextRange::new(0, columns.start, 0, columns.end)
}

/// `text`'s tokens as byte ranges: runs of letters, digits and `_`, runs of whitespace, and every
/// other character alone.
fn tokens(text: &str) -> Vec<(usize, usize)> {
    #[derive(PartialEq)]
    enum Class {
        Word,
        Space,
        Other,
    }
    let class = |c: char| {
        if c.is_alphanumeric() || c == '_' {
            Class::Word
        } else if c.is_whitespace() {
            Class::Space
        } else {
            Class::Other
        }
    };
    let mut tokens: Vec<(usize, usize)> = Vec::new();
    let mut previous: Option<Class> = None;
    for (at, c) in text.char_indices() {
        let current = class(c);
        let extends = current != Class::Other && previous.as_ref() == Some(&current);
        match tokens.last_mut() {
            Some(last) if extends => last.1 = at + c.len_utf8(),
            _ => tokens.push((at, at + c.len_utf8())),
        }
        previous = Some(current);
    }
    tokens
}

/// The diff of a CSS class list (`diff::embedded::TextTokens::Classes`), on one row: each
/// whitespace-separated class is one token, never cut at its `:`, `-` or `/`
/// (`data-checked:bg-primary` is added or not, whole). Classes kept in order (Myers LCS over the
/// names) are `Identical`; a class on both sides but out of that order was reordered; the rest were
/// removed or added, `Delete` and `Insert`.
///
/// A reordered class is a `Move` under both presets: the paintings show a class taken out of its
/// place even though order means nothing to CSS. One that crossed a single kept class swapped with
/// it, and that class moved too (`tsx-shadcn-ui-ui-order-of-class-names`). Under
/// `paint_displaced_moves` (`EXTENDED`) so is every kept class that sits inside the edited stretch
/// of either side - between that side's first and last changed class - as the `Extended` paintings
/// mark a rearranged run (`tsx-shadcn-ui-ui-real-small-change`). `None` past `PLAIN_TEXT_MAX_EDIT`.
pub fn class_list_diff(
    before: &str,
    after: &str,
    options: super::RenderOptions,
) -> Option<(Vec<RangeMatch>, Vec<RangeMatch>)> {
    let words = |text: &str| -> Vec<(usize, usize)> {
        let mut words = Vec::new();
        let mut start = None;
        for (at, c) in text.char_indices() {
            match (c.is_whitespace(), start) {
                (true, Some(from)) => {
                    words.push((from, at));
                    start = None;
                }
                (false, None) => start = Some(at),
                _ => {}
            }
        }
        if let Some(from) = start {
            words.push((from, text.len()));
        }
        words
    };
    let (before_words, after_words) = (words(before), words(after));
    let spelled = |text: &'_ str, words: &[(usize, usize)]| -> Vec<u64> {
        let names: Vec<&str> = words.iter().map(|&(from, to)| &text[from..to]).collect();
        hash_lines(&names)
    };
    let kept = crate::diff::apted::myers_lcs(
        &spelled(before, &before_words),
        &spelled(after, &after_words),
        PLAIN_TEXT_MAX_EDIT,
    )?;
    let mut before_kept = vec![false; before_words.len()];
    let mut after_kept = vec![false; after_words.len()];
    for &(b, a) in &kept {
        before_kept[b] = true;
        after_kept[a] = true;
    }
    // A class left over on both sides was reordered: pair each with the first unused one of its
    // name.
    let name = |text: &'_ str, word: (usize, usize)| text[word.0..word.1].to_string();
    let mut reordered = Vec::new();
    let mut after_used = after_kept.clone();
    for b in (0..before_words.len()).filter(|&b| !before_kept[b]) {
        let wanted = name(before, before_words[b]);
        if let Some(a) = (0..after_words.len())
            .find(|&a| !after_used[a] && name(after, after_words[a]) == wanted)
        {
            after_used[a] = true;
            reordered.push((b, a));
        }
    }
    let before_moved: Vec<bool> = (0..before_words.len())
        .map(|b| reordered.iter().any(|&(rb, _)| rb == b))
        .collect();
    let after_moved: Vec<bool> = (0..after_words.len())
        .map(|a| reordered.iter().any(|&(_, ra)| ra == a))
        .collect();
    // Each side's edited stretch: from its first changed class to its last.
    let stretch = |kept: &[bool]| {
        let changed: Vec<usize> = (0..kept.len()).filter(|&i| !kept[i]).collect();
        changed.first().copied().zip(changed.last().copied())
    };
    let (before_stretch, after_stretch) = (stretch(&before_kept), stretch(&after_kept));
    let inside = |stretch: Option<(usize, usize)>, i: usize| {
        stretch.is_some_and(|(first, last)| first < i && i < last)
    };

    let span = |word: (usize, usize)| TextRange::new(0, word.0, 0, word.1);
    let point = |at: usize| TextRange::new(0, at, 0, at);
    let displaced = options.paint_displaced_moves;
    let mut before_ranges = Vec::new();
    let mut after_ranges = Vec::new();
    let mut pair = |b: usize, a: usize, operation: TextOperation| {
        before_ranges.push(RangeMatch {
            source: span(before_words[b]),
            destination: span(after_words[a]),
            operation: operation.clone(),
        });
        after_ranges.push(RangeMatch {
            source: span(after_words[a]),
            destination: span(before_words[b]),
            operation,
        });
    };
    // A reordered class that crossed exactly one kept class swapped places with it: neither stayed.
    let swapped: Vec<(usize, usize)> = reordered
        .iter()
        .filter_map(|&(b, a)| {
            let mut crossed = kept.iter().filter(|&&(kb, ka)| (kb < b) != (ka < a));
            let only = crossed.next().copied();
            crossed.next().is_none().then_some(only).flatten()
        })
        .collect();
    for &(b, a) in &kept {
        let shifted = inside(before_stretch, b) || inside(after_stretch, a);
        let operation = if swapped.contains(&(b, a)) || (displaced && shifted) {
            TextOperation::Move
        } else {
            TextOperation::Identical
        };
        pair(b, a, operation);
    }
    for &(b, a) in &reordered {
        pair(b, a, TextOperation::Move);
    }
    // A removed or added class points at where the other side's list continues.
    let continues_at = |kept_pairs: &[(usize, usize)], i: usize, mine_before: bool| {
        let other_words = if mine_before {
            &after_words
        } else {
            &before_words
        };
        let other_text = if mine_before { after } else { before };
        kept_pairs
            .iter()
            .filter(|&&(b, a)| if mine_before { b < i } else { a < i })
            .map(|&(b, a)| if mine_before { a } else { b })
            .max()
            .map_or(0, |o| other_words[o].1)
            .min(other_text.len())
    };
    for b in (0..before_words.len()).filter(|&b| !before_kept[b] && !before_moved[b]) {
        before_ranges.push(RangeMatch {
            source: span(before_words[b]),
            destination: point(continues_at(&kept, b, true)),
            operation: TextOperation::Delete,
        });
    }
    for a in (0..after_words.len()).filter(|&a| !after_kept[a] && !after_moved[a]) {
        after_ranges.push(RangeMatch {
            source: span(after_words[a]),
            destination: point(continues_at(&kept, a, false)),
            operation: TextOperation::Insert,
        });
    }
    let by_start = |range: &RangeMatch| (range.source.start_row, range.source.start_column);
    before_ranges.sort_by_key(by_start);
    after_ranges.sort_by_key(by_start);
    Some((before_ranges, after_ranges))
}

/// Runs `myers_lcs` over hashed lines. `None` when it gave up past `max_edit`, which callers must
/// not read as "no changes".
pub fn line_diff_core(before: &str, after: &str, max_edit: usize) -> Option<LineDiffCore> {
    let before_lines: Vec<&str> = before.lines().collect();
    let after_lines: Vec<&str> = after.lines().collect();

    let before_hashes = hash_lines(&before_lines);
    let after_hashes = hash_lines(&after_lines);

    let pairs = crate::diff::apted::myers_lcs(&before_hashes, &after_hashes, max_edit)?;
    Some(LineDiffCore {
        pairs,
        before_line_count: before_lines.len(),
        after_line_count: after_lines.len(),
    })
}

/// How many lines [`line_diff_core`] pairs (`core.pairs.len()`), `None` exactly when it gives
/// up, in O(`max_edit`) memory rather than the script's O(D²): for a caller that only counts
/// lines kept, such as a container member's line summary.
pub fn line_match_count(before: &str, after: &str, max_edit: usize) -> Option<usize> {
    let before_lines: Vec<&str> = before.lines().collect();
    let after_lines: Vec<&str> = after.lines().collect();
    if before_lines.is_empty() || after_lines.is_empty() {
        return Some(0);
    }
    let (before_hashes, after_hashes) = (hash_lines(&before_lines), hash_lines(&after_lines));
    let distance = crate::diff::apted::myers_distance(&before_hashes, &after_hashes, max_edit)?;
    Some((before_lines.len() + after_lines.len() - distance) / 2)
}

pub(crate) fn hash_lines(lines: &[&str]) -> Vec<u64> {
    use std::hash::{Hash, Hasher};
    lines
        .iter()
        .map(|line| {
            let mut hasher = rustc_hash::FxHasher::default();
            line.hash(&mut hasher);
            hasher.finish()
        })
        .collect()
}

/// All of `row`, including its line break: `(row, 0)` to `(row + 1, 0)`.
pub(crate) fn whole_line_range(row: usize) -> TextRange {
    TextRange::new(row, 0, row + 1, 0)
}

/// The share of the longer of two unmatched lines their common prefix and suffix must cover for
/// `rows_pair_up` to pair them. A ratio, not a length: unrelated rows of a wide CSV share
/// long affixes like `,0,0,0,0` by coincidence, and splitting such a pair hides the real change
/// inside a span labelled `Identical`.
pub(crate) const MIN_SHARED_AFFIX_PERCENT: usize = 50;

/// Byte lengths of the common prefix and suffix of two unmatched lines, or `None` when they are
/// too dissimilar to be one line rewritten ([`MIN_SHARED_AFFIX_PERCENT`]) or are byte-identical.
/// The two never overlap.
pub(crate) fn shared_affix(before_line: &str, after_line: &str) -> Option<(usize, usize)> {
    let prefix = common_prefix_byte_len(before_line, after_line);
    let suffix = common_suffix_byte_len(&before_line[prefix..], &after_line[prefix..]);

    let longer = before_line.len().max(after_line.len());
    if longer == 0 || (prefix + suffix) * 100 < longer * MIN_SHARED_AFFIX_PERCENT {
        return None;
    }
    // `myers_lcs` can leave identical lines unmatched (reordered duplicates); pairing them here
    // would claim a match it deliberately did not make.
    if before_line.len() - suffix == prefix && after_line.len() - suffix == prefix {
        return None;
    }
    Some((prefix, suffix))
}

/// The longest row [`row_segments`] diffs token by token; a longer one is one changed stretch
/// narrowed by its common prefix and suffix. Rows are compared up to `2 * GAP_RESYNC_WINDOW` times
/// each while a gap is planned, so a minified line must not cost a token LCS per attempt.
const ROW_TOKEN_DIFF_MAX_BYTES: usize = 1024;

/// One stretch of a rewritten row: byte columns on each side, and whether it is kept text (the
/// same on both sides) or changed.
struct RowSegment {
    before: std::ops::Range<usize>,
    after: std::ops::Range<usize>,
    kept: bool,
}

/// Two rows as alternating kept and changed stretches: Myers LCS over [`tokens`], so a rewritten
/// sentence shows its replaced, added and removed words apart. A changed stretch that adds or
/// removes text alone takes the blank in front of it rather than the one after it (`the weekend`
/// -> `the long weekend` adds ` long`), as `edit_spacing` places the blank of an edit inside a
/// line; `RenderOptions::leading_whitespace` then keeps or trims it. Changes with only a word or
/// punctuation kept between them are one ([`joined_across_words`]).
///
/// One changed stretch over both rows when either is longer than [`ROW_TOKEN_DIFF_MAX_BYTES`] or
/// the LCS gives up.
fn row_segments(before: &str, after: &str) -> Vec<RowSegment> {
    let whole = || {
        vec![RowSegment {
            before: 0..before.len(),
            after: 0..after.len(),
            kept: false,
        }]
    };
    if before.len().max(after.len()) > ROW_TOKEN_DIFF_MAX_BYTES {
        return whole();
    }
    let (before_tokens, after_tokens) = (tokens(before), tokens(after));
    let hashes = |text: &str, tokens: &[(usize, usize)]| {
        let spelled: Vec<&str> = tokens.iter().map(|&(from, to)| &text[from..to]).collect();
        hash_lines(&spelled)
    };
    let (before_hashes, after_hashes) =
        (hashes(before, &before_tokens), hashes(after, &after_tokens));
    let Some(forward) =
        crate::diff::apted::myers_lcs(&before_hashes, &after_hashes, PLAIN_TEXT_MAX_EDIT)
    else {
        return whole();
    };
    // The same LCS read from the other end: of two alignments as long, the one whose changed
    // stretches pair the least text with unrelated text. `{largest:?}` -> `{} {biggest:?}` keeps
    // the second `{`, so `{} ` is added and `largest` becomes `biggest`, rather than the first,
    // which makes `largest` into `} {biggest`.
    let reversed = |hashes: &[u64]| hashes.iter().rev().copied().collect::<Vec<_>>();
    let backward = crate::diff::apted::myers_lcs(
        &reversed(&before_hashes),
        &reversed(&after_hashes),
        PLAIN_TEXT_MAX_EDIT,
    )
    .map(|pairs| {
        pairs
            .into_iter()
            .rev()
            .map(|(b, a)| (before_tokens.len() - 1 - b, after_tokens.len() - 1 - a))
            .collect::<Vec<_>>()
    });
    let build =
        |pairs: &[(usize, usize)]| segments_of(pairs, &before_tokens, &after_tokens, before, after);
    let mut segments = build(&forward);
    if let Some(backward) = backward {
        let other = build(&backward);
        if mismatched_bytes(&other) < mismatched_bytes(&segments) {
            segments = other;
        }
    }
    let mut segments = joined_across_words(segments, before);
    slide_blanks_in_front(&mut segments, before, after);
    segments
}

/// The kept and changed stretches of an LCS `pairs` of `before_tokens` and `after_tokens`.
fn segments_of(
    pairs: &[(usize, usize)],
    before_tokens: &[(usize, usize)],
    after_tokens: &[(usize, usize)],
    before: &str,
    after: &str,
) -> Vec<RowSegment> {
    let mut segments: Vec<RowSegment> = Vec::new();
    let mut push = |before: std::ops::Range<usize>, after: std::ops::Range<usize>, kept: bool| {
        if before.is_empty() && after.is_empty() {
            return;
        }
        match segments.last_mut() {
            Some(last) if last.kept == kept => {
                last.before.end = before.end;
                last.after.end = after.end;
            }
            _ => segments.push(RowSegment {
                before,
                after,
                kept,
            }),
        }
    };
    let (mut before_at, mut after_at) = (0, 0);
    for &(b, a) in pairs {
        let (kept_before, kept_after) = (before_tokens[b], after_tokens[a]);
        push(before_at..kept_before.0, after_at..kept_after.0, false);
        push(
            kept_before.0..kept_before.1,
            kept_after.0..kept_after.1,
            true,
        );
        (before_at, after_at) = (kept_before.1, kept_after.1);
    }
    push(before_at..before.len(), after_at..after.len(), false);
    segments
}

/// How much text a reading pairs with unrelated text: for each stretch changed on both sides, the
/// product of its two lengths.
fn mismatched_bytes(segments: &[RowSegment]) -> usize {
    segments
        .iter()
        .filter(|segment| !segment.kept)
        .map(|segment| segment.before.len() * segment.after.len())
        .sum()
}

/// Joins two changed stretches with kept text between them that holds no blank into one: a
/// dotted name replaced (`twisted.internet.error.DNSLookupError` ->
/// `scrapy.exceptions.CannotResolveHostError`) is one changed name, not words around kept dots,
/// as [`token_edit_count`] counts it one edit (`python-scrapy-scrapy-comment-update`). Only two
/// replacements: `{} ` added before a kept `{` and a renamed `largest` after it are two edits
/// (`settings-example-rust`).
fn joined_across_words(segments: Vec<RowSegment>, before: &str) -> Vec<RowSegment> {
    let mut joined: Vec<RowSegment> = Vec::new();
    for segment in segments {
        let mergeable = |joined: &[RowSegment]| match joined {
            [.., changed, kept] => {
                let two_sided = |s: &RowSegment| !s.before.is_empty() && !s.after.is_empty();
                !changed.kept
                    && kept.kept
                    && !segment.kept
                    && two_sided(changed)
                    && two_sided(&segment)
                    && !before[kept.before.clone()].contains(char::is_whitespace)
            }
            _ => false,
        };
        if mergeable(&joined) {
            joined.pop();
            let changed = joined.last_mut().expect("matched two segments");
            changed.before.end = segment.before.end;
            changed.after.end = segment.after.end;
        } else {
            joined.push(segment);
        }
    }
    joined
}

/// One stretch of [`content_edit_segments`]: `(before columns, after columns, kept)`.
pub(crate) type EditSegment = (std::ops::Range<usize>, std::ops::Range<usize>, bool);

/// The stretches of an edited one-row string or comment, `(before columns, after columns, kept)`,
/// when it holds two or more changes ([`row_segments`]); `None` for one change, which the caller
/// narrows by its common prefix and suffix as before.
pub(crate) fn content_edit_segments(before: &str, after: &str) -> Option<Vec<EditSegment>> {
    if before.contains('\n') || after.contains('\n') {
        return None;
    }
    let segments = row_segments(before, after);
    // Apart when the kept text between two edits holds a blank and a word: a version or a path
    // edited in two places (`0.1.0` -> `0.0.1`, `../packages/` -> `../`) and a timestamp whose
    // fields changed (`Fri Jun 27 2025 20:37:32` -> `Tue Jul 01 2025 20:11:40`,
    // `html-eslint-eslint-update-timestamp`) are one edit to a reader, painted as one changed
    // middle. So is a text mostly rewritten (`Importing TMDb movies from: {0}` -> `TMDb User {0}:
    // Request URL: {1}`, `csharp-radarr-radarr-adding-logging`): under half of it kept.
    let is_word = |text: &str| {
        text.split(|c: char| !c.is_alphabetic())
            .any(|run| run.chars().count() >= 2)
    };
    // An added or removed piece that carries a blank of its own is a word of its own, apart from
    // the edit beside it whatever is kept between them: `{largest:?}` -> `{} {biggest:?}` adds
    // `{} ` and renames `largest` (`settings-example-rust`). A version or path gains no blank.
    let spaced = |segment: &RowSegment| {
        (segment.before.is_empty() || segment.after.is_empty())
            && before[segment.before.clone()]
                .chars()
                .chain(after[segment.after.clone()].chars())
                .any(char::is_whitespace)
    };
    let (mut edits, mut apart) = (0, true);
    for segment in &segments {
        let text = &before[segment.before.clone()];
        if segment.kept {
            apart |= text.contains(char::is_whitespace) && is_word(text);
            continue;
        }
        if apart || spaced(segment) {
            edits += 1;
        }
        apart = spaced(segment);
    }
    // The one word replaced by one word (`largest` -> `biggest`) counts as kept: renamed, not
    // rewritten. Not several: a sentence reworded word by word is rewritten whole
    // (`lua-awesomewm-awesome-update-comment`).
    let one_word = |text: &str| tokens(text).len() == 1;
    let replaced = segments
        .iter()
        .filter(|segment| !segment.kept && !segment.before.is_empty() && !segment.after.is_empty())
        .count();
    let kept: usize = segments
        .iter()
        .filter(|segment| {
            segment.kept
                || (replaced == 1
                    && one_word(&before[segment.before.clone()])
                    && one_word(&after[segment.after.clone()]))
        })
        .map(|segment| segment.before.len())
        .sum();
    // A word that only gained or lost letters at one end keeps the rest (`total` -> `totalArea`
    // in Kotlin's `$total square units`, whose grammar leaves `total square units` one text,
    // `settings-example-kotlin`).
    let grown: usize = segments
        .iter()
        .filter(|segment| !segment.kept)
        .map(|segment| {
            let (old, new) = (
                &before[segment.before.clone()],
                &after[segment.after.clone()],
            );
            let (short, long) = if old.len() <= new.len() {
                (old, new)
            } else {
                (new, old)
            };
            if !short.is_empty()
                && tokens(old).len() == 1
                && tokens(new).len() == 1
                && (long.starts_with(short) || long.ends_with(short))
            {
                short.len()
            } else {
                0
            }
        })
        .sum();
    let kept = kept + grown;
    // Text only added, or only removed, keeps all the rest however little: `"%d\n"` ->
    // `"first: %ld\n"` adds `first: ` and `l` (`settings-example-c`).
    // (2026-12-16: 4 fixtures better, none worse, -232 bytes.)
    // A word that grew at one end (`%d` -> `%ld` reads `d` -> `ld`, one token each) gained text
    // the same way (2026-12-17: settings-example-c 31 -> 21 under Minimal, nothing else changed).
    let gained = |segment: &RowSegment| {
        let (old, new) = (
            &before[segment.before.clone()],
            &after[segment.after.clone()],
        );
        old.is_empty()
            || (tokens(old).len() == 1
                && tokens(new).len() == 1
                && new.len() > old.len()
                && (new.starts_with(old) || new.ends_with(old)))
    };
    let lost = |segment: &RowSegment| {
        let (old, new) = (
            &before[segment.before.clone()],
            &after[segment.after.clone()],
        );
        new.is_empty()
            || (tokens(old).len() == 1
                && tokens(new).len() == 1
                && old.len() > new.len()
                && (old.starts_with(new) || old.ends_with(new)))
    };
    let one_sided = segments
        .iter()
        .all(|segment| segment.kept || gained(segment))
        || segments.iter().all(|segment| segment.kept || lost(segment));
    (edits >= 2 && (one_sided || kept * 2 >= before.len().max(after.len()))).then(|| {
        segments
            .into_iter()
            .map(|segment| (segment.before, segment.after, segment.kept))
            .collect()
    })
}

/// Moves each one-sided changed stretch that ends in a blank, after kept text that ends in the
/// same blank, one byte left at a time: `oat ` between `- ` and `milk` becomes ` oat`.
fn slide_blanks_in_front(segments: &mut Vec<RowSegment>, before: &str, after: &str) {
    for index in 1..segments.len() {
        if segments[index].kept || !segments[index - 1].kept {
            continue;
        }
        loop {
            let (kept, changed) = (&segments[index - 1], &segments[index]);
            let (text, range) = match (changed.before.is_empty(), changed.after.is_empty()) {
                (true, false) => (after, &changed.after),
                (false, true) => (before, &changed.before),
                _ => break,
            };
            let last = text.as_bytes()[range.end - 1];
            let kept_last = (!kept.after.is_empty()).then(|| after.as_bytes()[kept.after.end - 1]);
            if !matches!(last, b' ' | b'\t') || kept_last != Some(last) {
                break;
            }
            let shift = |range: &mut std::ops::Range<usize>| {
                range.start -= 1;
                range.end -= 1;
            };
            segments[index - 1].before.end -= 1;
            segments[index - 1].after.end -= 1;
            shift(&mut segments[index].before);
            shift(&mut segments[index].after);
            let (before_end, after_end) = (segments[index].before.end, segments[index].after.end);
            match segments.get_mut(index + 1) {
                Some(next) => {
                    next.before.start = before_end;
                    next.after.start = after_end;
                }
                None => segments.push(RowSegment {
                    before: before_end..before_end + 1,
                    after: after_end..after_end + 1,
                    kept: true,
                }),
            }
        }
    }
    segments.retain(|segment| !segment.before.is_empty() || !segment.after.is_empty());
}

/// Whether two unmatched rows read as one row rewritten: their common prefix and suffix
/// ([`shared_affix`]), or the tokens [`row_segments`] keeps, cover [`MIN_SHARED_AFFIX_PERCENT`] of
/// the longer row. Tokens catch a row edited in several places (`- milk (two litres)` -> `- oat
/// milk (one litre)`), which shares little at its ends.
pub(crate) fn rows_pair_up(before_line: &str, after_line: &str) -> bool {
    if shared_affix(before_line, after_line).is_some() {
        return true;
    }
    let (before_line, after_line) = (before_line.trim_end(), after_line.trim_end());
    let longer = before_line.len().max(after_line.len());
    if longer == 0 || before_line == after_line || longer > ROW_TOKEN_DIFF_MAX_BYTES {
        return false;
    }
    // Every kept byte is in a token both rows hold, so the tokens they share bound the LCS: most
    // unrelated rows are turned away before it runs.
    let threshold = longer * MIN_SHARED_AFFIX_PERCENT;
    if shared_token_bytes(before_line, after_line) * 100 < threshold {
        return false;
    }
    let kept: usize = row_segments(before_line, after_line)
        .iter()
        .filter(|segment| segment.kept)
        .map(|segment| segment.before.len())
        .sum();
    kept * 100 >= threshold
}

/// The bytes of the tokens two rows have in common, each counted as often as the rarer row holds
/// it: an upper bound on what [`row_segments`] keeps.
fn shared_token_bytes(before: &str, after: &str) -> usize {
    let mut counts: rustc_hash::FxHashMap<&str, isize> = rustc_hash::FxHashMap::default();
    for (from, to) in tokens(before) {
        *counts.entry(&before[from..to]).or_default() += 1;
    }
    let mut shared = 0;
    for (from, to) in tokens(after) {
        if let Some(count) = counts.get_mut(&after[from..to])
            && *count > 0
        {
            *count -= 1;
            shared += to - from;
        }
    }
    shared
}

/// The ranges of one rewritten row, [`row_segments`] painted under `options`' construction-time
/// options. Columns are bytes, and both rows are read without their trailing whitespace, which
/// `trailing_whitespace` paints on its own.
///
/// - A changed stretch with text on both sides is an `Update` of the characters that differ (`two`
///   -> `one`; `37.282` -> `37.860` is `282` -> `860`); one side left empty by that narrowing is
///   removed or added text (`litres` -> `litre` deletes `s`). Under
///   [`RenderOptions::whole_word_updates`] or [`RenderOptions::whole_pair_updates`] the stretch is
///   not narrowed: plain text is prose, and a changed word is changed whole (ground-truth
///   invariant 31).
/// - A stretch that is only added or only removed, or whose other side is blank, is an `Insert`
///   or a `Delete`.
/// - Kept text is `Identical`, except under [`RenderOptions::paint_displaced_moves`] on a row with
///   two or more separate edits ([`token_edit_count`]'s count): there the kept text after the
///   first edit, blanks alone excepted, is a `Move`, as the `Extended` paintings mark the pieces
///   of a row rewritten around them (`settings-example-text`'s `milk (` and `)`). A row with one
///   edit keeps the text after it unpainted (`weekend` after an added `long`).
pub(crate) fn row_ranges(
    before_row: usize,
    before_line: &str,
    after_row: usize,
    after_line: &str,
    options: RenderOptions,
) -> (Vec<RangeMatch>, Vec<RangeMatch>) {
    let (before_line, after_line) = (before_line.trim_end(), after_line.trim_end());
    let segments = row_segments(before_line, after_line);

    // Separate edits, as `token_diff` counts them: kept text holding both a blank and something
    // else sets two changes apart.
    let (mut edits, mut apart) = (0, true);
    for segment in &segments {
        let text = &before_line[segment.before.clone()];
        if segment.kept {
            apart |= text.contains(char::is_whitespace) && !text.trim().is_empty();
        } else if apart {
            edits += 1;
            apart = false;
        }
    }
    let displaced = options.paint_displaced_moves && edits >= 2;
    let whole = options.whole_word_updates || options.whole_pair_updates;

    let before_span = |columns: std::ops::Range<usize>| {
        TextRange::new(before_row, columns.start, before_row, columns.end)
    };
    let after_span = |columns: std::ops::Range<usize>| {
        TextRange::new(after_row, columns.start, after_row, columns.end)
    };
    let mut before_ranges = Vec::new();
    let mut after_ranges = Vec::new();
    let mut pair =
        |b: std::ops::Range<usize>, a: std::ops::Range<usize>, operation: TextOperation| {
            before_ranges.push(RangeMatch {
                source: before_span(b.clone()),
                destination: after_span(a.clone()),
                operation: operation.clone(),
            });
            after_ranges.push(RangeMatch {
                source: after_span(a),
                destination: before_span(b),
                operation,
            });
        };
    let mut one_sided = Vec::new();
    let mut past_an_edit = false;
    for segment in segments {
        let (old, new) = (
            &before_line[segment.before.clone()],
            &after_line[segment.after.clone()],
        );
        if segment.kept {
            let operation = if displaced && past_an_edit && !old.trim().is_empty() {
                TextOperation::Move
            } else {
                TextOperation::Identical
            };
            pair(segment.before, segment.after, operation);
            continue;
        }
        past_an_edit = true;
        let (b, a) = (segment.before, segment.after);
        let (prefix, suffix) = if old.trim().is_empty() || new.trim().is_empty() || whole {
            (0, 0)
        } else {
            let prefix = common_prefix_byte_len(old, new);
            // A word replaced by one sharing only letters is replaced whole (`units` ->
            // `metres`), as in a string the tree diff narrows.
            super::whole_replaced_words(
                old,
                new,
                prefix,
                common_suffix_byte_len(&old[prefix..], &new[prefix..]),
                false,
            )
        };
        let (b_middle, a_middle) = (
            b.start + prefix..b.end - suffix,
            a.start + prefix..a.end - suffix,
        );
        if prefix > 0 {
            pair(
                b.start..b_middle.start,
                a.start..a_middle.start,
                TextOperation::Identical,
            );
        }
        let blank = |text: &str| text.trim().is_empty();
        let (old_middle, new_middle) = (
            &before_line[b_middle.clone()],
            &after_line[a_middle.clone()],
        );
        if !blank(old_middle) && !blank(new_middle) {
            pair(b_middle, a_middle, TextOperation::Update);
        } else {
            // `true`: a before-side `Delete`; its partner is a point where the other row continues.
            if !old_middle.is_empty() {
                one_sided.push((true, b_middle, a_middle.start));
            }
            if !new_middle.is_empty() {
                one_sided.push((false, a_middle, b.start + prefix));
            }
        }
        if suffix > 0 {
            pair(
                b.end - suffix..b.end,
                a.end - suffix..a.end,
                TextOperation::Identical,
            );
        }
    }
    for (before_side, columns, other_at) in one_sided {
        if before_side {
            before_ranges.push(RangeMatch {
                source: before_span(columns),
                destination: after_span(other_at..other_at),
                operation: TextOperation::Delete,
            });
        } else {
            after_ranges.push(RangeMatch {
                source: after_span(columns),
                destination: before_span(other_at..other_at),
                operation: TextOperation::Insert,
            });
        }
    }
    let by_start = |range: &RangeMatch| range.source.start_column;
    before_ranges.sort_by_key(by_start);
    after_ranges.sort_by_key(by_start);
    (before_ranges, after_ranges)
}

/// One `Identical` range per matched pair in `pairs`, and the gaps between them via [`emit_gap`].
///
/// An unmatched run's destination is anchored just past the other side's last match, as
/// `advance_and_build_range` does on the AST path: the two sides' row numbers diverge after any
/// earlier insert or delete.
pub(crate) fn build_line_ranges(
    before_lines: &[&str],
    after_lines: &[&str],
    pairs: &[(usize, usize)],
    options: RenderOptions,
) -> (Vec<RangeMatch>, Vec<RangeMatch>) {
    let (before_line_count, after_line_count) = (before_lines.len(), after_lines.len());
    let mut before_ranges = Vec::new();
    let mut after_ranges = Vec::new();

    let mut next_before_row = 0;
    let mut next_after_row = 0;
    let mut last_before_match = TextRange::zero();
    let mut last_after_match = TextRange::zero();

    for &(bi, ai) in pairs {
        emit_gap(
            before_lines,
            after_lines,
            next_before_row..bi,
            next_after_row..ai,
            &last_before_match,
            &last_after_match,
            &mut before_ranges,
            &mut after_ranges,
            options,
        );

        let before_line = whole_line_range(bi);
        let after_line = whole_line_range(ai);
        before_ranges.push(RangeMatch {
            source: before_line.clone(),
            destination: after_line.clone(),
            operation: TextOperation::Identical,
        });
        after_ranges.push(RangeMatch {
            source: after_line.clone(),
            destination: before_line.clone(),
            operation: TextOperation::Identical,
        });

        last_before_match = before_line;
        last_after_match = after_line;
        next_before_row = bi + 1;
        next_after_row = ai + 1;
    }

    emit_gap(
        before_lines,
        after_lines,
        next_before_row..before_line_count,
        next_after_row..after_line_count,
        &last_before_match,
        &last_after_match,
        &mut before_ranges,
        &mut after_ranges,
        options,
    );

    (before_ranges, after_ranges)
}

/// One unmatched run between two matches (or after the last one). A run with no rewritten row is
/// one merged `Delete` and one merged `Insert`, so a block reads and `n`/`p`-navigates as one
/// change. Otherwise it follows [`plan_gap`], still merging consecutive unpaired rows.
#[allow(clippy::too_many_arguments)]
pub(crate) fn emit_gap(
    before_lines: &[&str],
    after_lines: &[&str],
    before_rows: std::ops::Range<usize>,
    after_rows: std::ops::Range<usize>,
    last_before_match: &TextRange,
    last_after_match: &TextRange,
    before_ranges: &mut Vec<RangeMatch>,
    after_ranges: &mut Vec<RangeMatch>,
    options: RenderOptions,
) {
    if before_rows.is_empty() && after_rows.is_empty() {
        return;
    }

    let plan = plan_gap(
        before_lines,
        after_lines,
        before_rows.clone(),
        after_rows.clone(),
    );

    if !plan.iter().any(|op| matches!(op, GapOp::Pair(..))) {
        if !before_rows.is_empty() {
            before_ranges.push(RangeMatch {
                source: TextRange::new(before_rows.start, 0, before_rows.end, 0),
                destination: last_after_match.right_limit(),
                operation: TextOperation::Delete,
            });
        }
        if !after_rows.is_empty() {
            after_ranges.push(RangeMatch {
                source: TextRange::new(after_rows.start, 0, after_rows.end, 0),
                destination: last_before_match.right_limit(),
                operation: TextOperation::Insert,
            });
        }
        return;
    }

    // `plan_gap` emits each side's rows in ascending order, so a run of them is contiguous.
    let mut pending_delete: Option<std::ops::Range<usize>> = None;
    let mut pending_insert: Option<std::ops::Range<usize>> = None;
    let flush_delete = |pending: &mut Option<std::ops::Range<usize>>, out: &mut Vec<RangeMatch>| {
        if let Some(rows) = pending.take() {
            out.push(RangeMatch {
                source: TextRange::new(rows.start, 0, rows.end, 0),
                destination: last_after_match.right_limit(),
                operation: TextOperation::Delete,
            });
        }
    };
    let flush_insert = |pending: &mut Option<std::ops::Range<usize>>, out: &mut Vec<RangeMatch>| {
        if let Some(rows) = pending.take() {
            out.push(RangeMatch {
                source: TextRange::new(rows.start, 0, rows.end, 0),
                destination: last_before_match.right_limit(),
                operation: TextOperation::Insert,
            });
        }
    };

    for op in plan {
        match op {
            GapOp::Pair(b, a) => {
                flush_delete(&mut pending_delete, before_ranges);
                flush_insert(&mut pending_insert, after_ranges);
                let (before_parts, after_parts) =
                    row_ranges(b, before_lines[b], a, after_lines[a], options);
                before_ranges.extend(before_parts);
                after_ranges.extend(after_parts);
            }
            GapOp::Delete(b) => match &mut pending_delete {
                Some(rows) if rows.end == b => rows.end = b + 1,
                _ => {
                    flush_delete(&mut pending_delete, before_ranges);
                    pending_delete = Some(b..b + 1);
                }
            },
            GapOp::Insert(a) => match &mut pending_insert {
                Some(rows) if rows.end == a => rows.end = a + 1,
                _ => {
                    flush_insert(&mut pending_insert, after_ranges);
                    pending_insert = Some(a..a + 1);
                }
            },
        }
    }
    flush_delete(&mut pending_delete, before_ranges);
    flush_insert(&mut pending_insert, after_ranges);
}

/// One decision in a gap's plan: `Pair` is one line rewritten, the others whole-line changes.
pub(crate) enum GapOp {
    Pair(usize, usize),
    Delete(usize),
    Insert(usize),
}

/// How far [`plan_gap`] looks ahead on one side to resynchronise, i.e. the longest run of pure
/// insertions or deletions it can step over and still pair the rows after it. A gap's sides are
/// aligned only at their ends: rows inserted among rewritten rows (a sorted CSV) would otherwise
/// end the pairing for the rest of the gap. Bounded so the scan stays linear in the gap and an
/// unrelated block cannot find a spurious partner far away.
pub(crate) const GAP_RESYNC_WINDOW: usize = 16;

/// Decides which before-rows of one unmatched run are rewrites of which after-rows. Out of step,
/// it takes the nearest resynchronising position within [`GAP_RESYNC_WINDOW`] (insertions first on
/// a tie, for determinism) and emits the rows stepped over as plain inserts or deletes.
///
/// Pairs never cross: both range lists must stay in ascending row order for `merge_ranges` and
/// the cursor-follow logic.
pub(crate) fn plan_gap(
    before_lines: &[&str],
    after_lines: &[&str],
    before_rows: std::ops::Range<usize>,
    after_rows: std::ops::Range<usize>,
) -> Vec<GapOp> {
    let pairs_up = |b: usize, a: usize| rows_pair_up(before_lines[b], after_lines[a]);

    let mut plan = Vec::new();
    let (mut b, mut a) = (before_rows.start, after_rows.start);

    while b < before_rows.end && a < after_rows.end {
        if pairs_up(b, a) {
            plan.push(GapOp::Pair(b, a));
            b += 1;
            a += 1;
            continue;
        }

        let resync = (1..=GAP_RESYNC_WINDOW).find_map(|d| {
            if a + d < after_rows.end && pairs_up(b, a + d) {
                Some((d, true))
            } else if b + d < before_rows.end && pairs_up(b + d, a) {
                Some((d, false))
            } else {
                None
            }
        });

        match resync {
            Some((d, true)) => {
                plan.extend((a..a + d).map(GapOp::Insert));
                a += d;
            }
            Some((d, false)) => {
                plan.extend((b..b + d).map(GapOp::Delete));
                b += d;
            }
            // Replaced rather than rewritten.
            None => {
                plan.push(GapOp::Delete(b));
                plan.push(GapOp::Insert(a));
                b += 1;
                a += 1;
            }
        }
    }

    plan.extend((b..before_rows.end).map(GapOp::Delete));
    plan.extend((a..after_rows.end).map(GapOp::Insert));
    plan
}

/// The whole file as replaced, for when `myers_lcs` gives up. An empty side gets no range.
pub(crate) fn whole_file_replaced(
    before_line_count: usize,
    after_line_count: usize,
) -> (Vec<RangeMatch>, Vec<RangeMatch>) {
    let before_ranges = if before_line_count == 0 {
        Vec::new()
    } else {
        vec![RangeMatch {
            source: TextRange::new(0, 0, before_line_count, 0),
            destination: TextRange::zero(),
            operation: TextOperation::Delete,
        }]
    };
    let after_ranges = if after_line_count == 0 {
        Vec::new()
    } else {
        vec![RangeMatch {
            source: TextRange::new(0, 0, after_line_count, 0),
            destination: TextRange::zero(),
            operation: TextOperation::Insert,
        }]
    };
    (before_ranges, after_ranges)
}
