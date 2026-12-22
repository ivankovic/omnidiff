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

//! [`RenderOptions`] and the display filter that applies them to painted ranges.

use crate::diff::text_range::{SourceText, TextRange};

/// One painted range: the `operation` for `source`, and the matching range on the other side.
/// Named source/destination rather than before/after because it serves both directions.
#[derive(Debug, Clone, PartialEq)]
pub struct RangeMatch {
    pub source: TextRange,
    pub destination: TextRange,
    pub operation: TextOperation,
}

impl RangeMatch {
    pub fn zero() -> Self {
        RangeMatch {
            source: TextRange::zero(),
            destination: TextRange::zero(),
            operation: TextOperation::NotYetSet,
        }
    }

    pub fn is_zero(&self) -> bool {
        self.source.is_zero()
            && self.destination.is_zero()
            && self.operation == TextOperation::NotYetSet
    }

    /// Whether `self` can merge into `other`: same operation, and only whitespace between them on
    /// both sides. Takes a prebuilt [`SourceText`] per side because turning positions into byte
    /// offsets by walking the file dominates on large files.
    pub fn extends(
        &self,
        other: &RangeMatch,
        source_code: &SourceText,
        dest_code: &SourceText,
    ) -> bool {
        if self.operation != other.operation {
            return false;
        }
        self.source
            .can_extend_with_whitespace(&other.source, source_code)
            && self
                .destination
                .can_extend_with_whitespace(&other.destination, dest_code)
    }

    pub fn extend_into(&mut self, other: &RangeMatch) {
        self.source.extend_to_end(&other.source);
        self.destination.extend_to_end(&other.destination);
    }
}

/// How a range renders. Not `ASTMappingOperation`: e.g. `InsertWithChildren` has no textual
/// meaning.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum TextOperation {
    #[default]
    /// Sentinel value.
    NotYetSet,
    /// The ranges are identical.
    Identical,
    /// The range was moved somewhere else.
    Move,
    /// The text in the range differs.
    Update,
    /// The range was inserted.
    Insert,
    /// The range was deleted.
    Delete,
}

/// Which parts of a diff to paint. [`RenderOptions::MINIMAL`] and [`RenderOptions::EXTENDED`] are
/// presets; each option can be toggled on its own. Turning an option on paints more, never less.
///
/// Trailing whitespace is trimmed off every range, under every option. The one exception is
/// trailing whitespace that changed, which [`Self::changed_trailing_whitespace`] paints as ranges
/// of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RenderOptions {
    /// Whether an `Insert`/`Delete` range keeps the whitespace in front of it: the indentation of
    /// every row it covers, and the blank an edit inside a line added along with it (` async` in
    /// `pub async fn`, see `edit_spacing`). Off, a multi-row range splits into one piece per row,
    /// each trimmed to its own content, since no single `TextRange` can trim every row's
    /// indentation. One field for the first row and the interior rows because no painting ever
    /// wants them to differ.
    ///
    /// A multi-row `Move` splits the same way, each piece keeping the whole destination for
    /// navigation, so a moved block paints its rows without their indentation (`java-hunterhacker-
    /// jdom-move-a-block`); its pieces then pass the structural-punctuation filter one by one, except
    /// a row of nothing but brackets that pair up inside the move (the block's own `}`). `Update`
    /// ranges are never split. On, the indentation of a row a new line break created is painted
    /// `Insert` (see `new_line_breaks`).
    pub leading_whitespace: bool,
    /// Whether a `Move` or `Update` range of nothing but `STRUCTURAL_PUNCTUATION` is kept. Off in
    /// `MINIMAL`: the `Minimal` paintings leave a bracket or separator that merely shifted or sits
    /// in a changed pair alone. An inserted or deleted one is kept under every preset, because it
    /// is the edit (`type, subclass` gaining its `,`), and a bracket or `;` that enters or leaves
    /// goes with the code around it, as both halves of a pair do.
    pub structural_punctuation: bool,
    /// Whether every updated matched pair is highlighted whole (`argument` -> `i_am_an_argument`
    /// entirely marked) instead of narrowed to the differing middle. Off in both presets, because
    /// the corpus was painted narrow either way; reached via `--whole-updates` or the `M` panel.
    ///
    /// Construction-time, like every option after it: it changes which ranges
    /// `TextDiff::from_with_options` builds, so changing it rebuilds the diff
    /// ([`Self::needs_rebuild_from`]).
    ///
    /// `#[serde(default)]` on every field added after `RenderOptions` joined the saved config: a
    /// missing key would otherwise fail the whole config load and reset the theme too.
    #[serde(default)]
    pub whole_pair_updates: bool,
    /// Whether a node tagged as a pure reindent (`solve_nested_condition_collapse`'s `if let`-chain
    /// collapse, `WrapGrowth`) still paints `Move`. The presets disagree, matching
    /// `rust-next-font-imports-generator`'s separate `Minimal` and `Extended` paintings.
    ///
    /// Only for tagged nodes, never any column shift: position alone cannot tell a reindent from a
    /// real relocation (`rust-add-if`).
    ///
    /// Defaults to `true` when missing from a saved config, the behaviour before the field existed.
    #[serde(default = "paint_reindent_only_moves_default")]
    pub paint_reindent_only_moves: bool,
    /// Whether a node that kept its text and its place beside the edit on its row, and moved only
    /// because text was inserted or removed before it, still paints `Move`
    /// (`shellscript-ansible-ansible-a-small-add`). A displacement, unlike a reindent, leaves the
    /// row's content around the node unchanged, hence a separate field from
    /// [`Self::paint_reindent_only_moves`]. Read by `shifted_by_an_edit_beside_it` (single-row
    /// nodes) and `displaced_beside_an_edit_on_its_first_row` (multi-row). A multi-row node whose
    /// later rows all read the same, still in the construct that held it, is never a `Move`
    /// whatever this says: its body did not move.
    ///
    /// The presets disagree: `MINIMAL` paints as few bytes as it can, `EXTENDED` keeps the
    /// displaced span painted with the construct around it. Defaults to `true` when missing from a
    /// saved config.
    #[serde(default = "paint_displaced_moves_default")]
    pub paint_displaced_moves: bool,
    /// Whether a relocation the two walks describe over different extents paints on both sides.
    /// On, `reconcile_moves` reads such a pair as agreement and keeps both claims; off, it keeps
    /// only the more economical account. On, too, kept text one side's display filters paint
    /// moved is painted moved on the other side ([`ranges_for_options_pair`]).
    ///
    /// The presets disagree: mirroring a relocation onto the second panel doubles the bytes
    /// `MINIMAL` paints, while `EXTENDED` wants a `Move` that leads to a highlighted node.
    #[serde(default = "paint_resized_moves_default")]
    pub paint_resized_moves: bool,
    /// Whether a renamed identifier is highlighted whole on both sides instead of narrowed to the
    /// differing characters. On in `EXTENDED` only, per ground-truth invariant 16
    /// (`identifier_updates_are_painted_by_preset`): `getOpt` -> `getKey` is a different name, not a
    /// kept `get`.
    ///
    /// Narrower than [`Self::whole_pair_updates`]: comments, strings and markup text keep their
    /// narrow reading, because a changed year in a copyright line is still one changed year.
    #[serde(default)]
    pub whole_identifier_updates: bool,
    /// Whether the blanks between two painted ranges on one row are painted, so a
    /// highlight never breaks over whitespace (ground-truth invariant 5,
    /// `no_unpainted_whitespace_between_painted_regions`). On in `EXTENDED` only: `Minimal`
    /// paintings leave such a blank alone. A display filter like [`Self::leading_whitespace`]; see
    /// [`fill_whitespace_between_painted`] for which operation the blank takes.
    #[serde(default)]
    pub interior_whitespace: bool,
    /// Whether trailing whitespace that changed is painted: a row that kept its text but gained,
    /// lost or changed the whitespace after its last visible character, and a blank row of
    /// spaces added or removed (see `trailing_whitespace` for how rows are lined up). On in
    /// `EXTENDED` only, per ground-truth invariant 1: a `Minimal` painting never paints trailing
    /// whitespace, changed or not, and an `Extended` one paints every byte of a run that changed,
    /// as a run of nothing else.
    ///
    /// Construction-time: the ranges are built by `TextDiff::from_with_options` (and always by the
    /// line diff of a file without a grammar), and `ranges_for_options` keeps them only under this
    /// option.
    #[serde(default)]
    pub changed_trailing_whitespace: bool,
    /// Whether a changed word or number inside a comment or string, or a changed number in code,
    /// is highlighted whole instead of narrowed to the differing characters: `initialise` ->
    /// `Initialise` marks the whole word, `2021.04.07` -> `2021.04.17` marks `07` and `17`, never
    /// the separators beside them. On in `EXTENDED` only, per ground-truth invariant 31
    /// (`changed_parts_are_painted_whole`), which holds every painting `Extended` answers to, a
    /// lone one included; `Minimal` paintings keep the narrow reading.
    ///
    /// A part is a run of letters, digits, `_` and non-ASCII characters. Narrower than
    /// [`Self::whole_pair_updates`]: the rest of the string or comment stays unpainted, and an
    /// inserted or deleted part (`1.2` -> `1.2.3`) is still painted as the insertion it is.
    /// Construction-time.
    #[serde(default)]
    pub whole_word_updates: bool,
}

/// How the settings menu and the status bar name an option, and what the menu says it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionInfo {
    /// The settings menu's name for it, in plain words.
    pub name: &'static str,
    /// A few words for the status bar's badge.
    pub short: &'static str,
    /// What it changes, for the settings menu.
    pub description: &'static str,
}

/// [`RenderOptions::options`]'s names and descriptions, in the same order.
pub const OPTION_INFO: [OptionInfo; 10] = [
    OptionInfo {
        name: "Indentation of added lines",
        short: "indentation",
        description: "An added or removed line is colored from the left margin, its indentation \
            included, so a new block reads as one bar, and a word added inside a line takes the \
            space before it along. Off, only the code is colored.",
    },
    OptionInfo {
        name: "Brackets and commas that shifted",
        short: "punctuation",
        description: "A bracket, comma or semicolon that only shifted along with the code around \
            it is colored with that code. Punctuation that was added or removed is colored either \
            way.",
    },
    OptionInfo {
        name: "Changed text whole",
        short: "whole updates",
        description: "A changed word, string or number is colored entirely: \"1.2.3\" -> \
            \"1.2.4\" colors 1.2.4, not only the 4. Neither preset uses this.",
    },
    OptionInfo {
        name: "Re-indented code",
        short: "re-indented moves",
        description: "Code that kept its text and only gained or lost indentation, because a block \
            was wrapped around it or taken from around it, is colored as moved: `return x` inside \
            a new `if x:`.",
    },
    OptionInfo {
        name: "Code shifted by an edit beside it",
        short: "displaced moves",
        description: "Code that stayed on its line but slid along because something was added or \
            removed before it is colored as moved: `first, second` in `compute(first, second)` -> \
            `compute(extra, first, second)`.",
    },
    OptionInfo {
        name: "Moves through rewritten code",
        short: "reshaped moves",
        description: "When code is rewritten around a piece that moved, the two sides can measure \
            that piece differently: `age` going from a multi-line call into `Person(name, age)`. \
            On, it is colored as moved on both sides. Off, on one side or not at all.",
    },
    OptionInfo {
        name: "Renamed names whole",
        short: "whole names",
        description: "A renamed variable, function or type is colored entirely on both sides: \
            `count` -> `counter` colors all of `counter`, not only `er`. Comments and strings \
            still color only the letters that differ.",
    },
    OptionInfo {
        name: "Spaces between colored pieces",
        short: "spaces between",
        description: "The blank between two colored pieces on one line is colored too, so one edit \
            does not look like two with a gap: `var args x` -> `args := x`.",
    },
    OptionInfo {
        name: "Spaces at line ends",
        short: "trailing spaces",
        description: "Spaces or tabs added or removed at the end of a line that otherwise stayed \
            the same are colored, and so is an added or removed line of only spaces. Off, a line \
            whose only change is trailing whitespace looks unchanged.",
    },
    OptionInfo {
        name: "Changed words whole",
        short: "whole words",
        description: "A changed word or number in a comment or string, or a changed number in \
            code, is colored entirely: `initialise` -> `Initialise` colors the whole word, \
            `1.4.7` -> `1.4.10` colors `7` and `10`. Off, only the characters that differ.",
    },
];

/// [`RenderOptions::paint_reindent_only_moves`]'s serde default.
pub(crate) fn paint_reindent_only_moves_default() -> bool {
    true
}

/// [`RenderOptions::paint_displaced_moves`]'s serde default.
pub(crate) fn paint_displaced_moves_default() -> bool {
    true
}

/// [`RenderOptions::paint_resized_moves`]'s serde default.
pub(crate) fn paint_resized_moves_default() -> bool {
    true
}

impl RenderOptions {
    /// Every option off: the tightest reading of a diff.
    pub const MINIMAL: Self = Self {
        leading_whitespace: false,
        structural_punctuation: false,
        whole_pair_updates: false,
        paint_reindent_only_moves: false,
        paint_displaced_moves: false,
        paint_resized_moves: false,
        whole_identifier_updates: false,
        interior_whitespace: false,
        changed_trailing_whitespace: false,
        whole_word_updates: false,
    };
    /// The fullest reading of a diff: every option on except `whole_pair_updates`, which is
    /// outside the preset axis.
    pub const EXTENDED: Self = Self {
        leading_whitespace: true,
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
    /// The name [`Self::EXTENDED`] had in v0.6.
    #[deprecated(since = "0.7.0", note = "renamed to `RenderOptions::EXTENDED`")]
    pub const MAXIMAL: Self = Self::EXTENDED;

    /// Every option with its name and value, in settings-UI order. Indexes match [`Self::toggle`]
    /// and [`OPTION_INFO`].
    pub fn options(&self) -> [(&'static str, bool); 10] {
        let values = [
            self.leading_whitespace,
            self.structural_punctuation,
            self.whole_pair_updates,
            self.paint_reindent_only_moves,
            self.paint_displaced_moves,
            self.paint_resized_moves,
            self.whole_identifier_updates,
            self.interior_whitespace,
            self.changed_trailing_whitespace,
            self.whole_word_updates,
        ];
        std::array::from_fn(|i| (OPTION_INFO[i].name, values[i]))
    }

    /// Flips the option at [`Self::options`]'s index `i`; out of range is a no-op, not a panic.
    pub fn toggle(&mut self, i: usize) {
        match i {
            0 => self.leading_whitespace = !self.leading_whitespace,
            1 => self.structural_punctuation = !self.structural_punctuation,
            2 => self.whole_pair_updates = !self.whole_pair_updates,
            3 => self.paint_reindent_only_moves = !self.paint_reindent_only_moves,
            4 => self.paint_displaced_moves = !self.paint_displaced_moves,
            5 => self.paint_resized_moves = !self.paint_resized_moves,
            6 => self.whole_identifier_updates = !self.whole_identifier_updates,
            7 => self.interior_whitespace = !self.interior_whitespace,
            8 => self.changed_trailing_whitespace = !self.changed_trailing_whitespace,
            9 => self.whole_word_updates = !self.whole_word_updates,
            _ => {}
        }
    }

    /// Whether going from `previous` to these options changes which ranges the diff is built
    /// with, so a viewer has to rebuild it rather than re-filter the ranges it already has.
    ///
    /// Stated by exclusion, naming only the post-filters `ranges_for_options` applies, so a new
    /// field rebuilds by default: a needless rebuild costs time, a missing one shows a stale diff.
    pub fn needs_rebuild_from(&self, previous: &Self) -> bool {
        let post_filters_only = Self {
            leading_whitespace: previous.leading_whitespace,
            structural_punctuation: previous.structural_punctuation,
            interior_whitespace: previous.interior_whitespace,
            ..*self
        };
        post_filters_only != *previous
    }
}

impl Default for RenderOptions {
    /// The fullest rendering, so a config or script that never mentions these options gets
    /// everything painted rather than nothing.
    fn default() -> Self {
        Self::EXTENDED
    }
}

/// The characters [`RenderOptions::structural_punctuation`] treats as structural. Operators are
/// absent on purpose: `<` to `<=` is the whole edit, and dropping it reports a different diff.
pub(crate) const STRUCTURAL_PUNCTUATION: &[char] = &['(', ')', '[', ']', '{', '}', ',', ';', ':'];

/// Whether `text` is nothing but structural punctuation and whitespace. Empty text is not: a
/// zero-width range is the only mark one side has of what the other side gained or lost.
pub fn is_structural_only(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_whitespace() || STRUCTURAL_PUNCTUATION.contains(&c))
}

/// One side's ranges as `options` would paint them. Trailing whitespace is trimmed, except a range
/// that is a row's whole trailing run under [`RenderOptions::changed_trailing_whitespace`].
///
/// A surviving range describes the same edit under every option, only padded differently. The one
/// exceptions are the per-row split of [`RenderOptions::leading_whitespace`] and, under it, the
/// indentation a fold deleted out of a `Move` ([`fold_indentation_deleted`]).
pub fn ranges_for_options(
    ranges: &[RangeMatch],
    source: &str,
    options: RenderOptions,
) -> Vec<RangeMatch> {
    let result = ranges_for_options_impl(ranges, source, options);
    let result = fold_indentation_deleted(source, options, result);
    // Without the edited-row test a block only re-indented paints its first row's indentation too.
    let result = indentation_of_a_moved_block(source, options, result);
    let result = moves_between_painted(source, options, result, usize::MAX);
    // A partner a move took along can open a new gap (`<` of `<p v-if="parched">`, whose `>` the
    // walk moved), filled by a second pass over rows of ordinary length: on a longer one the
    // quotes of a string taken along would paint all of it
    // (`shellscript-pi-hole-pi-hole-sql-code-in-string-constant`).
    let result = moves_between_painted(source, options, result, MAX_ROW_FOR_MOVES_BETWEEN);
    let result = fill_whitespace_between_painted(source, options, result);
    joined_continuations(source, options, result)
}

/// A line continuation whose rows were joined into one is an edit like any other character. Under
/// [`RenderOptions::leading_whitespace`] the `\` (before the line break, as in shell, or
/// opening the next row, as in Vim script) and the blanks around it are painted `Delete` (or
/// `Insert` on the after side) when the painted ranges on both sides of it have their partners on
/// one row. `record \` / `name "$1" \` / `count "$2"` -> `item "$1" "$2"`
/// (`settings-example-bash`), `s:Pairs(` / `\ 'title', a:title,` -> `s:Header(a:title, ..`
/// (`settings-example-vim`). Under `MINIMAL` only the `\` is painted, with the blank after a `\`
/// opening its row when an edit follows, and the ranges either side may be unpainted ones: their
/// destinations place them all the same.
fn joined_continuations(
    source: &str,
    options: RenderOptions,
    mut result: Vec<RangeMatch>,
) -> Vec<RangeMatch> {
    if !source.contains('\\') {
        return result;
    }
    // `MINIMAL` paints the `\` alone, and the neighbours that place it may be unpainted.
    let minimal = !options.leading_whitespace;
    let text = SourceText::new(source);
    let offset = |row: usize, column: usize| {
        text.byte_index(
            crate::diff::text_range::SourceRow::from_raw(row),
            crate::diff::text_range::SourceColumn::from_raw(column),
        )
        .map(|offset| offset.get())
    };
    let mut painted: Vec<(usize, usize, usize)> = result
        .iter()
        .enumerate()
        .filter(|(_, range)| match range.operation {
            TextOperation::NotYetSet => false,
            TextOperation::Identical => minimal,
            _ => true,
        })
        .filter_map(|(index, range)| {
            let r = &range.source;
            Some((
                offset(r.start_row, r.start_column)?,
                offset(r.end_row, r.end_column)?,
                index,
            ))
        })
        .filter(|(start, end, _)| start < end)
        .collect();
    painted.sort_unstable();
    // `index`'s range when it is an insertion or deletion of all its row holds but a line
    // continuation: a row added or removed whole, which owns its own `\` (`  --enable-sys-lua \`,
    // `shellscript-freeciv-freeciv-add-and-remove-flags`; `\ 'wks': [..],`,
    // `vimscript-neovim-neovim-add-one-dict-entry`). Its continuation is painted with it.
    let whole_row_continuation = |index: usize| -> Option<(usize, usize)> {
        let range = &result[index];
        let r = &range.source;
        if !matches!(
            range.operation,
            TextOperation::Insert | TextOperation::Delete
        ) || r.start_row != r.end_row
        {
            return None;
        }
        let (from, to) = (
            offset(r.start_row, r.start_column)?,
            offset(r.end_row, r.end_column)?,
        );
        let row_start = source[..from].rfind('\n').map_or(0, |n| n + 1);
        let row_end = source[to..].find('\n').map_or(source.len(), |n| to + n);
        let (head, tail) = (&source[row_start..from], &source[to..row_end]);
        let trailing = tail.trim_end();
        if head.trim().is_empty() && trailing.trim_start() == "\\" {
            // Shell: ` \` closing the row.
            return Some((to, to + trailing.len()));
        }
        let lead = head.trim_start();
        if tail.trim().is_empty() && lead.starts_with('\\') && lead[1..].trim().is_empty() {
            // Vim script: `\ ` opening the row.
            let at = row_start + (head.len() - lead.len());
            return Some((at, from));
        }
        None
    };
    let whole_row_edit = |index: usize| whole_row_continuation(index).is_some();
    let mut added = Vec::new();
    for &(_, _, index) in &painted {
        if let Some((from, to)) = whole_row_continuation(index)
            && from < to
        {
            let (row, column) = text.position(from);
            added.push(RangeMatch {
                source: TextRange::new(row, column, row, column + (to - from)),
                destination: result[index].destination.clone(),
                operation: result[index].operation.clone(),
            });
        }
    }
    for pair in painted.windows(2) {
        let ((_, left_end, left), (right_start, _, right)) = (pair[0], pair[1]);
        if right_start <= left_end {
            continue;
        }
        let gap = &source[left_end..right_start];
        let (left_destination, right_destination) =
            (&result[left].destination, &result[right].destination);
        // A destination ending at a row's start ends on the row before, by its line break.
        let left_end_row = if left_destination.end_column == 0
            && left_destination.end_row > left_destination.start_row
        {
            left_destination.end_row - 1
        } else {
            left_destination.end_row
        };
        let joined = if minimal {
            left_end_row == right_destination.start_row
                // The line break in the gap, or ending the range before it (`(\n`).
                && (gap.contains('\n')
                    || (result[left].source.end_column == 0
                        && result[left].source.end_row > result[left].source.start_row))
                && !left_destination.is_zero()
                && !right_destination.is_zero()
        } else {
            left_destination.start_row == right_destination.start_row
        };
        if gap.matches('\\').count() != 1
            || gap.matches('\n').count() > 1
            || !gap
                .bytes()
                .all(|byte| matches!(byte, b' ' | b'\t' | b'\\' | b'\n'))
            || !joined
            || whole_row_edit(left)
            || whole_row_edit(right)
        {
            continue;
        }
        if minimal {
            // The `\`, and the blank after one that opens its row when an edit follows it (Vim
            // script's `\ 'title',` deleted whole).
            let at = left_end + gap.find('\\').unwrap_or(0);
            let mut end = at + 1;
            let opens_its_row = source[..at]
                .rsplit('\n')
                .next()
                .is_some_and(|head| head.trim().is_empty());
            let edit_follows = matches!(
                result[right].operation,
                TextOperation::Insert | TextOperation::Delete
            );
            if opens_its_row && edit_follows {
                end = right_start;
            }
            let operation = if result[right].operation == TextOperation::Insert
                || result[left].operation == TextOperation::Insert
            {
                TextOperation::Insert
            } else {
                TextOperation::Delete
            };
            let (row, column) = text.position(at);
            if end > at && !source[at..end].contains('\n') {
                added.push(RangeMatch {
                    source: TextRange::new(row, column, row, column + (end - at)),
                    destination: left_destination.clone(),
                    operation,
                });
            }
            continue;
        }
        let operation = if result[left].operation == TextOperation::Insert
            || result[right].operation == TextOperation::Insert
        {
            TextOperation::Insert
        } else {
            TextOperation::Delete
        };
        // Each row's piece of the gap; the line break itself is no character to paint.
        let mut piece_start = left_end;
        for piece in gap.split('\n') {
            if !piece.is_empty() {
                let (row, column) = text.position(piece_start);
                added.push(RangeMatch {
                    source: TextRange::new(row, column, row, column + piece.len()),
                    destination: result[left].destination.clone(),
                    operation: operation.clone(),
                });
            }
            piece_start += piece.len() + 1;
        }
    }
    result.extend(added);
    result
}

/// Under [`RenderOptions::leading_whitespace`], a `Move` that spans rows on this side and lands on
/// one row on the other folded those rows into one: each later row's indentation went with its
/// line break, but for the blank that now separates the joined pieces. `sub name {\n    my
/// ($track) = @_;\n    return ..` -> `sub name { my ($track) = @_; return .. }` deletes three
/// blanks of each indentation and moves the fourth (`settings-example-perl`).
fn fold_indentation_deleted(
    source: &str,
    options: RenderOptions,
    result: Vec<RangeMatch>,
) -> Vec<RangeMatch> {
    if !options.leading_whitespace {
        return result;
    }
    let lines: Vec<&str> = source.split('\n').collect();
    // The walk puts insertions on the after side only and deletions on the before side only: on
    // the after side the rows were unfolded, and their indentation is added.
    let edit = if result
        .iter()
        .any(|range| range.operation == TextOperation::Insert)
        && !result
            .iter()
            .any(|range| range.operation == TextOperation::Delete)
    {
        TextOperation::Insert
    } else {
        TextOperation::Delete
    };
    let mut out = Vec::with_capacity(result.len());
    for range in result {
        let (s, d) = (&range.source, &range.destination);
        let folded = range.operation == TextOperation::Move
            && s.end_row > s.start_row
            && d.start_row == d.end_row;
        if !folded {
            out.push(range);
            continue;
        }
        // Cut the range at each later row's indentation.
        let mut cursor = (s.start_row, s.start_column);
        for row in s.start_row + 1..=s.end_row {
            let Some(line) = lines.get(row) else { break };
            let indentation = line.len() - line.trim_start_matches([' ', '\t']).len();
            let row_end = if row == s.end_row {
                s.end_column
            } else {
                line.len()
            };
            // No blank is left after an opening bracket: `VALUES (` / `  7,` -> `VALUES (7,`
            // (`settings-example-sql`).
            // A `{` keeps its blank (`{ return city }`, `settings-example-swift`).
            let kept = if lines[row - 1].trim_end().ends_with(['(', '[']) {
                0
            } else {
                1
            };
            if indentation < kept + 1 || row_end <= indentation {
                continue;
            }
            // Up to the row's start stays a move, then the indentation's head is deleted.
            out.push(RangeMatch {
                source: TextRange::new(cursor.0, cursor.1, row, 0),
                destination: range.destination.clone(),
                operation: TextOperation::Move,
            });
            out.push(RangeMatch {
                source: TextRange::new(row, 0, row, indentation - kept),
                destination: range.destination.clone(),
                operation: edit.clone(),
            });
            cursor = (row, indentation - kept);
        }
        out.push(RangeMatch {
            source: TextRange::new(cursor.0, cursor.1, s.end_row, s.end_column),
            destination: range.destination.clone(),
            operation: TextOperation::Move,
        });
    }
    out
}

/// Under [`RenderOptions::leading_whitespace`], the first row of a block moved whole paints its
/// indentation with it, as the walk's merged `Move` paints the indentation of every later row: a
/// row opening with a `Move` at its indentation, holding an edit besides, whose last piece is a
/// `Move` running on into the next rows. `<h2>Next meeting</h2>` -> `<h3>Next meeting</h3>` moved
/// into a new `<section>` with the rows after it (`settings-example-html`). A block only
/// re-indented is left alone: the paintings mark its indentation change, not its rows
/// (`html-mozilla-firefox-firefox-remove-li-around-button`).
fn indentation_of_a_moved_block(
    source: &str,
    options: RenderOptions,
    mut result: Vec<RangeMatch>,
) -> Vec<RangeMatch> {
    if !options.leading_whitespace {
        return result;
    }
    let lines: Vec<&str> = source.split('\n').collect();
    // Per row: the index of the range starting at its indentation, and whether a `Move` starting
    // on it runs on past it.
    let mut opening: std::collections::HashMap<usize, usize> = Default::default();
    let mut runs_on: std::collections::HashSet<usize> = Default::default();
    let mut painted_before: std::collections::HashSet<usize> = Default::default();
    // Rows holding an edit besides the move: a block moved and changed, not only re-indented.
    let mut edited: std::collections::HashSet<usize> = Default::default();
    for (index, range) in result.iter().enumerate() {
        let r = &range.source;
        let Some(line) = lines.get(r.start_row) else {
            continue;
        };
        let indentation = line.len() - line.trim_start().len();
        if range.operation != TextOperation::Identical
            && r.start_column < indentation
            && r.end_row == r.start_row
            && r.end_column > r.start_column
        {
            painted_before.insert(r.start_row);
        }
        if matches!(
            range.operation,
            TextOperation::Update | TextOperation::Insert | TextOperation::Delete
        ) && r.end_column > r.start_column
        {
            edited.insert(r.start_row);
        }
        if range.operation != TextOperation::Move {
            continue;
        }
        if indentation > 0 && r.start_column == indentation {
            opening.insert(r.start_row, index);
        }
        if r.end_row > r.start_row + usize::from(r.end_column == 0) {
            runs_on.insert(r.start_row);
        }
    }
    for (row, index) in opening {
        if runs_on.contains(&row) && !painted_before.contains(&row) && edited.contains(&row) {
            result[index].source.start_column = 0;
        }
    }
    result
}

/// The widest row whose kept text between painted pieces [`moves_between_painted`] paints moved.
const MAX_ROW_FOR_MOVES_BETWEEN: usize = 120;

/// Under [`RenderOptions::paint_displaced_moves`] no kept text is left unpainted between two
/// painted pieces of one row: it is painted `Move`, as it no longer sits beside what it sat
/// beside (`largest = std::max(largest, ..)` -> `biggest = std::max<long>(biggest, ..)` moves
/// ` = std::max(` and, with its `(`, the rest up to the `)`, `settings-example-cpp`). On a row past
/// [`MAX_ROW_FOR_MOVES_BETWEEN`] only the narrower readings below apply. A bracket or a quote so painted takes its partner on the row along, so a pair is
/// painted at both ends or at neither. `"{label}: {total} square units"` ->
/// `"{label}: {total_area} square metres"` paints `} square ` between the two updates, and with
/// it the `{` before `total` (`settings-example-rust`).
pub(crate) fn moves_between_painted(
    source: &str,
    options: RenderOptions,
    result: Vec<RangeMatch>,
    // Rows wider than this are left as they are.
    widest_row: usize,
) -> Vec<RangeMatch> {
    if !options.paint_displaced_moves {
        return result;
    }
    let lines: Vec<&str> = source.split('\n').collect();
    // Each row's painted pieces, and which of them are moves.
    let mut moves: std::collections::HashMap<usize, Vec<(usize, usize)>> = Default::default();
    let mut painted: std::collections::HashMap<usize, Vec<(usize, usize)>> = Default::default();
    for range in &result {
        if matches!(
            range.operation,
            TextOperation::Identical | TextOperation::NotYetSet
        ) {
            continue;
        }
        let r = &range.source;
        for row in r.start_row..=r.end_row {
            let Some(line) = lines.get(row) else { continue };
            let from = if row == r.start_row {
                r.start_column
            } else {
                0
            };
            let to = if row == r.end_row {
                r.end_column
            } else {
                line.len()
            };
            let to = to.min(line.len());
            if from >= to || line[from..to].trim().is_empty() {
                continue;
            }
            painted.entry(row).or_default().push((from, to));
            if range.operation == TextOperation::Move {
                moves.entry(row).or_default().push((from, to));
            }
        }
    }
    // The gaps between consecutive painted pieces that a string or a painted bracket pair holds.
    let mut gaps: std::collections::HashMap<usize, Vec<(usize, usize)>> = Default::default();
    for (row, pieces) in painted.iter_mut() {
        pieces.sort_unstable();
        let line = lines[*row].as_bytes();
        if line.len() > widest_row {
            continue;
        }
        let partners = row_partners(line);
        // A string's text shifts between two edits of words or moves, not of punctuation or spacing
        // (`"file is null` between a removed blank and an added `,` stays,
        // `java-nextcloud-android-add-if-branch-with-reused-return`).
        let wordy = |(from, to): (usize, usize)| {
            line[from..to].iter().any(u8::is_ascii_alphanumeric)
                || moves.get(row).is_some_and(|m| m.contains(&(from, to)))
        };
        let mut reach = 0;
        let mut left = (0, 0);
        let is_move = |piece: (usize, usize)| moves.get(row).is_some_and(|m| m.contains(&piece));
        for (index, &(from, to)) in pieces.iter().enumerate() {
            // One word left between an edit and a move moved with it: `size.0, height: size.1` ->
            // `size[0], height: size[1]`, the `.` gone and `, height: size` moved, leaves `0`
            // where neither is (`settings-example-rust`).
            let lone_word_beside_a_move = from > reach
                && (is_move(left) != is_move((from, to)))
                && line[reach..from]
                    .iter()
                    .all(|&b| b.is_ascii_alphanumeric() || b == b'_');
            // Any kept text between two painted pieces of a row of ordinary length; past it a
            // minified or generated row's edits stay apart (`html-abs-lang-abs-version-update-in-
            // string`).
            let literal = line.len() <= MAX_ROW_FOR_MOVES_BETWEEN
                && from > reach
                && !line[reach..from].iter().all(u8::is_ascii_whitespace);
            if index > 0
                && (literal
                    || lone_word_beside_a_move
                    || from > reach
                        && within_one_construct(
                            line,
                            &partners,
                            reach,
                            from,
                            wordy(left) && wordy((from, to)),
                            left == (reach.wrapping_sub(1), reach) && to == from + 1,
                        ))
            {
                gaps.entry(*row).or_default().push((reach, from));
            }
            if to >= reach {
                left = (from, to);
            }
            reach = reach.max(to);
        }
    }
    // A row's moves from the walk take their partners along too (the opening `"` of
    // `printf("%s: %d square units\n", ..)`, whose `\n", label, ` the walk moved,
    // `settings-example-c`).
    // Only its quotes there: a bracket the walk moved alone has the rest of its construct told
    // by the walk (`}` of `{u"..."_ustr}`, `cpp-libreoffice-remove-return-value`).
    let mut quotes_only = std::collections::HashSet::new();
    for row in moves.keys() {
        if !gaps.contains_key(row) && lines.get(*row).is_some_and(|line| line.len() <= widest_row) {
            gaps.insert(*row, Vec::new());
            quotes_only.insert(*row);
        }
    }
    if gaps.is_empty() {
        return result;
    }

    // A piece `from..to` ((row, column) positions) of an `Identical` range. Its destination is
    // the same piece over there when the range is one row on both sides and as long, else the
    // whole destination.
    let cut =
        |range: &RangeMatch, from: (usize, usize), to: (usize, usize), operation: TextOperation| {
            let r = &range.source;
            let d = &range.destination;
            let same_shape = r.start_row == r.end_row
                && d.start_row == d.end_row
                && d.end_column - d.start_column == r.end_column - r.start_column;
            let destination = if same_shape {
                TextRange::new(
                    d.start_row,
                    d.start_column + (from.1 - r.start_column),
                    d.end_row,
                    d.start_column + (to.1 - r.start_column),
                )
            } else {
                d.clone()
            };
            RangeMatch {
                source: TextRange::new(from.0, from.1, to.0, to.1),
                destination,
                operation,
            }
        };
    // `range` with the moved columns of every row it covers carved out as `Move`.
    let split = |range: &RangeMatch,
                 moved: &std::collections::HashMap<usize, Vec<(usize, usize)>>|
     -> Vec<RangeMatch> {
        let r = &range.source;
        let (start, end) = ((r.start_row, r.start_column), (r.end_row, r.end_column));
        let mut pieces = Vec::new();
        let mut at = start;
        for row in r.start_row..=r.end_row {
            let Some(columns) = moved.get(&row) else {
                continue;
            };
            for &(from, to) in columns {
                let (from, to) = ((row, from).max(start), (row, to).min(end));
                if from >= to || from < at {
                    continue;
                }
                if at < from {
                    pieces.push(cut(range, at, from, TextOperation::Identical));
                }
                pieces.push(cut(range, from, to, TextOperation::Move));
                at = to;
            }
        }
        if pieces.is_empty() {
            return vec![range.clone()];
        }
        if at < end {
            pieces.push(cut(range, at, end, TextOperation::Identical));
        }
        pieces
    };

    // The kept columns of each row that become `Move`.
    let mut moved = gaps;
    // A bracket or quote moved, here or by the walk, takes its partner on the row along.
    for (row, columns) in moved.iter_mut() {
        let line = lines[*row].as_bytes();
        let partners = row_partners(line);
        let mut extra = Vec::new();
        let walked = moves.get(row).into_iter().flatten();
        for &(from, to) in columns.iter() {
            for column in from..to {
                if let Some(&partner) = partners.get(&column) {
                    extra.push(partner_piece(line, partner));
                }
            }
        }
        // The quoted stretches of the row: an interpolation's braces in one (`"{$this->title()}"`,
        // `settings-example-php`) take each other along as its quotes do.
        let quoted = |column: usize| {
            partners.iter().any(|(&open, &close)| {
                open < column
                    && column < close
                    && matches!(line[open], b'"' | b'\'' | b'`')
                    && line[close] == line[open]
            })
        };
        for &(from, to) in walked {
            for (column, byte) in line.iter().enumerate().take(to).skip(from) {
                if let Some(&partner) = partners.get(&column)
                    && (!quotes_only.contains(row)
                        || matches!(byte, b'"' | b'\'' | b'`')
                        // A tag's brackets, which `row_partners` pairs only around a name
                        // (`<author>` -> `<authorName>`, `settings-example-xml`).
                        || matches!(byte, b'<' | b'>')
                        || (quoted(column) && quoted(partner)))
                {
                    extra.push(partner_piece(line, partner));
                }
            }
        }
        // A tag moved takes its closing tag on the row along, and that one its own brackets:
        // `<p class="tagline">` moved moves `</p>` (`settings-example-html`).
        {
            let tags = tag_pairs(line);
            let mut queue: Vec<(usize, usize)> = columns.iter().chain(&extra).copied().collect();
            let mut seen: std::collections::HashSet<usize> = std::collections::HashSet::new();
            while let Some((from, to)) = queue.pop() {
                for column in from..to {
                    if !seen.insert(column) {
                        continue;
                    }
                    if let Some(&(close_from, close_to)) = tags.get(&column) {
                        extra.push((close_from, close_to));
                        queue.push((close_from, close_to));
                    }
                }
            }
        }
        columns.extend(extra);
        columns.sort_unstable();
        columns.dedup();
    }

    // Moved columns no range covers: kept text a narrowed update left out of its pieces
    // (`book["pages"]` -> `book.pages` deletes `["` and `"]` and keeps `pages`,
    // `settings-example-python`).
    let mut uncovered = Vec::new();
    {
        let mut covered: std::collections::HashMap<usize, Vec<(usize, usize, usize)>> =
            Default::default();
        for (index, range) in result.iter().enumerate() {
            let r = &range.source;
            for row in r.start_row..=r.end_row {
                if !moved.contains_key(&row) {
                    continue;
                }
                let Some(line) = lines.get(row) else { continue };
                let from = if row == r.start_row {
                    r.start_column
                } else {
                    0
                };
                let to = if row == r.end_row {
                    r.end_column
                } else {
                    line.len() + 1
                };
                covered.entry(row).or_default().push((from, to, index));
            }
        }
        for (row, columns) in &moved {
            let line = lines[*row];
            let spans = covered.get(row).map(Vec::as_slice).unwrap_or_default();
            for &(from, to) in columns {
                let mut column = from;
                while column < to {
                    if spans.iter().any(|&(f, t, _)| f <= column && column < t) {
                        column += 1;
                        continue;
                    }
                    let start = column;
                    while column < to && !spans.iter().any(|&(f, t, _)| f <= column && column < t) {
                        column += 1;
                    }
                    let piece = &line[start..column];
                    let lead = piece.len() - piece.trim_start().len();
                    let trimmed = piece.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    // The destination of the range just before it on the row.
                    let destination = spans
                        .iter()
                        .filter(|&&(_, t, _)| t <= start)
                        .max_by_key(|&&(_, t, _)| t)
                        .map_or_else(
                            || TextRange::new(*row, start, *row, start),
                            |&(_, _, index)| result[index].destination.clone(),
                        );
                    uncovered.push(RangeMatch {
                        source: TextRange::new(
                            *row,
                            start + lead,
                            *row,
                            start + lead + trimmed.len(),
                        ),
                        destination,
                        operation: TextOperation::Move,
                    });
                }
            }
        }
    }

    result
        .into_iter()
        .flat_map(|range| match range.operation {
            TextOperation::Identical => split(&range, &moved),
            _ => vec![range],
        })
        .chain(uncovered)
        .collect()
}

/// Whether the kept columns `from..to` between two painted pieces sit inside one construct: one
/// string (its closing or opening quote may be among them), or exactly the inside of a bracket
/// pair whose brackets are each painted on their own (`(3, 4)` -> `[3, 4]`, `size.0` ->
/// `size[0]`); not where a bracket is part of a larger edit (`slices.Sort[string](x)` ->
/// `sort.Strings(x)`, `go-caddyserver-caddy-multiple-solutions-interesting-case`). Kept code spanning several
/// tokens between two edits (`= &wrapperFs{key: ` between two renames, `go-caddy-rename-type`)
/// stays where it was, and so does a string's text between two edits that are not both of words.
fn within_one_construct(
    line: &[u8],
    partners: &std::collections::HashMap<usize, usize>,
    from: usize,
    to: usize,
    between_words: bool,
    lone_brackets: bool,
) -> bool {
    if line[from..to].iter().all(|b| b.is_ascii_whitespace()) {
        return false;
    }
    if from > 0
        && lone_brackets
        && partners.get(&(from - 1)) == Some(&to)
        && matches!(line[from - 1], b'(' | b'[' | b'{')
    {
        return true;
    }
    between_words
        && partners.iter().any(|(&open, &close)| {
            open < close
                && matches!(line[open], b'"' | b'\'' | b'`')
                && open <= from
                && to <= close + 1
                && (from.max(open + 1)..to.min(close)).any(|c| !line[c].is_ascii_whitespace())
        })
}

/// Each bracket and quote of a row with the column of its partner, both ways: brackets nest,
/// inside strings too (`"{label}"`), and a quote pairs with the next of its kind. A backslash escapes the byte after it.
/// The piece a partner at `column` paints: the byte, and the `$` or `#` in front of an
/// interpolation's `{` or the `\` in front of its `(` (`${total}`, `#{total}` and Swift's
/// `\(total)` open with one token, `settings-example-javascript`).
fn partner_piece(line: &[u8], column: usize) -> (usize, usize) {
    let sigil = column > 0
        && ((line[column] == b'{' && matches!(line[column - 1], b'$' | b'#'))
            || (line[column] == b'(' && line[column - 1] == b'\\'));
    (column - usize::from(sigil), column + 1)
}

/// Each opening tag's `<` on the row, mapped to its closing tag's whole span on the same row
/// (`<p class="x">..</p>`: the `<` of `<p` to `</p>`). A self-closing tag has none.
fn tag_pairs(line: &[u8]) -> std::collections::HashMap<usize, (usize, usize)> {
    let mut pairs = std::collections::HashMap::new();
    let mut open: Vec<(&[u8], usize)> = Vec::new();
    let mut column = 0;
    while column < line.len() {
        if line[column] != b'<' {
            column += 1;
            continue;
        }
        let closing = line.get(column + 1) == Some(&b'/');
        let name_start = column + 1 + usize::from(closing);
        let mut name_end = name_start;
        while name_end < line.len()
            && (line[name_end].is_ascii_alphanumeric()
                || matches!(line[name_end], b'-' | b':' | b'_'))
        {
            name_end += 1;
        }
        let Some(end) = line[name_end..]
            .iter()
            .position(|&b| b == b'>')
            .map(|p| name_end + p)
        else {
            break;
        };
        let name = &line[name_start..name_end];
        if !name.is_empty() {
            if closing {
                if let Some(at) = open.iter().rposition(|&(n, _)| n == name) {
                    let (_, open_at) = open.remove(at);
                    open.truncate(at);
                    pairs.insert(open_at, (column, end + 1));
                }
            } else if line[end - 1] != b'/' {
                open.push((name, column));
            }
        }
        column = end + 1;
    }
    pairs
}

fn row_partners(line: &[u8]) -> std::collections::HashMap<usize, usize> {
    let mut partners = std::collections::HashMap::new();
    let mut open: Vec<(u8, usize)> = Vec::new();
    let mut quote: Option<(u8, usize)> = None;
    let mut column = 0;
    while column < line.len() {
        let byte = line[column];
        // Swift's `\(` opens an interpolation (`"\(title()): .."`, `settings-example-swift`).
        if byte == b'\\' && quote.is_some() && line.get(column + 1) == Some(&b'(') {
            open.push((b'(', column + 1));
            column += 2;
            continue;
        }
        if byte == b'\\' {
            column += 2;
            continue;
        }
        if let Some((kind, at)) = quote
            && byte == kind
        {
            partners.insert(at, column);
            partners.insert(column, at);
            quote = None;
        } else {
            match byte {
                b'"' | b'\'' | b'`' if quote.is_none() => quote = Some((byte, column)),
                b'(' | b'[' | b'{' => open.push((byte, column)),
                b')' | b']' | b'}' => {
                    let wanted = match byte {
                        b')' => b'(',
                        b']' => b'[',
                        _ => b'{',
                    };
                    if let Some(&(kind, at)) = open.last()
                        && kind == wanted
                    {
                        open.pop();
                        partners.insert(at, column);
                        partners.insert(column, at);
                    }
                }
                _ => {}
            }
        }
        column += 1;
    }
    // A tag's angle brackets pair too, outside strings: a `<` opening a name, `/` or `!`, with
    // the next `>` before any other `<` (`<h1>` and `</h1>` around moved text paint whole,
    // `settings-example-vue`).
    let mut column = 0;
    while column < line.len() {
        if line[column] == b'<'
            && !partners.contains_key(&column)
            && line
                .get(column + 1)
                .is_some_and(|next| next.is_ascii_alphabetic() || matches!(next, b'/' | b'!'))
        {
            let mut close = column + 1;
            while close < line.len() && !matches!(line[close], b'<' | b'>') {
                close += 1;
            }
            if line.get(close) == Some(&b'>') {
                partners.insert(column, close);
                partners.insert(close, column);
                column = close;
            }
        }
        column += 1;
    }
    partners
}

/// Paints the blanks between two painted ranges on one row under
/// [`RenderOptions::interior_whitespace`], so one edit does not read as two with a hole between
/// them. The walk already merges two ranges of one operation over the whitespace between them;
/// what is left is mostly a blank between two operations, which no node owns.
///
/// Which operation the blank takes follows the `Extended` paintings, which split close to evenly
/// between the two sides except in two shapes: beside an `Update` the blank goes to the other side
/// (the rename is the token, not its spacing), and after a `,` it stays with the comma. A word
/// added or removed mid-row, which owns the blank before it, leaves the blank after it to an
/// `Update` that follows (` mut` + ` biggest`). Elsewhere, between a `Move` and an `Insert` or
/// `Delete`, the right one takes it: `ROUND(total * 1.10, 2) WHERE` paints the blank before the
/// moved `WHERE` with it, `(id, full_name, email, status)` the blank before the added `email`
/// (`settings-example-sql`); an `Insert` or `Delete` before a `Move` takes it too. A blank
/// the edit added rather than kept belongs to it (`"{} {biggest:?}"`,
/// `settings-example-rust`), which this pass cannot tell without the other side's text.
///
/// The rule trusts both neighbours: beside a range painted wrongly, most often a `Move` the
/// painting leaves alone, the blank is painted wrongly too. `MINIMAL` does not fill even between
/// two ranges of one operation: the blanks the walk leaves there are more often unpainted than not
/// in the `Minimal` paintings.
pub(crate) fn fill_whitespace_between_painted(
    source: &str,
    options: RenderOptions,
    mut result: Vec<RangeMatch>,
) -> Vec<RangeMatch> {
    if !options.interior_whitespace {
        return result;
    }
    let text = SourceText::new(source);
    let byte_range = |range: &TextRange| -> Option<(usize, usize)> {
        let start = text.byte_index(
            crate::diff::text_range::SourceRow::from_raw(range.start_row),
            crate::diff::text_range::SourceColumn::from_raw(range.start_column),
        )?;
        let end = text.byte_index(
            crate::diff::text_range::SourceRow::from_raw(range.end_row),
            crate::diff::text_range::SourceColumn::from_raw(range.end_column),
        )?;
        Some((start.get(), end.get()))
    };
    // `(start, end, index)` of every painted range, in byte order.
    let mut painted: Vec<(usize, usize, usize)> = result
        .iter()
        .enumerate()
        .filter(|(_, range)| {
            matches!(
                range.operation,
                TextOperation::Move
                    | TextOperation::Update
                    | TextOperation::Insert
                    | TextOperation::Delete
            )
        })
        .filter_map(|(index, range)| {
            let (start, end) = byte_range(&range.source)?;
            (start < end).then_some((start, end, index))
        })
        .collect();
    painted.sort_unstable();

    let rank = |operation: &TextOperation| match operation {
        TextOperation::Insert | TextOperation::Delete => 2,
        TextOperation::Move => 1,
        _ => 0,
    };
    let mut fills = Vec::new();
    // The end of the painting so far, and the range that reaches it.
    let mut reach: Option<(usize, usize)> = None;
    for &(start, end, index) in &painted {
        if let Some((left_end, left_index)) = reach
            && start > left_end
            && source[left_end..start]
                .bytes()
                .all(|byte| byte == b' ' || byte == b'\t')
        {
            let (left, right) = (&result[left_index], &result[index]);
            let beside_an_update =
                left.operation == TextOperation::Update || right.operation == TextOperation::Update;
            // A word added or removed mid-row owns the blank before it, so the blank after it goes
            // to the update that follows: `let largest` -> `let mut biggest` paints ` mut` and
            // ` biggest` (`settings-example-rust`). At a row's start the word keeps both
            // (`public Charset` -> `String` deletes `public `), and after a `,` the comma does.
            let owned_by_the_update = right.operation == TextOperation::Update
                && matches!(
                    left.operation,
                    TextOperation::Insert | TextOperation::Delete
                )
                && !source[..left_end].ends_with(',')
                && {
                    let left_start = byte_range(&left.source).map_or(0, |(start, _)| start);
                    // Not a bracket: `[String: Any]` -> `Reading` replaces a type, whose `[` owns no blank
                    // (`settings-example-swift`).
                    source[left_start..]
                        .chars()
                        .next()
                        .is_some_and(|c| !matches!(c, '(' | '[' | '{' | '<'))
                        && {
                            let before_left = source[..left_start].trim_end_matches([' ', '\t']);
                            before_left.len() < left_start
                                && !before_left.ends_with('\n')
                                && !before_left.is_empty()
                        }
                };
            // `"age", age` of a removed map: the deleted head opens its row and the moved last
            // value runs to the row's end, so the blank between them goes with the value. A value
            // moved with its own `,` (`name,` on the row above) leaves it to the comma before.
            let row_head_then_moved_tail = right.operation == TextOperation::Move
                && matches!(
                    left.operation,
                    TextOperation::Insert | TextOperation::Delete
                )
                && byte_range(&left.source).is_some_and(|(left_start, _)| {
                    let row_start = source[..left_start].rfind('\n').map_or(0, |n| n + 1);
                    source[row_start..left_start].trim().is_empty()
                })
                && byte_range(&right.source).is_some_and(|(_, right_end)| {
                    source[right_end..]
                        .split('\n')
                        .next()
                        .is_some_and(|rest| rest.trim().is_empty())
                        && !source[..right_end].ends_with(',')
                });
            let keeps_left = if owned_by_the_update {
                false
            } else if beside_an_update {
                right.operation == TextOperation::Update
            } else {
                (source[..left_end].ends_with(',') && !row_head_then_moved_tail)
                    || rank(&left.operation) == rank(&right.operation)
            };
            // The added word owns the blank before it, when kept text precedes that blank.
            if owned_by_the_update && let Some((left_start, _)) = byte_range(&left.source) {
                let blank_start = source[..left_start].trim_end_matches([' ', '\t']).len();
                let unpainted = !painted
                    .iter()
                    .any(|&(start, end, _)| start < left_start && blank_start < end);
                if unpainted {
                    let row_start = source[..blank_start].rfind('\n').map_or(0, |n| n + 1);
                    let row = left.source.start_row;
                    fills.push(RangeMatch {
                        source: TextRange::new(
                            row,
                            blank_start - row_start,
                            row,
                            left_start - row_start,
                        ),
                        destination: left.destination.clone(),
                        operation: left.operation.clone(),
                    });
                }
            }
            // The rest of a row's indentation after the part a re-indent added or removed moves
            // with the row's first token: `node:` under a new `matrix:` paints `  ` added and the
            // shared indentation moved with the renamed key (`settings-example-yaml`).
            let rest_of_indentation = matches!(
                left.operation,
                TextOperation::Insert | TextOperation::Delete
            ) && left.source.start_column == 0
                && left.source.start_row == left.source.end_row
                && matches!(right.operation, TextOperation::Move | TextOperation::Update)
                && byte_range(&left.source)
                    .is_some_and(|(left_start, _)| source[left_start..start].trim().is_empty());
            let (destination, operation) = if rest_of_indentation {
                (right.destination.clone(), TextOperation::Move)
            } else {
                let chosen = if keeps_left { left } else { right };
                (chosen.destination.clone(), chosen.operation.clone())
            };
            let row_start = source[..left_end]
                .rfind('\n')
                .map_or(0, |newline| newline + 1);
            // Both ends are on the row of `right`'s start, which `right.source` names.
            let row = right.source.start_row;
            fills.push(RangeMatch {
                source: TextRange::new(row, left_end - row_start, row, start - row_start),
                destination,
                operation,
            });
        }
        if reach.is_none_or(|(left_end, _)| end >= left_end) {
            reach = Some((end, index));
        }
    }
    result.extend(fills);
    result
}

pub(crate) fn ranges_for_options_impl(
    ranges: &[RangeMatch],
    source: &str,
    options: RenderOptions,
) -> Vec<RangeMatch> {
    let lines: Vec<&str> = source.split('\n').collect();

    // Rows holding matched (non-`Insert`/`Delete`) content, whose indentation an `Insert`/`Delete`
    // must not grow over.
    let mut matched_rows = std::collections::HashSet::new();
    for range_match in ranges {
        if !matches!(
            range_match.operation,
            TextOperation::Insert | TextOperation::Delete
        ) {
            let source = &range_match.source;
            // An end at column 0 excludes that row, so a newline range must not veto the wholly
            // new line after it (`rust-hello-world-added-message`).
            // So does an end inside the row's indentation: the walk merges kept text over the
            // line break and the blanks after it, which leaves an added element's row bare
            // (`xml-nextcloud-android-add-one-element`, `settings-example-vue`).
            let only_indentation = source.end_row > source.start_row
                && lines.get(source.end_row).is_some_and(|line| {
                    line.get(..source.end_column)
                        .is_some_and(|head| head.chars().all(|c| c == ' ' || c == '\t'))
                });
            let last_touched_row = if (source.end_column == 0 || only_indentation)
                && source.end_row > source.start_row
            {
                source.end_row - 1
            } else {
                source.end_row
            };
            // A range starting at its row's end holds only that row's line break.
            let first_touched_row = if source.end_row > source.start_row
                && lines
                    .get(source.start_row)
                    .is_some_and(|line| source.start_column >= line.len())
            {
                source.start_row + 1
            } else {
                source.start_row
            };
            matched_rows.extend(first_touched_row..=last_touched_row);
        }
    }
    let move_starts: std::collections::HashSet<(usize, usize)> = ranges
        .iter()
        .filter(|range| range.operation == TextOperation::Move)
        .map(|range| (range.source.start_row, range.source.start_column))
        .collect();

    ranges
        .iter()
        .flat_map(|range_match| {
            // Kept although unpainted: `line_operations` colours rows from them.
            if range_match.operation == TextOperation::Identical
                || range_match.operation == TextOperation::NotYetSet
            {
                return vec![range_match.clone()];
            }

            // Built only for changed trailing whitespace, and nothing to trim: the run is the edit.
            if options.changed_trailing_whitespace
                && matches!(
                    range_match.operation,
                    TextOperation::Insert | TextOperation::Delete
                )
                && super::trailing_whitespace::is_trailing_run(&lines, &range_match.source)
            {
                return vec![range_match.clone()];
            }

            // Indentation that is syntax, shown under every preset (`syntax_indentation`).
            if super::syntax_indentation::is_syntax_indentation_run(&lines, range_match) {
                return vec![range_match.clone()];
            }

            // Built only for a new line break's indentation; the option is what shows it.
            if matches!(
                range_match.operation,
                TextOperation::Insert | TextOperation::Delete
            ) && super::new_line_breaks::is_indentation_run(&lines, &range_match.source)
            {
                return if options.leading_whitespace {
                    vec![range_match.clone()]
                } else {
                    Vec::new()
                };
            }

            if !options.leading_whitespace
                && matches!(
                    range_match.operation,
                    TextOperation::Insert | TextOperation::Delete | TextOperation::Move
                )
                && range_match.source.start_row != range_match.source.end_row
            {
                // Skips `narrow_one_range`, whose leading-whitespace extension would grow a piece
                // back over the indentation this split drops.
                let pieces = split_into_per_row_pieces(&lines, range_match);
                if range_match.operation != TextOperation::Move {
                    return pieces;
                }
                // A moved block's rows are filtered one by one, so a row holding only a bracket
                // drops like a single-row move of it would - unless the bracket fills its row and
                // pairs with one inside the move: a moved `for` keeps its closing `}` row, as an
                // inserted block keeps its brace rows. A `}` closing a block opened outside the
                // move, or a `(` ending a row the move only starts on, still drops.
                let whole_block = brackets_pair_up(&lines, &range_match.source);
                return pieces
                    .iter()
                    .filter_map(|piece| {
                        if whole_block && fills_its_row(&lines, &piece.source) {
                            Some(piece.clone())
                        } else {
                            narrow_one_range(&lines, &matched_rows, options, piece)
                        }
                    })
                    .collect();
            }

            // A separator the walk parted from the moved value after it, a blank between them
            // (`:` of `"city": city` -> `city: city`, `settings-example-swift`), stays painted
            // with it, as it would have inside one range.
            let parted_separator = range_match.operation == TextOperation::Move
                && range_match.source.start_row == range_match.source.end_row
                && lines.get(range_match.source.end_row).is_some_and(|line| {
                    let rest = line.get(range_match.source.end_column..).unwrap_or("");
                    let blanks = rest.len() - rest.trim_start_matches([' ', '\t']).len();
                    blanks > 0
                        && move_starts.contains(&(
                            range_match.source.end_row,
                            range_match.source.end_column + blanks,
                        ))
                });
            let options = if parted_separator {
                RenderOptions {
                    structural_punctuation: true,
                    ..options
                }
            } else {
                options
            };
            narrow_one_range(&lines, &matched_rows, options, range_match)
                .into_iter()
                .collect()
        })
        .collect()
}

/// One range under `options`, except the per-row split: the structural-punctuation filter, the
/// trailing trim, then the leading trim or extension.
pub(crate) fn narrow_one_range(
    lines: &[&str],
    matched_rows: &std::collections::HashSet<usize>,
    options: RenderOptions,
    range_match: &RangeMatch,
) -> Option<RangeMatch> {
    if !options.structural_punctuation
        && !matches!(
            range_match.operation,
            TextOperation::Insert | TextOperation::Delete
        )
        && !is_bracket_swap(lines, range_match)
    {
        match range_is_structural_only(lines, &range_match.source) {
            Some(true) => return None,
            Some(false) => {}
            // Unreadable: a display filter must not drop what it cannot interpret.
            None => return Some(range_match.clone()),
        }
    }
    let mut trimmed = range_match.clone();
    trimmed.source = trim_trailing_whitespace(lines, &range_match.source)?;
    if options.leading_whitespace {
        if matches!(
            range_match.operation,
            TextOperation::Insert | TextOperation::Delete
        ) && !matched_rows.contains(&trimmed.source.start_row)
        {
            trimmed.source = extend_leading_whitespace(lines, &trimmed.source);
        }
    } else {
        trimmed.source = trim_leading_whitespace(lines, &trimmed.source)?;
    }
    Some(trimmed)
}

/// Whether `range_match` is one bracket updated into another: `(` -> `[` of a rebracketed list
/// (`solve_rebracketed_lists`). The bracket is the edit, as an inserted one is, so the `Minimal`
/// paintings mark it (`settings-example-rust`). Not half of a doubled bracket: the changed middle
/// of shell's `]` -> `]]` is a `]` added (`settings-example-bash`).
fn is_bracket_swap(lines: &[&str], range_match: &RangeMatch) -> bool {
    let range = &range_match.source;
    let Some(row) = lines.get(range.start_row).map(|line| line.as_bytes()) else {
        return false;
    };
    let at = range.start_column;
    // One byte, ending its row as `(row + 1, 0)` too (`(18.5, 24.0)` -> `[18.5, 24.0]`'s `)`,
    // `settings-example-swift`).
    let one_byte = (range.start_row == range.end_row && range.end_column == at + 1)
        || (range.end_row == range.start_row + 1 && range.end_column == 0 && at + 1 == row.len());
    range_match.operation == TextOperation::Update
        && one_byte
        && row.get(at).is_some_and(|byte| {
            b"()[]{}".contains(byte)
                && at.checked_sub(1).and_then(|i| row.get(i)) != Some(byte)
                && row.get(at + 1) != Some(byte)
        })
}

/// Whether every bracket in `range` pairs with one inside it, read naively (brackets in strings
/// and comments count too, which can only make a block read as unbalanced and so drop a row).
fn brackets_pair_up(lines: &[&str], range: &TextRange) -> bool {
    let mut open = Vec::new();
    for row in range.start_row..=range.end_row {
        let Some(line) = lines.get(row) else {
            return false;
        };
        let from = if row == range.start_row {
            range.start_column
        } else {
            0
        }
        .min(line.len());
        let to = if row == range.end_row {
            range.end_column
        } else {
            line.len()
        }
        .min(line.len());
        for byte in line.as_bytes()[from..to.max(from)].iter() {
            match byte {
                b'(' | b'[' | b'{' => open.push(*byte),
                b')' | b']' | b'}' => {
                    let opener = match byte {
                        b')' => b'(',
                        b']' => b'[',
                        _ => b'{',
                    };
                    if open.pop() != Some(opener) {
                        return false;
                    }
                }
                _ => {}
            }
        }
    }
    open.is_empty()
}

/// Whether a one-row `range` holds all of its row but the indentation and trailing blanks.
fn fills_its_row(lines: &[&str], range: &TextRange) -> bool {
    lines.get(range.start_row).is_some_and(|line| {
        let content_start = line.len() - line.trim_start().len();
        let content_end = line.trim_end().len();
        range.start_row == range.end_row
            && range.start_column == content_start
            && range.end_column == content_end
    })
}

/// A multi-row `Insert`/`Delete` as one piece per row, each trimmed to its own content; a blank row
/// gives no piece. Every piece keeps the range's destination, which for `Insert`/`Delete` is a
/// placeholder anchor, not a per-row position.
pub(crate) fn split_into_per_row_pieces(
    lines: &[&str],
    range_match: &RangeMatch,
) -> Vec<RangeMatch> {
    let source = &range_match.source;
    (source.start_row..=source.end_row)
        .filter_map(|row| {
            let line = *lines.get(row)?;
            let start_column = if row == source.start_row {
                source.start_column
            } else {
                0
            }
            .min(line.len());
            let end_column = if row == source.end_row {
                source.end_column
            } else {
                line.len()
            }
            .min(line.len());
            let row_range = TextRange::new(row, start_column, row, end_column);
            let row_range = trim_trailing_whitespace(lines, &row_range)?;
            let row_range = trim_leading_whitespace(lines, &row_range)?;
            Some(RangeMatch {
                source: row_range,
                destination: range_match.destination.clone(),
                operation: range_match.operation.clone(),
            })
        })
        .collect()
}

/// `range` with trailing whitespace (including newlines) removed, or `None` if only whitespace
/// remains. Narrows `source` only; see [`trim_leading_whitespace`].
pub(crate) fn trim_trailing_whitespace(lines: &[&str], range: &TextRange) -> Option<TextRange> {
    let (start_row, start_column) = (range.start_row, range.start_column);
    let (mut end_row, mut end_column) = (range.end_row, range.end_column);

    loop {
        if (start_row, start_column) >= (end_row, end_column) {
            return None;
        }
        // A range through the end of a file with no final newline ends one row past the last
        // line; step back rather than drop the whole range (`python-api-change`).
        if end_row >= lines.len() {
            end_row = end_row.checked_sub(1)?;
            end_column = lines.get(end_row)?.len();
            continue;
        }
        let line = *lines.get(end_row)?;
        let column = end_column.min(line.len());
        match line[..column].chars().next_back() {
            Some(c) if c.is_whitespace() => end_column = column - c.len_utf8(),
            // At column 0 the previous character is the previous row's newline.
            None => {
                end_row = end_row.checked_sub(1)?;
                end_column = lines.get(end_row)?.len();
            }
            Some(_) => break,
        }
    }
    Some(TextRange::new(start_row, start_column, end_row, end_column))
}

/// `range` with leading whitespace (including newlines) removed, or `None` if only whitespace
/// remains.
///
/// Narrows `source` only: `destination` is a position in the other file, whose text this cannot
/// see, and cross-panel navigation jumps to it.
pub(crate) fn trim_leading_whitespace(lines: &[&str], range: &TextRange) -> Option<TextRange> {
    let (mut start_row, mut start_column) = (range.start_row, range.start_column);
    let (end_row, end_column) = (range.end_row, range.end_column);

    loop {
        if (start_row, start_column) >= (end_row, end_column) {
            return None;
        }
        let line = *lines.get(start_row)?;
        match line[start_column.min(line.len())..].chars().next() {
            Some(c) if c.is_whitespace() => start_column += c.len_utf8(),
            // Past the row's end: step over its newline.
            None => {
                start_row += 1;
                start_column = 0;
            }
            Some(_) => break,
        }
    }
    Some(TextRange::new(start_row, start_column, end_row, end_column))
}

/// `range` grown back to column 0 when only whitespace precedes it on its start row. A node's
/// range never includes its indentation, and the corpus paints a whole new line's indentation as
/// part of the insertion (`rust-add-value-to-enum`).
///
/// Whitespace alone cannot say whether the indentation belongs to matched content sharing the row
/// (`const ` inserted before a moved declaration, `cpp-add-const-correctness`), so the caller
/// vetoes rows holding matched ranges. Grows `source` only.
pub(crate) fn extend_leading_whitespace(lines: &[&str], range: &TextRange) -> TextRange {
    let Some(line) = lines.get(range.start_row) else {
        return range.clone();
    };
    let prefix_end = range.start_column.min(line.len());
    // A char boundary: a node start or a start `trim_trailing_whitespace` left untouched.
    if line[..prefix_end].chars().all(char::is_whitespace) {
        TextRange::new(range.start_row, 0, range.end_row, range.end_column)
    } else {
        range.clone()
    }
}

/// Whether every character `range` covers is structural punctuation or whitespace. `None` if the
/// range falls outside the source.
pub(crate) fn range_is_structural_only(lines: &[&str], range: &TextRange) -> Option<bool> {
    if range.start_row > range.end_row {
        return None;
    }
    let mut saw_any = false;
    for row in range.start_row..=range.end_row {
        let line = *lines.get(row)?;
        let start = if row == range.start_row {
            range.start_column
        } else {
            0
        };
        let end = if row == range.end_row {
            range.end_column
        } else {
            line.len()
        };
        if start > line.len() || end > line.len() || start > end {
            return None;
        }
        let covered = line.get(start..end)?;
        if !covered.is_empty() {
            saw_any = true;
            if !is_structural_only(covered) {
                return Some(false);
            }
        }
        // The newline between rows is whitespace, so an all-blank multi-row range is structural.
        if row < range.end_row {
            saw_any = true;
        }
    }
    // A zero-width placeholder is not structural (see `is_structural_only`).
    Some(saw_any)
}

/// Both sides' [`ranges_for_options`], read as one diff: under
/// [`RenderOptions::paint_resized_moves`] ("Moves through rewritten code": a moved piece painted
/// on both sides) kept text one side's display filter paints `Move` is painted `Move` on the other
/// side too, where nothing else paints it. A pair shares its fate, and
/// the filters that paint kept text read one side's rows only: `largest <- max(sapply(boxes,
/// area))` -> `biggest <- max(sapply(boxes, area), na.rm = TRUE)` paints ` <- max(sapply(boxes,
/// area)` moved between the after row's two edits, and the before row, whose only edit is its
/// first word, takes it along (`settings-example-r`).
///
/// Only text the walk called `Identical` is carried across: its partner is the same text at the
/// range's `destination`, so a byte maps to a byte. The walk's own moves are painted on both sides
/// already.
pub fn ranges_for_options_pair(
    before_ranges: &[RangeMatch],
    before: &str,
    after_ranges: &[RangeMatch],
    after: &str,
    options: RenderOptions,
) -> [Vec<RangeMatch>; 2] {
    let mut shown = [
        ranges_for_options(before_ranges, before, options),
        ranges_for_options(after_ranges, after, options),
    ];
    if options.interior_whitespace {
        shown = separators_join_updates(shown, before, after);
        shown = folded_line_breaks(shown, before, after);
        shown = blanks_without_partners(shown, before, after);
        shown = blanks_moved_ahead(shown, before, after);
        shown = moved_indentation(shown, before, after);
        shown = blanks_lead_added_items(shown, before, after);
        shown = folded_rows_indentation(shown, before, after);
        shown = new_list_heads(shown, before, after);
    }
    if !options.paint_resized_moves {
        return shown;
    }
    let texts = [SourceText::new(before), SourceText::new(after)];
    let to_before = moves_carried_across(after_ranges, &shown[1], &texts[1], &shown[0], &texts[0]);
    let to_after = moves_carried_across(before_ranges, &shown[0], &texts[0], &shown[1], &texts[1]);
    shown[0].extend(to_before);
    shown[1].extend(to_after);
    if options.interior_whitespace {
        shown = openers_follow_moved_closers(shown, before, after);
        shown = blanks_between_moves(shown, before, after);
        shown = moved_blanks_mirrored(shown, before, after);
    }
    shown
}

/// Under `Extended`, a bracket pair shares its fate: a moved closing bracket whose opening one on
/// its row is unpainted, and reads the same at its partner's place, moves it too, as the walk
/// already moves a closing bracket after its moved opener. `{total}` -> `{totalCount}` moves the
/// `{` with the `}` the longer name pushed right (`settings-example-tsx`).
fn openers_follow_moved_closers(
    shown: [Vec<RangeMatch>; 2],
    before: &str,
    after: &str,
) -> [Vec<RangeMatch>; 2] {
    let lines: [Vec<&[u8]>; 2] = [
        before.split('\n').map(str::as_bytes).collect(),
        after.split('\n').map(str::as_bytes).collect(),
    ];
    let mut shown = shown;
    for side in 0..2 {
        let other = 1 - side;
        let painted = |row: usize, column: usize| {
            shown[side].iter().any(|r| {
                !matches!(
                    r.operation,
                    TextOperation::Identical | TextOperation::NotYetSet
                ) && (r.source.start_row, r.source.start_column) <= (row, column)
                    && (row, column) < (r.source.end_row, r.source.end_column)
            })
        };
        let mut added = Vec::new();
        for range in &shown[side] {
            let (s, d) = (&range.source, &range.destination);
            if range.operation != TextOperation::Move
                || s.start_row != s.end_row
                || s.end_column != s.start_column + 1
                || d.start_row != d.end_row
            {
                continue;
            }
            let (Some(line), Some(other_line)) =
                (lines[side].get(s.start_row), lines[other].get(d.start_row))
            else {
                continue;
            };
            let Some(&closer) = line.get(s.start_column) else {
                continue;
            };
            if !matches!(closer, b')' | b']' | b'}') {
                continue;
            }
            let (Some(&opener), Some(&other_opener)) = (
                row_partners(line).get(&s.start_column),
                row_partners(other_line).get(&d.start_column),
            ) else {
                continue;
            };
            if opener >= s.start_column
                || painted(s.start_row, opener)
                || line.get(opener) != other_line.get(other_opener)
            {
                continue;
            }
            added.push(RangeMatch {
                source: TextRange::new(s.start_row, opener, s.start_row, opener + 1),
                destination: TextRange::new(
                    d.start_row,
                    other_opener,
                    d.start_row,
                    other_opener + 1,
                ),
                operation: TextOperation::Move,
            });
        }
        shown[side].extend(added);
    }
    shown
}

/// Under `Extended`, the blanks between two moves on a row, left unpainted because one of the
/// moves was carried across after the fill ([`fill_whitespace_between_painted`]), move with them
/// when the partners stand the same blanks apart: `[ $# -gt 0 ]` -> `[[ $# -gt 0 ]]`
/// (`settings-example-bash`).
fn blanks_between_moves(
    shown: [Vec<RangeMatch>; 2],
    before: &str,
    after: &str,
) -> [Vec<RangeMatch>; 2] {
    let lines: [Vec<&str>; 2] = [before.split('\n').collect(), after.split('\n').collect()];
    let mut shown = shown;
    for side in 0..2 {
        let other = 1 - side;
        let mut moves: Vec<&RangeMatch> = shown[side]
            .iter()
            .filter(|r| r.operation == TextOperation::Move)
            .collect();
        moves.sort_by_key(|r| (r.source.start_row, r.source.start_column));
        let painted = |row: usize, column: usize| {
            shown[side].iter().any(|r| {
                !matches!(
                    r.operation,
                    TextOperation::Identical | TextOperation::NotYetSet
                ) && (r.source.start_row, r.source.start_column) <= (row, column)
                    && (row, column) < (r.source.end_row, r.source.end_column)
            })
        };
        let mut added = Vec::new();
        for pair in moves.windows(2) {
            let (left, right) = (pair[0], pair[1]);
            let (l, r) = (&left.source, &right.source);
            if l.end_row != r.start_row || l.end_column >= r.start_column {
                continue;
            }
            let Some(gap) = lines[side]
                .get(r.start_row)
                .and_then(|line| line.get(l.end_column..r.start_column))
            else {
                continue;
            };
            if !gap.bytes().all(|c| c == b' ' || c == b'\t')
                || (l.end_column..r.start_column).any(|column| painted(r.start_row, column))
            {
                continue;
            }
            let (ld, rd) = (&left.destination, &right.destination);
            let partner_gap = (ld.end_row == rd.start_row && ld.end_column <= rd.start_column)
                .then(|| {
                    lines[other]
                        .get(rd.start_row)
                        .and_then(|line| line.get(ld.end_column..rd.start_column))
                })
                .flatten();
            // Both pieces of one destination range that the other side moves whole, and holds the
            // gap: `' words'` -> `' words, '` moves `'`, ` ` and `words` (`settings-example-vim`).
            let one_moved_destination = ld == rd
                && ld.start_row == ld.end_row
                && lines[other]
                    .get(ld.start_row)
                    .and_then(|line| line.get(ld.start_column..ld.end_column))
                    .is_some_and(|text| text.contains(gap))
                && shown[other].iter().any(|m| {
                    m.operation == TextOperation::Move
                        && m.source.start_row == ld.start_row
                        && m.source.end_row == ld.start_row
                        && m.source.start_column <= ld.start_column + 1
                        && ld.end_column <= m.source.end_column + 1
                        && m.source.end_column > m.source.start_column + gap.len()
                });
            if partner_gap != Some(gap) && !one_moved_destination {
                continue;
            }
            added.push(RangeMatch {
                source: TextRange::new(r.start_row, l.end_column, r.start_row, r.start_column),
                destination: rd.clone(),
                operation: TextOperation::Move,
            });
        }
        shown[side].extend(added);
    }
    shown
}

/// `side`'s ranges with `from..to` of `row` repainted `operation`: the ranges covering it are cut
/// around it.
fn repainted(
    ranges: Vec<RangeMatch>,
    row: usize,
    from: usize,
    to: usize,
    operation: TextOperation,
    destination: TextRange,
) -> Vec<RangeMatch> {
    let (start, end) = ((row, from), (row, to));
    let mut result = Vec::with_capacity(ranges.len() + 2);
    for range in ranges {
        let r = &range.source;
        let (r_start, r_end) = ((r.start_row, r.start_column), (r.end_row, r.end_column));
        if r_end <= start || end <= r_start {
            result.push(range);
            continue;
        }
        if r_start < start {
            let mut left = range.clone();
            left.source.end_row = row;
            left.source.end_column = from;
            result.push(left);
        }
        if end < r_end {
            let mut right = range.clone();
            right.source.start_row = row;
            right.source.start_column = to;
            result.push(right);
        }
    }
    result.push(RangeMatch {
        source: TextRange::new(row, from, row, to),
        destination,
        operation,
    });
    result
}

/// Under `Extended`, a row folded into the one above, or split off it, inside a moved run: the
/// blank that stands where a line break and its indentation stood is an edit. The indentation is
/// updated into the blank, a tab into a space (`func (s Shelf) Label() string {` / `\treturn ..`
/// -> `.. string { return ..`, `settings-example-go`); with no indentation the blank is added or
/// removed (` }`). Indentation ending in a blank keeps that blank, moved (Perl's and Swift's folds).
/// Only a moved run reading the same on both sides but for its whitespace.
fn folded_line_breaks(
    shown: [Vec<RangeMatch>; 2],
    before: &str,
    after: &str,
) -> [Vec<RangeMatch>; 2] {
    let texts = [SourceText::new(before), SourceText::new(after)];
    let contents = [before, after];
    let offset = |side: usize, row: usize, column: usize| {
        texts[side]
            .byte_index(
                crate::diff::text_range::SourceRow::from_raw(row),
                crate::diff::text_range::SourceColumn::from_raw(column),
            )
            .map(|o| o.get())
    };
    // `(side, byte from, byte to, operation, destination)` of every piece to repaint.
    let mut pieces: Vec<(usize, usize, usize, TextOperation, TextRange)> = Vec::new();
    for side in 0..2 {
        let other = 1 - side;
        for range in &shown[side] {
            if range.operation != TextOperation::Move {
                continue;
            }
            let (s, d) = (&range.source, &range.destination);
            let (Some(s_from), Some(s_to), Some(d_from), Some(d_to)) = (
                offset(side, s.start_row, s.start_column),
                offset(side, s.end_row, s.end_column),
                offset(other, d.start_row, d.start_column),
                offset(other, d.end_row, d.end_column),
            ) else {
                continue;
            };
            if s_from >= s_to || d_from >= d_to {
                continue;
            }
            let (a, b) = (
                &contents[side].as_bytes()[s_from..s_to],
                &contents[other].as_bytes()[d_from..d_to],
            );
            let ws = |c: u8| c == b' ' || c == b'\t' || c == b'\n';
            // Walk both, pairing whitespace runs between equal text.
            let (mut i, mut j) = (0, 0);
            let mut ok = true;
            let mut runs = Vec::new();
            while i < a.len() || j < b.len() {
                let (ri, rj) = (i, j);
                while i < a.len() && ws(a[i]) {
                    i += 1;
                }
                while j < b.len() && ws(b[j]) {
                    j += 1;
                }
                if (ri, rj) != (i, j) {
                    runs.push((ri..i, rj..j));
                    continue;
                }
                if i < a.len() && j < b.len() && a[i] == b[j] {
                    i += 1;
                    j += 1;
                } else {
                    ok = false;
                    break;
                }
            }
            if !ok {
                continue;
            }
            for (run_a, run_b) in runs {
                let (text_a, text_b) = (&a[run_a.clone()], &b[run_b.clone()]);
                let (breaks_a, breaks_b) = (text_a.contains(&b'\n'), text_b.contains(&b'\n'));
                // This side holds the blank, the other the line break.
                if breaks_a || !breaks_b || run_a.is_empty() {
                    continue;
                }
                let indentation = text_b.len()
                    - text_b
                        .iter()
                        .rposition(|&c| c == b'\n')
                        .map_or(0, |n| n + 1);
                // Indentation ending in the blank itself keeps one blank: still a move (Perl's
                // and Swift's four and eight spaces before a folded `return`).
                if indentation > 0 && text_b.last() == text_a.last() {
                    continue;
                }
                let operation = if indentation > 0 {
                    TextOperation::Update
                } else if side == 1 {
                    TextOperation::Insert
                } else {
                    TextOperation::Delete
                };
                let dest = TextRange::new(d.start_row, d.start_column, d.start_row, d.start_column);
                pieces.push((
                    side,
                    s_from + run_a.start,
                    s_from + run_a.end,
                    operation.clone(),
                    dest.clone(),
                ));
                if indentation > 0 {
                    pieces.push((
                        other,
                        d_from + run_b.end - indentation,
                        d_from + run_b.end,
                        TextOperation::Update,
                        dest,
                    ));
                }
            }
        }
    }
    let mut shown = shown;
    let mut seen = std::collections::HashSet::new();
    for (side, from, to, operation, destination) in pieces {
        if !seen.insert((side, from, to)) {
            continue;
        }
        let line_start = contents[side][..from].rfind('\n').map_or(0, |n| n + 1);
        let row = contents[side][..from].matches('\n').count();
        let taken = std::mem::take(&mut shown[side]);
        shown[side] = repainted(
            taken,
            row,
            from - line_start,
            to - line_start,
            operation,
            destination,
        );
    }
    shown
}

/// Under `Extended`, an item added to a list between kept ones leads with its blank and leaves
/// the blank after it to the kept item that follows, against the rule that a blank after a `,`
/// stays with it ([`fill_whitespace_between_painted`]): `VALUES (7, 'Ada', 'active')` gaining
/// `'ada@example.com', ` paints ` 'ada@example.com',` inserted and ` 'active'` moved, and
/// `(id, full_name, email, status)` the blank before `email` (`settings-example-sql`). Only an
/// addition: where the kept neighbour came from, the other side lost nothing but blanks. A
/// replacement keeps the comma rule (`getTokenCharacterOffset(), -1L, getTokenLineNr()` ->
/// `_tokenInputTotal, -1L, _tokenInputRow`).
fn blanks_lead_added_items(
    shown: [Vec<RangeMatch>; 2],
    before: &str,
    after: &str,
) -> [Vec<RangeMatch>; 2] {
    let lines: [Vec<&str>; 2] = [before.split('\n').collect(), after.split('\n').collect()];
    let edit = |op: &TextOperation| matches!(op, TextOperation::Insert | TextOperation::Delete);
    let mut shown = shown;
    // `(side, row, column, operation, destination)` of each blank to repaint.
    let mut repaints: Vec<(usize, usize, usize, TextOperation, TextRange)> = Vec::new();
    for side in 0..2 {
        let other = 1 - side;
        let at = |row: usize, column: usize| {
            shown[side].iter().find(|r| {
                !matches!(
                    r.operation,
                    TextOperation::Identical | TextOperation::NotYetSet
                ) && (r.source.start_row, r.source.start_column) <= (row, column)
                    && (row, column) < (r.source.end_row, r.source.end_column)
            })
        };
        // Whether the other side lost or gained only blanks on the rows `range` came from.
        let only_blanks_lost = |range: &TextRange| {
            !shown[other].iter().any(|r| {
                edit(&r.operation)
                    && r.source.start_row <= range.end_row
                    && range.start_row <= r.source.end_row
                    && (r.source.start_row..=r.source.end_row).any(|row| {
                        let Some(line) = lines[other].get(row) else {
                            return false;
                        };
                        let from = if row == r.source.start_row {
                            r.source.start_column
                        } else {
                            0
                        };
                        let to = if row == r.source.end_row {
                            r.source.end_column
                        } else {
                            line.len()
                        };
                        line.get(from.min(to)..to.min(line.len()))
                            .is_some_and(|text| !text.trim().is_empty())
                    })
            })
        };
        for range in &shown[side] {
            let r = &range.source;
            if !edit(&range.operation) || r.start_row != r.end_row || r.start_column < 2 {
                continue;
            }
            let Some(line) = lines[side].get(r.start_row) else {
                continue;
            };
            let bytes = line.as_bytes();
            let text = &line[r.start_column..r.end_column.min(line.len())];
            if !text.trim_end().ends_with(',') {
                continue;
            }
            // The blank before: after a `,` of a kept item that is painted `Move`.
            let blank = r.start_column - 1;
            if bytes[blank] == b' '
                && bytes[blank - 1] == b','
                && let Some(left) = at(r.start_row, blank)
                && left.operation == TextOperation::Move
                && at(r.start_row, blank - 1).is_some_and(|l| l.operation == TextOperation::Move)
                && only_blanks_lost(&left.destination)
            {
                repaints.push((
                    side,
                    r.start_row,
                    blank,
                    range.operation.clone(),
                    range.destination.clone(),
                ));
            }
            // The blank after: before a kept item painted `Move`, for an item in mid-list.
            let end = r.start_column + text.trim_end().len();
            if line[..r.start_column + (text.len() - text.trim_start().len())]
                .trim_end()
                .ends_with(',')
                && bytes.get(end) == Some(&b' ')
                && at(r.start_row, end).is_some_and(|b| b.operation == range.operation)
                && let Some(right) = at(r.start_row, end + 1)
                && right.operation == TextOperation::Move
                && only_blanks_lost(&right.destination)
                && only_blanks_lost(&TextRange::new(
                    right.destination.start_row,
                    0,
                    right.destination.start_row,
                    0,
                ))
            {
                repaints.push((
                    side,
                    r.start_row,
                    end,
                    TextOperation::Move,
                    right.destination.clone(),
                ));
            }
        }
    }
    for (side, row, column, operation, destination) in repaints {
        let taken = std::mem::take(&mut shown[side]);
        shown[side] = repainted(taken, row, column, column + 1, operation, destination);
    }
    shown
}

/// Under `Extended`, the indentation of a row a fold joined onto the row above, when the walk
/// moved the row's items one by one from their first token, which [`fold_indentation_deleted`]
/// cannot see: deleted whole after an opening bracket, else all but the last blank, which moves to
/// the blank before the item's partner if it has one. `VALUES (` / `  7,` / `  'Ada',` /
/// `  'active'` -> `VALUES (7, 'Ada', 'ada@example.com', 'active')` deletes `  ` before `7,` and
/// moves the blank before `'active'` (`settings-example-sql`). Only rows of a list, whose row
/// above ends in an opening bracket or a `,`: a `throws` clause joined onto its signature is left
/// to the walk.
fn folded_rows_indentation(
    shown: [Vec<RangeMatch>; 2],
    before: &str,
    after: &str,
) -> [Vec<RangeMatch>; 2] {
    let lines: [Vec<&str>; 2] = [before.split('\n').collect(), after.split('\n').collect()];
    let mut shown = shown;
    let mut pieces: Vec<(usize, usize, usize, usize, TextOperation, TextRange)> = Vec::new();
    for side in 0..2 {
        let other = 1 - side;
        let edit = if side == 0 {
            TextOperation::Delete
        } else {
            TextOperation::Insert
        };
        let covering = |row: usize, column: usize| {
            shown[side].iter().find(|r| {
                r.operation != TextOperation::NotYetSet
                    && (r.source.start_row, r.source.start_column) <= (row, column)
                    && (row, column) < (r.source.end_row, r.source.end_column)
            })
        };
        // The destination row a range's end lands on.
        let landing_row = |r: &RangeMatch| {
            let d = &r.destination;
            if d.end_column == 0 && d.end_row > d.start_row {
                d.end_row - 1
            } else {
                d.end_row
            }
        };
        for range in &shown[side] {
            let (s, d) = (&range.source, &range.destination);
            if range.operation != TextOperation::Move || s.start_row == 0 {
                continue;
            }
            let Some(line) = lines[side].get(s.start_row) else {
                continue;
            };
            let indentation = line.len() - line.trim_start_matches([' ', '\t']).len();
            if indentation == 0 || s.start_column != indentation {
                continue;
            }
            if (0..indentation).any(|column| {
                covering(s.start_row, column)
                    .is_some_and(|r| r.operation != TextOperation::Identical)
            }) {
                continue;
            }
            // The row above ends on the same destination row this item lands on.
            let above = lines[side][s.start_row - 1].trim_end();
            let Some(last) = above.len().checked_sub(1) else {
                continue;
            };
            let Some(previous) = covering(s.start_row - 1, last) else {
                continue;
            };
            // Items of a list: the row above opened it or ended an item.
            if !above.ends_with(['(', '[', '{', ','])
                || landing_row(previous) != d.start_row
                || previous.destination.start_row > d.start_row
                || d.start_row != landing_row(range)
            {
                continue;
            }
            let destination =
                TextRange::new(d.start_row, d.start_column, d.start_row, d.start_column);
            let partner_blank = d.start_column > 0
                && lines[other]
                    .get(d.start_row)
                    .and_then(|l| l.as_bytes().get(d.start_column - 1))
                    == Some(&b' ');
            if above.ends_with(['(', '[']) || !partner_blank {
                pieces.push((side, s.start_row, 0, indentation, edit.clone(), destination));
            } else {
                if indentation > 1 {
                    pieces.push((
                        side,
                        s.start_row,
                        0,
                        indentation - 1,
                        edit.clone(),
                        destination,
                    ));
                }
                pieces.push((
                    side,
                    s.start_row,
                    indentation - 1,
                    indentation,
                    TextOperation::Move,
                    TextRange::new(d.start_row, d.start_column - 1, d.start_row, d.start_column),
                ));
            }
        }
    }
    for (side, row, from, to, operation, destination) in pieces {
        let taken = std::mem::take(&mut shown[side]);
        shown[side] = repainted(taken, row, from, to, operation, destination);
    }
    shown
}

/// Under `Extended`, a list's new head brings the blanks after its `,`: `branches: [main, dev]`
/// -> `branches: [release, main, dev]` inserts `release, ` whole, as `[main` has none
/// (`settings-example-yaml`, and every settings example that grows a list at its head). Only an
/// insertion or deletion right after an opening bracket, ending at a `,`, whose kept text after
/// the blanks stands right after the bracket on the other side.
fn new_list_heads(shown: [Vec<RangeMatch>; 2], before: &str, after: &str) -> [Vec<RangeMatch>; 2] {
    let lines: [Vec<&[u8]>; 2] = [
        before.split('\n').map(str::as_bytes).collect(),
        after.split('\n').map(str::as_bytes).collect(),
    ];
    let blank = |c: u8| c == b' ' || c == b'\t';
    let opening = |c: u8| matches!(c, b'(' | b'[' | b'{');
    let mut shown = shown;
    for side in 0..2 {
        let other = 1 - side;
        let mut added = Vec::new();
        for range in &shown[side] {
            let s = &range.source;
            if !matches!(
                range.operation,
                TextOperation::Insert | TextOperation::Delete
            ) || s.start_row != s.end_row
                || s.start_column == 0
                || s.end_column == 0
            {
                continue;
            }
            let Some(line) = lines[side].get(s.end_row) else {
                continue;
            };
            if !line.get(s.start_column - 1).is_some_and(|&c| opening(c))
                || line.get(s.end_column - 1) != Some(&b',')
            {
                continue;
            }
            let mut next = s.end_column;
            while line.get(next).is_some_and(|&c| blank(c)) {
                next += 1;
            }
            if next == s.end_column || next >= line.len() {
                continue;
            }
            let painted = shown[side].iter().any(|r| {
                !matches!(
                    r.operation,
                    TextOperation::Identical | TextOperation::NotYetSet
                ) && (r.source.start_row, r.source.start_column) < (s.end_row, next)
                    && (s.end_row, s.end_column) < (r.source.end_row, r.source.end_column)
            });
            if painted {
                continue;
            }
            // The kept text after the blanks, and where its partner stands.
            let Some(kept) = shown[side].iter().find(|r| {
                matches!(r.operation, TextOperation::Identical | TextOperation::Move)
                    && (r.source.start_row, r.source.start_column) <= (s.end_row, next)
                    && (s.end_row, next) < (r.source.end_row, r.source.end_column)
            }) else {
                continue;
            };
            let d = &kept.destination;
            let offset = if kept.source.start_row == s.end_row {
                next - kept.source.start_column
            } else {
                continue;
            };
            let Some(other_line) = lines[other].get(d.start_row) else {
                continue;
            };
            let at = d.start_column + offset;
            if other_line.get(at) != line.get(next)
                || !at
                    .checked_sub(1)
                    .and_then(|b| other_line.get(b))
                    .is_some_and(|&c| opening(c))
            {
                continue;
            }
            added.push(RangeMatch {
                source: TextRange::new(s.end_row, s.end_column, s.end_row, next),
                destination: range.destination.clone(),
                operation: range.operation.clone(),
            });
        }
        shown[side].extend(added);
    }
    shown
}

/// Under `Extended`, the blank before a moved piece that one side paints moved with it, when the
/// other side painted its partner blank, the one before the piece's partner, deleted or inserted
/// instead: a blank moves on both sides or on neither. `\ 'date', strftime('%F'))` folded into
/// `s:Header(a:title, strftime('%F'))` moves the blank before `strftime` on both sides
/// (`settings-example-vim`).
fn moved_blanks_mirrored(
    shown: [Vec<RangeMatch>; 2],
    before: &str,
    after: &str,
) -> [Vec<RangeMatch>; 2] {
    let lines: [Vec<&[u8]>; 2] = [
        before.split('\n').map(str::as_bytes).collect(),
        after.split('\n').map(str::as_bytes).collect(),
    ];
    let mut shown = shown;
    let mut repaints: Vec<(usize, usize, usize, TextRange)> = Vec::new();
    for side in 0..2 {
        let other = 1 - side;
        let operation_at = |side: usize, row: usize, column: usize| {
            shown[side]
                .iter()
                .find(|r| {
                    r.operation != TextOperation::NotYetSet
                        && (r.source.start_row, r.source.start_column) <= (row, column)
                        && (row, column) < (r.source.end_row, r.source.end_column)
                })
                .map(|r| r.operation.clone())
        };
        let lone_blank = |line: &[u8], column: usize| {
            line.get(column) == Some(&b' ')
                && column
                    .checked_sub(1)
                    .and_then(|b| line.get(b))
                    .is_some_and(|c| !c.is_ascii_whitespace())
        };
        for range in &shown[side] {
            let (s, d) = (&range.source, &range.destination);
            if range.operation != TextOperation::Move || s.start_column == 0 || d.start_column == 0
            {
                continue;
            }
            let (Some(line), Some(other_line)) =
                (lines[side].get(s.start_row), lines[other].get(d.start_row))
            else {
                continue;
            };
            // The piece itself, not a blank, and its partner reads the same.
            if line
                .get(s.start_column)
                .is_none_or(|c| c.is_ascii_whitespace())
                || other_line.get(d.start_column) != line.get(s.start_column)
            {
                continue;
            }
            let (mine, theirs) = (s.start_column - 1, d.start_column - 1);
            if lone_blank(line, mine)
                && lone_blank(other_line, theirs)
                && operation_at(side, s.start_row, mine) == Some(TextOperation::Move)
                && matches!(
                    operation_at(other, d.start_row, theirs),
                    Some(TextOperation::Insert | TextOperation::Delete)
                )
            {
                repaints.push((
                    other,
                    d.start_row,
                    theirs,
                    TextRange::new(s.start_row, mine, s.start_row, mine + 1),
                ));
            }
        }
    }
    for (side, row, column, destination) in repaints {
        let taken = std::mem::take(&mut shown[side]);
        shown[side] = repainted(
            taken,
            row,
            column,
            column + 1,
            TextOperation::Move,
            destination,
        );
    }
    shown
}

/// Under `Extended`, a row whose indentation moves with it, read against its partner row:
///
/// * A `Move` from column 0 through a deeper indentation than its partner's adds the extra
///   columns: they are painted `Insert` (`Delete` on the before side) from column 0 and the
///   shared ones stay moved. `os: [..]` nested under a new `matrix:` paints `  ` added and six
///   blanks moved (`settings-example-yaml`), as a block wrapped into a new construct does.
/// * The shared indentation one side paints moved alone, in front of its row's first token, is
///   moved on the partner row too when that one leaves it unpainted: `node: [` ->
///   `node-version: [18, 20]` under `matrix:` (`settings-example-yaml`).
fn moved_indentation(
    shown: [Vec<RangeMatch>; 2],
    before: &str,
    after: &str,
) -> [Vec<RangeMatch>; 2] {
    let lines: [Vec<&str>; 2] = [before.split('\n').collect(), after.split('\n').collect()];
    let indentation = |line: &str| line.len() - line.trim_start_matches([' ', '\t']).len();
    let mut shown = shown;
    // `(side, row, from, to, operation, destination)` of every piece to repaint.
    let mut pieces: Vec<(usize, usize, usize, usize, TextOperation, TextRange)> = Vec::new();
    for side in 0..2 {
        let other = 1 - side;
        for range in &shown[side] {
            let (s, d) = (&range.source, &range.destination);
            if range.operation != TextOperation::Move {
                continue;
            }
            // Every row a multi-row move covers from column 0 but its first, against the row of
            // its destination that reads the same past the indentation.
            for row in s.start_row + 1..=s.end_row {
                let Some(line) = lines[side].get(row) else {
                    continue;
                };
                let mine = indentation(line);
                if line.trim().is_empty() || (row == s.end_row && s.end_column <= mine) {
                    continue;
                }
                let partners: Vec<usize> = (d.start_row..=d.end_row)
                    .filter(|&r| lines[other].get(r).is_some_and(|l| l.trim() == line.trim()))
                    .collect();
                let [partner] = partners[..] else {
                    continue;
                };
                let theirs = indentation(lines[other][partner]);
                if mine > theirs {
                    pieces.push((
                        side,
                        row,
                        0,
                        mine - theirs,
                        if side == 0 {
                            TextOperation::Delete
                        } else {
                            TextOperation::Insert
                        },
                        TextRange::new(partner, 0, partner, 0),
                    ));
                }
            }
            if let (Some(line), Some(other_line)) =
                (lines[side].get(s.start_row), lines[other].get(d.start_row))
            {
                let (mine, theirs) = (indentation(line), indentation(other_line));
                // A lone indentation move: its partner row's shared indentation moves too.
                let lone = s.start_row == s.end_row && s.end_column == mine && mine > 0;
                if lone
                    && (d.start_column == theirs || d.start_column == 0)
                    && theirs > 0
                    && theirs <= mine
                {
                    let painted = shown[other].iter().any(|r| {
                        !matches!(
                            r.operation,
                            TextOperation::Identical | TextOperation::NotYetSet
                        ) && (r.source.start_row, r.source.start_column) < (d.start_row, theirs)
                            && (d.start_row, 0) < (r.source.end_row, r.source.end_column)
                    });
                    if !painted {
                        pieces.push((
                            other,
                            d.start_row,
                            0,
                            theirs,
                            TextOperation::Move,
                            TextRange::new(s.start_row, 0, s.start_row, mine),
                        ));
                    }
                }
            }
            // A row moved deeper takes its indentation along: `  <shelf ..>` moved under a new
            // parent at four columns paints its two moved (`settings-example-xml`).
            if let (Some(line), Some(other_line)) =
                (lines[side].get(s.start_row), lines[other].get(d.start_row))
            {
                let (mine, theirs) = (indentation(line), indentation(other_line));
                let unpainted = !shown[side].iter().any(|r| {
                    !matches!(
                        r.operation,
                        TextOperation::Identical | TextOperation::NotYetSet
                    ) && (r.source.start_row, r.source.start_column) < (s.start_row, mine)
                        && (s.start_row, 0) < (r.source.end_row, r.source.end_column)
                });
                if mine > 0
                    && s.start_column == mine
                    && d.start_column == theirs
                    && theirs > mine
                    && (s.end_row > s.start_row || s.end_column == line.trim_end().len())
                    && unpainted
                {
                    pieces.push((
                        side,
                        s.start_row,
                        0,
                        mine,
                        TextOperation::Move,
                        TextRange::new(d.start_row, 0, d.start_row, theirs),
                    ));
                }
            }
            if s.start_column != 0 {
                continue;
            }
            let (Some(line), Some(other_line)) =
                (lines[side].get(s.start_row), lines[other].get(d.start_row))
            else {
                continue;
            };
            let (mine, theirs) = (indentation(line), indentation(other_line));
            if line.trim().is_empty() || other_line.trim().is_empty() {
                continue;
            }
            let covers_indentation = s.end_row > s.start_row || s.end_column > mine;
            // The partner starts its row too, at its first token.
            let partner_at_row_start = d.start_column == 0 || d.start_column == theirs;
            if covers_indentation && partner_at_row_start && mine > theirs {
                pieces.push((
                    side,
                    s.start_row,
                    0,
                    mine - theirs,
                    if side == 0 {
                        TextOperation::Delete
                    } else {
                        TextOperation::Insert
                    },
                    TextRange::new(d.start_row, 0, d.start_row, 0),
                ));
            }
        }
    }
    for (side, row, from, to, operation, destination) in pieces {
        let taken = std::mem::take(&mut shown[side]);
        shown[side] = repainted(taken, row, from, to, operation, destination);
    }
    shown
}

/// Under `Extended`, the one blank in front of a moved operator goes with it when text that is not
/// painted precedes the blank and the partner has a blank in front too: `std::cout << largest`
/// -> `.. << biggest` moves ` <<` (`settings-example-cpp`), `const range = {` -> `const range:
/// [number, number] = [` moves ` =` (`settings-example-typescript`). The fill between painted
/// ranges never reaches it, as nothing painted stands on its left.
fn blanks_moved_ahead(
    shown: [Vec<RangeMatch>; 2],
    before: &str,
    after: &str,
) -> [Vec<RangeMatch>; 2] {
    let lines: [Vec<&[u8]>; 2] = [
        before.split('\n').map(str::as_bytes).collect(),
        after.split('\n').map(str::as_bytes).collect(),
    ];
    let blank = |c: u8| c == b' ' || c == b'\t';
    let mut shown = shown;
    for side in 0..2 {
        let other = 1 - side;
        let covered = |row: usize, column: usize| {
            shown[side].iter().any(|r| {
                !matches!(
                    r.operation,
                    TextOperation::Identical | TextOperation::NotYetSet
                ) && (r.source.start_row, r.source.start_column) <= (row, column)
                    && (row, column) < (r.source.end_row, r.source.end_column)
            })
        };
        let mut added = Vec::new();
        for range in &shown[side] {
            let (s, d) = (&range.source, &range.destination);
            if range.operation != TextOperation::Move || s.start_column < 2 {
                continue;
            }
            let Some(line) = lines[side].get(s.start_row) else {
                continue;
            };
            let (Some(&first), Some(&gap), Some(&left)) = (
                line.get(s.start_column),
                line.get(s.start_column - 1),
                line.get(s.start_column - 2),
            ) else {
                continue;
            };
            // Not inside a string, whose kept text moves as one run (`: ${total}`), nor after a
            // line continuation's `\`.
            let quotes = line[..s.start_column - 1]
                .iter()
                .filter(|&&c| c == b'"' || c == b'\'' || c == b'`')
                .count();
            if blank(first) || !blank(gap) || blank(left) || left == b'\\' || quotes % 2 == 1 {
                continue;
            }
            // Only an operator: a moved word, string or tag keeps its blank where it was
            // (`return <Icon ..`, `if opts.loclist`).
            let tag = first == b'<'
                && line
                    .get(s.start_column + 1)
                    .is_some_and(|c| c.is_ascii_alphabetic() || *c == b'/');
            if !b"=<>!+-*/%&|^~?".contains(&first) || tag {
                continue;
            }
            if covered(s.start_row, s.start_column - 1) || covered(s.start_row, s.start_column - 2)
            {
                continue;
            }
            let Some(other_line) = lines[other].get(d.start_row) else {
                continue;
            };
            let lined_up = other_line.get(d.start_column) == Some(&first)
                && d.start_column >= 1
                && other_line
                    .get(d.start_column - 1)
                    .is_some_and(|&c| blank(c));
            if !lined_up {
                continue;
            }
            added.push(RangeMatch {
                source: TextRange::new(
                    s.start_row,
                    s.start_column - 1,
                    s.start_row,
                    s.start_column,
                ),
                destination: d.clone(),
                operation: TextOperation::Move,
            });
        }
        shown[side].extend(added);
    }
    shown
}

/// Under `Extended`, a blank inside a row that is painted `Move` on its own (the blank
/// [`fill_whitespace_between_painted`] gave to a moved neighbour) stays moved only when the other
/// side has a blank of its own beside that neighbour's partner: a move is the same text on both
/// sides. Otherwise it is deleted or inserted, with its other neighbour's destination when that
/// one is deleted or inserted too; an update beside it does not take it (`4 }` -> `4]`). `"name" to name,` -> `Person(name, age)` deletes the blank before
/// `name` (`settings-example-kotlin`). Each blank of the other side partners one blank only, and
/// the piece after a blank claims first: `{ w: 3, d: 4 }` -> `[3, 4]` moves ` 4` and deletes the
/// blank after `3,` (`settings-example-javascript`).
fn blanks_without_partners(
    shown: [Vec<RangeMatch>; 2],
    before: &str,
    after: &str,
) -> [Vec<RangeMatch>; 2] {
    let lines: [Vec<&[u8]>; 2] = [
        before.split('\n').map(str::as_bytes).collect(),
        after.split('\n').map(str::as_bytes).collect(),
    ];
    let blank = |c: u8| c == b' ' || c == b'\t';
    let byte_at = |side: usize, row: usize, column: usize| -> Option<u8> {
        lines[side]
            .get(row)
            .and_then(|line| line.get(column))
            .copied()
    };
    let mut shown = shown;
    // `(side, (row, column), destination)` of each partner blank a kept blank vouches for: moved
    // too when nothing paints it (`local boxes` -> `local -a boxes`, `settings-example-bash`).
    let mut mirrors: Vec<(usize, (usize, usize), TextRange)> = Vec::new();
    for side in 0..2 {
        let other = 1 - side;
        // `(index, row, from, to)` of every lone blank move after text on its row.
        let candidates: Vec<(usize, usize, usize, usize)> = shown[side]
            .iter()
            .enumerate()
            .filter_map(|(index, range)| {
                let s = &range.source;
                if range.operation != TextOperation::Move
                    || s.start_row != s.end_row
                    || s.start_column >= s.end_column
                {
                    return None;
                }
                let line = lines[side].get(s.start_row)?;
                let text = line.get(s.start_column..s.end_column)?;
                let head = line.get(..s.start_column)?;
                (text.iter().all(|&c| blank(c)) && head.iter().any(|&c| !blank(c))).then_some((
                    index,
                    s.start_row,
                    s.start_column,
                    s.end_column,
                ))
            })
            .collect();
        if candidates.is_empty() {
            continue;
        }
        // The painted range on `side` that ends at, or starts at, `(row, column)`, blanks aside.
        let neighbour = |row: usize, column: usize, ends_there: bool| -> Option<&RangeMatch> {
            shown[side].iter().find(|r| {
                let s = &r.source;
                let at = if ends_there {
                    (s.end_row, s.end_column)
                } else {
                    (s.start_row, s.start_column)
                };
                at == (row, column)
                    && !matches!(
                        r.operation,
                        TextOperation::Identical | TextOperation::NotYetSet
                    )
                    && lines[side].get(s.start_row).is_some_and(|line| {
                        s.start_row != s.end_row
                            || line
                                .get(s.start_column..s.end_column)
                                .is_some_and(|text| text.iter().any(|&c| !blank(c)))
                    })
            })
        };
        // The other side's blank beside a moved neighbour's partner: before it for the piece
        // after the blank, after it for the piece before. `Some(None)` when there is none, `None`
        // when the destination does not line up with the piece (a merge group's member), which
        // leaves the blank as it is.
        let partner_blank = |piece: &RangeMatch,
                             piece_after: bool|
         -> Option<Option<(usize, usize)>> {
            let (s, d) = (&piece.source, &piece.destination);
            let at = if piece_after {
                let first = byte_at(side, s.start_row, s.start_column)?;
                (byte_at(other, d.start_row, d.start_column)? == first).then_some(())?;
                d.start_column
                    .checked_sub(1)
                    .map(|column| (d.start_row, column))
            } else {
                let last = byte_at(side, s.end_row, s.end_column.checked_sub(1)?)?;
                (byte_at(other, d.end_row, d.end_column.checked_sub(1)?)? == last).then_some(())?;
                Some((d.end_row, d.end_column))
            };
            Some(at.filter(|&(row, column)| byte_at(other, row, column).is_some_and(blank)))
        };
        let mut claimed = std::collections::HashSet::new();
        let mut kept = std::collections::HashSet::new();
        let mut undecided = std::collections::HashSet::new();
        for piece_after in [true, false] {
            for &(index, row, from, to) in &candidates {
                if kept.contains(&index) {
                    continue;
                }
                let Some(piece) = (if piece_after {
                    neighbour(row, to, false)
                } else {
                    neighbour(row, from, true)
                }) else {
                    continue;
                };
                if piece.operation != TextOperation::Move {
                    continue;
                }
                let Some(partner) = partner_blank(piece, piece_after) else {
                    continue;
                };
                undecided.insert(index);
                if let Some(at) = partner
                    && claimed.insert(at)
                {
                    kept.insert(index);
                    // Only in front of the same piece on both sides: behind a piece, the partner
                    // blank may lead the next one (`name, status` -> `full_name, email, status`).
                    if piece_after {
                        mirrors.push((other, at, shown[side][index].source.clone()));
                    }
                }
            }
        }
        let mut repaints: Vec<(usize, RangeMatch)> = Vec::new();
        for &(index, row, from, to) in &candidates {
            if kept.contains(&index) || !undecided.contains(&index) {
                continue;
            }
            let edit = [neighbour(row, from, true), neighbour(row, to, false)]
                .into_iter()
                .flatten()
                .find(|r| matches!(r.operation, TextOperation::Insert | TextOperation::Delete));
            let (operation, destination) = match edit {
                Some(r) => (r.operation.clone(), r.destination.clone()),
                None => {
                    let d = &shown[side][index].destination;
                    (
                        if side == 0 {
                            TextOperation::Delete
                        } else {
                            TextOperation::Insert
                        },
                        TextRange::new(d.start_row, d.start_column, d.start_row, d.start_column),
                    )
                }
            };
            repaints.push((
                index,
                RangeMatch {
                    source: TextRange::new(row, from, row, to),
                    destination,
                    operation,
                },
            ));
        }
        for (index, repaint) in repaints {
            shown[side][index] = repaint;
        }
    }
    for (side, (row, column), destination) in mirrors {
        let painted = shown[side].iter().any(|r| {
            !matches!(
                r.operation,
                TextOperation::Identical | TextOperation::NotYetSet
            ) && (r.source.start_row, r.source.start_column) <= (row, column)
                && (row, column) < (r.source.end_row, r.source.end_column)
        });
        let after_text = lines[side]
            .get(row)
            .and_then(|line| column.checked_sub(1).and_then(|at| line.get(at)))
            .is_some_and(|&c| !blank(c));
        if !painted && after_text {
            shown[side].push(RangeMatch {
                source: TextRange::new(row, column, row, column + 1),
                destination,
                operation: TextOperation::Move,
            });
        }
    }
    shown
}

/// Under `Extended` ([`RenderOptions::interior_whitespace`]) a `.` or a blank right before an
/// update is part of it when something before it on its row is painted, on either side:
/// `SELECT c.name` -> `SELECT c.full_name` paints `.name` (`settings-example-sql`), `, total` ->
/// `, totalWeight` paints ` total` (`settings-example-go`), `var size = (3, 4)` ->
/// `int[] size = [3, 4]` paints ` (` (`settings-example-csharp`). An update opening the painting
/// of its row leaves it: `s.Label()` -> `s.Name()` paints `Label`. For a blank only an update
/// before it counts, not a move or an insertion, and not inside a string, whose kept text moves
/// as one run (`"{$total} seats"` -> `"{$totalSeats} chairs"`, `settings-example-php`); a blank
/// right after a painted word stays that word's (` square units`). A decimal point is no
/// separator: `kotlin-nextcloud-android-rename-function` keeps the dot of `.isEmpty()` ->
/// `.isNotEmpty()` moved.
fn separators_join_updates(
    shown: [Vec<RangeMatch>; 2],
    before: &str,
    after: &str,
) -> [Vec<RangeMatch>; 2] {
    let lines: [Vec<&str>; 2] = [before.split('\n').collect(), after.split('\n').collect()];
    let is_painted = |range: &RangeMatch| {
        !matches!(
            range.operation,
            TextOperation::Identical | TextOperation::NotYetSet
        )
    };
    // The `.` or blank before `(row, column)` on `side`, when there is one, and its column.
    let separator = |side: usize, row: usize, column: usize| -> Option<(u8, usize)> {
        let line = lines[side].get(row)?.as_bytes();
        let at = column.checked_sub(1)?;
        let byte = *line.get(at)?;
        let before_it = at.checked_sub(1).and_then(|b| line.get(b)).copied();
        match byte {
            // Not a decimal point (`0.15` -> `0.2`).
            b'.' if !before_it.is_some_and(|b| b.is_ascii_digit()) => Some((byte, at)),
            b' ' if before_it.is_some_and(|b| b != b' ' && b != b'\t')
                // Not inside a string, whose kept text moves as one run.
                && line[..at].iter().filter(|&&b| b == b'"' || b == b'\'' || b == b'`').count() % 2
                    == 0 =>
            {
                Some((byte, at))
            }
            _ => None,
        }
    };
    // Whether `side` paints a move or an update on `row` before `column`, blanks aside: an
    // insertion before it does not count (`const range = {` -> `const range: [number, number] =
    // [` keeps the blank before `[`, `settings-example-typescript`).
    let painted_before = |side: usize, row: usize, column: usize, moves_count: bool| {
        let line = lines[side].get(row).copied().unwrap_or_default();
        shown[side]
            .iter()
            .filter(|r| {
                r.operation == TextOperation::Update
                    || (moves_count && r.operation == TextOperation::Move)
            })
            .any(|r| {
                let (from, to) = if r.source.start_row == row && r.source.end_row == row {
                    (r.source.start_column, r.source.end_column.min(column))
                } else if r.source.start_row < row && r.source.end_row >= row {
                    (
                        0,
                        if r.source.end_row == row {
                            r.source.end_column.min(column)
                        } else {
                            column
                        },
                    )
                } else if r.source.start_row == row && r.source.end_row > row {
                    (r.source.start_column, column)
                } else {
                    return false;
                };
                from < to
                    && line
                        .get(from..to)
                        .is_some_and(|text| !text.trim().is_empty())
            })
    };
    // `(side, row, column)` of every separator to paint, with its update's destination.
    let mut joins: Vec<(usize, usize, usize, TextRange)> = Vec::new();
    for side in 0..2 {
        let other = 1 - side;
        for range in &shown[side] {
            if range.operation != TextOperation::Update
                || range.source.start_row != range.source.end_row
            {
                continue;
            }
            let (s, d) = (&range.source, &range.destination);
            let Some((byte, at)) = separator(side, s.start_row, s.start_column) else {
                continue;
            };
            // A blank after a painted word is that word's: ` square units` -> ` square metres`
            // keeps the blank with the moved ` square`.
            if byte == b' ' {
                let word_before =
                    lines[side][s.start_row].as_bytes()[at - 1].is_ascii_alphanumeric();
                let word_painted = shown[side].iter().any(|r| {
                    is_painted(r)
                        && (r.source.start_row, r.source.start_column) <= (s.start_row, at - 1)
                        && (s.start_row, at) <= (r.source.end_row, r.source.end_column)
                });
                if word_before && word_painted {
                    continue;
                }
            }
            // The partner update: right after the partner of the move that ends at the
            // separator, or with it, when there is one (`GROUP BY c.` moved into a `WITH` puts
            // `name`'s partner after `GROUP BY c.`'s, `settings-example-sql`); else on the
            // destination row, behind the same separator, nearest the destination (an update's
            // destination is where the walk anchored it, often only a row).
            let behind_a_move = shown[side]
                .iter()
                .filter(|m| {
                    m.operation == TextOperation::Move
                        && ((m.source.end_row, m.source.end_column) == (s.start_row, at)
                            || (m.source.end_row, m.source.end_column) == (s.start_row, at + 1))
                        // More than the separator: a lone moved `.` between two updates
                        // (`symbols.first`) is no anchor.
                        && (m.source.start_row < s.start_row
                            || lines[side][s.start_row]
                                .get(m.source.start_column..at)
                                .is_some_and(|text| !text.trim().is_empty()))
                })
                .find_map(|m| {
                    let (row, column) = (m.destination.end_row, m.destination.end_column);
                    shown[other]
                        .iter()
                        .find(|p| {
                            p.operation == TextOperation::Update
                                && p.source.start_row == row
                                && p.source.start_row == p.source.end_row
                                && (p.source.start_column == column
                                    || p.source.start_column == column + 1)
                                && separator(other, row, p.source.start_column)
                                    .is_some_and(|(b, _)| b == byte)
                        })
                        .map(|p| (row, p.source.start_column - 1))
                });
            let Some((other_row, other_at)) = behind_a_move.or_else(|| {
                shown[other]
                    .iter()
                    .filter(|p| {
                        p.operation == TextOperation::Update
                            && p.source.start_row == d.start_row
                            && p.source.start_row == p.source.end_row
                            && separator(other, d.start_row, p.source.start_column)
                                .is_some_and(|(b, _)| b == byte)
                    })
                    .min_by_key(|p| p.source.start_column.abs_diff(d.start_column))
                    .map(|p| (d.start_row, p.source.start_column - 1))
            }) else {
                continue;
            };
            // The partner's blank already part of its update (an added word before it owns the
            // blank in front, `local -i biggest`, `settings-example-bash`).
            let partner_joined = shown[other].iter().any(|r| {
                r.operation == TextOperation::Update
                    && r.source.start_row == other_row
                    && r.source.end_row == other_row
                    && r.source.start_column <= other_at
                    && other_at < r.source.end_column
            });
            // Before a bracket a blank joins only after an update: a move before it (`=` of
            // `const range = {` -> `const range: [number, number] = [`,
            // `settings-example-typescript`) leaves it. Before a word a move counts too:
            // `std::cout << largest` -> `.. << biggest` paints ` largest` (`settings-example-cpp`).
            // Not a number (`> 100` -> `> 120` leaves the blank, `settings-example-sql`), and not
            // after a `,`, which keeps the blank (`self, false` -> `self, is_toggled`).
            let row = lines[side][s.start_row].as_bytes();
            let updates_a_word = row
                .get(s.start_column)
                .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
                && at.checked_sub(1).and_then(|b| row.get(b)) != Some(&b',');
            let moves_count = byte == b'.' || updates_a_word;
            // A blank after a `,` separates items, and joins only a partner that does too:
            // `int width = 3, height = 4;` -> `int size[] = {3, 4};` leaves the blank before
            // `height`, whose partner follows `int` (`settings-example-c`).
            let after_a_comma =
                |line: &[u8], at: usize| at.checked_sub(1).and_then(|b| line.get(b)) == Some(&b',');
            let other_line = lines[other]
                .get(other_row)
                .map_or(&[][..], |l| l.as_bytes());
            if byte == b' ' && after_a_comma(row, at) != after_a_comma(other_line, other_at) {
                continue;
            }
            if painted_before(side, s.start_row, at, moves_count)
                || painted_before(other, other_row, other_at, moves_count)
                || partner_joined
            {
                joins.push((side, s.start_row, at, range.destination.clone()));
            }
        }
    }
    let mut shown = shown;
    for (side, row, at, destination) in joins {
        let point = (row, at);
        let mut kept = Vec::with_capacity(shown[side].len() + 1);
        for range in shown[side].drain(..) {
            let r = &range.source;
            let covers =
                (r.start_row, r.start_column) <= point && point < (r.end_row, r.end_column);
            if !covers {
                kept.push(range);
                continue;
            }
            if (r.start_row, r.start_column) < point {
                let mut left = range.clone();
                left.source.end_row = row;
                left.source.end_column = at;
                kept.push(left);
            }
            if (row, at + 1) < (r.end_row, r.end_column) {
                let mut right = range.clone();
                right.source.start_row = row;
                right.source.start_column = at + 1;
                kept.push(right);
            }
        }
        kept.push(RangeMatch {
            source: TextRange::new(row, at, row, at + 1),
            destination,
            operation: TextOperation::Update,
        });
        shown[side] = kept;
    }
    shown
}

/// The `Move` ranges [`ranges_for_options_pair`] adds to the other side: the partners of the kept
/// text in `ranges` (one side's walk output) that `shown` (its filtered ranges) paints `Move`,
/// less what `other_shown` paints already, trimmed of whitespace, row by row.
fn moves_carried_across(
    ranges: &[RangeMatch],
    shown: &[RangeMatch],
    text: &SourceText,
    other_shown: &[RangeMatch],
    other_text: &SourceText,
) -> Vec<RangeMatch> {
    let offset = |source: &SourceText, row: usize, column: usize| {
        source
            .byte_index(
                crate::diff::text_range::SourceRow::from_raw(row),
                crate::diff::text_range::SourceColumn::from_raw(column),
            )
            .map(|offset| offset.get())
    };
    // Sorted `(start, end)` byte spans.
    let spans = |ranges: &[RangeMatch], source: &SourceText, keep: fn(&TextOperation) -> bool| {
        let mut spans: Vec<(usize, usize)> = ranges
            .iter()
            .filter(|range| keep(&range.operation))
            .filter_map(|range| {
                let r = &range.source;
                Some((
                    offset(source, r.start_row, r.start_column)?,
                    offset(source, r.end_row, r.end_column)?,
                ))
            })
            .filter(|(start, end)| start < end)
            .collect();
        spans.sort_unstable();
        spans
    };
    // Those of `spans` overlapping `[start, end)`. Painted ranges hardly overlap one another, so
    // the ends run in order with the starts.
    let overlapping = |spans: &[(usize, usize)], start: usize, end: usize| {
        let first = spans.partition_point(|&(_, span_end)| span_end <= start);
        spans[first..]
            .iter()
            .take_while(move |&&(span_start, _)| span_start < end)
            .copied()
            .collect::<Vec<_>>()
    };
    let moves = spans(shown, text, |operation| *operation == TextOperation::Move);
    let other_painted = spans(other_shown, other_text, |operation| {
        *operation != TextOperation::Identical
    });
    let (source, other_source) = (text.text(), other_text.text());
    let mut added = Vec::new();
    // A move no walk range covers ([`moves_between_painted`]'s kept text a narrowed update left
    // out) has the destination of its neighbour before it: its partner is the same text on that
    // row, from that column on (`pages` of `book["pages"]` -> `book.pages`).
    let walked = spans(ranges, text, |_| true);
    for range in shown
        .iter()
        .filter(|range| range.operation == TextOperation::Move)
    {
        let (r, d) = (&range.source, &range.destination);
        let (Some(start), Some(end)) = (
            offset(text, r.start_row, r.start_column),
            offset(text, r.end_row, r.end_column),
        ) else {
            continue;
        };
        if start >= end || r.start_row != r.end_row || !overlapping(&walked, start, end).is_empty()
        {
            continue;
        }
        let (Some(piece), Some(row)) = (source.get(start..end), other_text.row(d.start_row)) else {
            continue;
        };
        if !piece.bytes().any(|byte| byte.is_ascii_alphanumeric()) {
            continue;
        }
        let Some(found) = row
            .get(d.start_column..)
            .and_then(|tail| tail.find(piece))
            .map(|at| d.start_column + at)
        else {
            continue;
        };
        let Some(other_start) = offset(other_text, d.start_row, found) else {
            continue;
        };
        if overlapping(&other_painted, other_start, other_start + piece.len()).is_empty() {
            added.push(RangeMatch {
                source: TextRange::new(d.start_row, found, d.start_row, found + piece.len()),
                destination: r.clone(),
                operation: TextOperation::Move,
            });
        }
    }
    for kept in ranges
        .iter()
        .filter(|range| range.operation == TextOperation::Identical)
    {
        let (k, d) = (&kept.source, &kept.destination);
        let (Some(start), Some(end), Some(other_start)) = (
            offset(text, k.start_row, k.start_column),
            offset(text, k.end_row, k.end_column),
            offset(other_text, d.start_row, d.start_column),
        ) else {
            continue;
        };
        if start >= end
            || other_source.get(other_start..other_start + (end - start)) != source.get(start..end)
        {
            continue;
        }
        for (move_start, move_end) in overlapping(&moves, start, end) {
            let (from, to) = (
                other_start + move_start.max(start) - start,
                other_start + move_end.min(end) - start,
            );
            // The stretches of `[from, to)` nothing paints yet.
            let mut cursor = from;
            let mut gaps = Vec::new();
            for (painted_start, painted_end) in overlapping(&other_painted, from, to) {
                if painted_start > cursor {
                    gaps.push((cursor, painted_start));
                }
                cursor = cursor.max(painted_end);
            }
            if cursor < to {
                gaps.push((cursor, to));
            }
            for (gap_start, gap_end) in gaps {
                // Row by row, each trimmed of its blanks.
                let mut row_start = gap_start;
                for piece in other_source[gap_start..gap_end].split('\n') {
                    let piece_start = row_start;
                    row_start += piece.len() + 1;
                    let trimmed = piece.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let first = piece_start + (piece.len() - piece.trim_start().len());
                    let (row, column) = other_text.position(first);
                    added.push(RangeMatch {
                        source: TextRange::new(row, column, row, column + trimmed.len()),
                        destination: kept.source.clone(),
                        operation: TextOperation::Move,
                    });
                }
            }
        }
    }
    added
}
