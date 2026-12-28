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
 *  MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 *  GNU Affero General Public License for more details.
 *
 *  You should have received a copy of the GNU Affero General Public License
 *  along with this program.  If not, see <https://www.gnu.org/licenses/>.
 */
//! Properties every fixture's *ground truth* should hold, checked against the ground truth alone.
//!
//! Nothing here runs `diff_code`. The mapping and painting tests grade omnidiff against
//! hand-authored data; these check that data against itself, so they fail only when a fixture's
//! mapping and paintings disagree with each other. The numbers are stable and referenced
//! elsewhere ("invariant 16"):
//!
//! 1. [`minimal_never_paints_trailing_whitespace`] - a painting `Minimal` answers to paints no byte
//!    of a row's trailing whitespace (whitespace inside a string literal is content, not trailing
//!    whitespace, and is exempt, as in 6); a painting only `Extended` answers to
//!    ([`extended_paints_changed_trailing_whitespace`]) paints every byte of a trailing run that
//!    changed, and ([`rows_end_on_visible_characters`]) ends no other painted run on it.
//! 2. [`extended_painting_covers_minimal`] - every byte painted under `Minimal` is painted under
//!    `Extended`.
//! 3. [`delimiter_pairs_agree`] - a bracket and its partner carry one verdict in the tree mapping,
//!    and in every painting a painted bracket's partner is painted too.
//! 4. [`extended_paints_a_wholly_changed_line_whole`] - an `Extended` line whose every visible
//!    character is inserted, or every one deleted, has no unpainted byte before its last visible
//!    character, except leading whitespace kept from a row of the other side (the kept tabs of a
//!    tab-indented line).
//! 5. [`no_unpainted_whitespace_between_painted_regions`] - an `Extended` painting never breaks one
//!    highlight in two over whitespace.
//! 6. [`minimal_never_paints_leading_whitespace`] - a `Minimal` painting never claims a line's
//!    indentation (the mirror of 5); whitespace inside a string literal is content, not
//!    indentation, and is exempt, and so is indentation painted `Insert` or `Delete` in a language
//!    where indentation is syntax ([`crate::code::language::indentation_is_syntax`], Python and
//!    YAML) on a kept line whose indentation changed or on a block opener, which invariants 32
//!    and 36 require.
//! 7. [`painted_ranges_do_not_overlap`] - no two ranges of one painting claim the same byte.
//! 8. [`presets_agree_on_what_survives`] - a byte one preset paints `Move` is never painted
//!    `Insert` or `Delete` by the other.
//! 9. [`mapping_and_painting_agree_on_what_survives`] - a byte the painting paints `Move` is never
//!    one the tree mapping leaves unmatched.
//! 10. [`paired_leaves_are_not_deleted_and_inserted`] - a leaf the mapping pairs with a
//!     byte-identical leaf is never painted `Delete` while its partner is painted `Insert`.
//! 11. [`removed_leaves_are_painted`] - a named leaf the mapping deletes or inserts has at least
//!     one painted byte.
//! 12. [`edited_leaves_are_painted`] - a leaf the mapping pairs with a leaf that reads differently
//!     is painted on at least one side; a member of a multi-node group is judged as its whole
//!     group when the group's members form a sequence on each side, and left alone when they do
//!     not.
//! 13. [`painting_implies_mapping_edits`] - a painting that records an edit belongs to a mapping
//!     that records one too.
//! 14. [`identical_entries_are_token_identical`] - an `Identical` entry's two subtrees carry the
//!     same tokens.
//! 15. [`match_but_not_identical_entries_differ`] - a `MatchButNotIdentical` entry's two subtrees
//!     do not read byte-identically with every descendant paired inside.
//! 16. [`identifier_updates_are_painted_by_preset`] - a renamed identifier is painted at its own
//!     preset's granularity: `Minimal` marks the differing words or characters, `Extended` marks it
//!     entire; a member of a multi-map group (N nodes becoming M) is not a 1:1 rename and is left
//!     to invariant 12.
//! 17. [`boolean_flips_are_one_edit`] - a boolean the mapping pairs is not painted `Delete` on one
//!     side and `Insert` on the other.
//! 18. [`single_valued_fields_hold_a_pair`] - a matched pair's single-valued named field holds a
//!     matched pair, never a delete beside an insert, when the two read as one token each and
//!     differ in kind (`0` -> `nullptr`).
//! 19. [`tokens_are_painted_whole`] - every byte of an operator such as `<=`, a boolean, or an
//!     access modifier such as `private` carries the same highlighting.
//! 20. [`wrapped_tokens_are_paired`] - a node that is nothing but one unnamed token, such as C's
//!     `null` around `NULL` or `nullptr`, in a position a matched pair pins, is paired with one of
//!     its own kind there: `NULL` -> `nullptr` is one element changing its text, never a delete
//!     beside an insert.
//! 21. [`painted_updates_are_not_removed`] - a token painted as one `Update` span of its own is not
//!     deleted or inserted by the tree mapping.
//! 22. [`identical_pairs_are_not_painted_removed`] - a named leaf the tree mapping pairs with an
//!     identical leaf is not painted wholly `Delete` (before) or `Insert` (after), whatever its
//!     partner's painting (10 needs both).
//! 23. [`painted_matches_hold_the_mapping_partner`] - a named leaf inside a painted `Match` has its
//!     tree-mapping partner inside, or overlapping, that `Match`'s spans on the other side.
//! 24. [`call_dots_go_with_their_member`] - in a call whose member is inserted, deleted or moved
//!     while its object stays, the dot is painted like the member (`.bar()` leaves whole), unless
//!     the member starts a later row: then the dot ends the object's row and is painted with it.
//! 25. [`removed_statements_take_their_terminator`] - a statement the tree mapping deletes or
//!     inserts is painted alike at its first byte and its closing `;`, unless the `;` survives with
//!     a value the statement wraps.
//! 26. [`terminators_follow_their_statements`] - the tree mapping pairs a statement's `;` with the
//!     `;` of the statement it pairs the statement with, and deletes or inserts it with a statement
//!     it deletes or inserts - unless the `;` goes with a value the statement wraps.
//! 27. [`updated_leaves_are_not_deleted_and_inserted`] - a leaf the mapping pairs with a leaf that
//!     reads differently is never painted `Delete` while its partner is painted `Insert`.
//! 28. [`removed_nodes_are_not_made_of_kept_ones`] - a node the mapping deletes or inserts is not
//!     made of exactly the children of one node of its own kind on the other side.
//! 29. [`whitespace_only_changes_split_by_preset`] - when the two files differ only in whitespace,
//!     `Minimal` paints nothing and `Extended` paints the whitespace that changed; not where
//!     indentation is syntax and a line changed block, which is an edit.
//! 30. [`spaces_before_edits_follow_their_count`] - in an `Extended` painting, the space before an
//!     edit inside a line goes with the edit exactly when the edit changed how many spaces are
//!     there - with the edit's own label, or as the addition/removal the space itself is
//!     (`Insert` after, `Delete` before); at a line's start, a change of indentation is painted
//!     from column 0. A space that follows a token the other side of the pair moved is painted
//!     with that side's label too; a move or an update at a line's start may carry the
//!     indentation along painted `Move`/`Update`, and the indentation painted as the side's own
//!     addition/removal is the move's shadow (or, on a tab-indented line, the kept tabs going
//!     with the first edit). Where a word added or removed beside an edit changed the stretch's
//!     spacing, the space before the edit may go with it.
//! 31. [`changed_parts_are_painted_whole`] - in an `Extended` painting, a number, version part or
//!     word of a comment or string that changed is painted whole and no further: a separator beside
//!     it stays unpainted, except between two changed parts, where it goes with the right-hand one,
//!     and except a date's separator (`2022/04/06`'s `/`, `10:07:32`'s `:`, `May 20, 2024`'s `,`),
//!     which goes with the number or year on its right; an inserted or deleted part takes the
//!     separator on its left (on its right at a sequence's start), or the whole sequence it sits
//!     in is painted as one `Update` against the other side's. A lone painting is held to it
//!     too, unless it is named `Minimal`.
//! 32. [`reindented_lines_paint_their_indentation_change`] - in an `Extended` painting, a line kept
//!     on both sides whose indentation changed paints the change from column 0: the indentation
//!     it gained `Insert`, the indentation it lost `Delete`. Where indentation is syntax (Python,
//!     YAML), the `Minimal` painting does too where the line changed block, not on a line
//!     re-indented within its block or a continuation line inside brackets.
//! 33. [`reordered_sequences_are_moves`] - when the mapping pairs two nodes whose elements are the
//!     same elements, unchanged, in another order, every element is paired with one that reads
//!     the same: a strict reordering is moves, never updates.
//! 34. [`reordered_separators_follow_their_elements`] - in a strict reordering mapped as moves, an
//!     element that has a separator after it on both sides takes it along, the separators left
//!     over pair in order, and no painting marks a separator or bracket of it inserted or deleted.
//! 35. [`extended_is_coarser_where_presets_differ`] - wherever `Minimal` and `Extended` label a
//!     byte differently, `Extended`'s label is `Update`: `Minimal` may split a renamed word into
//!     kept and changed characters, but never paints `Update` what `Extended` moves, inserts or
//!     deletes.
//! 36. [`block_openers_paint_their_indentation`] - where indentation is syntax, a `Minimal`
//!     painting paints a block opener, the new line right above kept lines re-indented under it,
//!     from column 0 (`Delete` for a removed one the lines came out from under).
//! 37. [`kept_text_between_edits_is_moved`] - in an `Extended` painting, no visible text is left
//!     unpainted between two painted pieces of one row (of at most 120 bytes): kept text there is
//!     moved. Invariant 5 is the same rule for a gap of whitespace.
//! 38. [`digit_runs_are_painted_whole`] - an updated digit run that changed length is painted
//!     whole in every painting; under `Minimal` a run that kept its length leaves the digits both
//!     share at either end unpainted.
//! 39. [`list_heads_take_their_blank`] - in an `Extended` painting, a list's new head, inserted
//!     or deleted right after its opening bracket up to a `,`, takes the blank after the `,`.
//! 40. [`blanks_after_added_words_stay`] - in an `Extended` painting, a word added or removed
//!     mid-row between a blank and kept text leaves the blank after it unpainted (30 judges only
//!     the blank before an edit).
//! 41. [`member_dots_wait_for_earlier_paint`] - in an `Extended` painting, the `.` before an
//!     updated member stays unpainted when nothing visible earlier on its row is painted.
//! 42. [`sigils_stay_when_their_names_change`] - a colour's `#`, an interpolation's `${`/`}`, and a
//!     partly kept name's `$` stay unpainted when only what follows them changed.
//!
//! 37 to 42 come from the `settings-example-*` fixtures, the painting standard
//! (`research/data/quality/settings_example_painting_rules.md`); older fixtures that predate it
//! record their violations as known ones.
//!
//! 4 and 5 read only the paintings `EXTENDED` answers to (see [`paintings_with_labels`]); `MINIMAL`
//! is free to leave whitespace alone. 9 is the only rule comparing the two ground truths'
//! rendered labels: they may chunk an edit differently, but cannot disagree about what survives.
//! 10 to 15 read the tree mapping through [`Caches`], so they can ask about pairs and do not
//! inherit the column-shift `Move` artifact that limits 9 to one direction. 14 compares tokens,
//! not text, because `Identical` subtrees may differ in whitespace. 19 is also a rule of the
//! renderer, which reads the same token list.
//!
//! Rejected as invariants: delimiter agreement *within a painting* (a `}` legitimately moves
//! while its `{` stays) and "a matched pair lands in one painting entry" (a rename is ordinarily
//! painted as a `Delete` plus an `Insert`).
//!
//! **All of them are intra-fixture**; `cross_fixture_convention_census`
//! (`tests/exploratory.rs`) covers the cross-fixture axis. They run as each fixture stub's
//! `invariants()` test, so a fixture records its own known violations beside its other clamps
//! rather than in a corpus-wide exemption list.

use std::collections::HashMap;

use anyhow::Result;
use tree_sitter::Node;

use super::{
    Caches, HumanTextSpan, MarkKind, NamedTextMapping, NodeStatus, TextLabel, label_bytes,
    load_with, paintings_for_mode, rebuild_caches_for_mapping, status_after, status_before,
};
use crate::code::Code;
use crate::diff::text::trailing_whitespace::changed_trailing_whitespace;
use crate::diff::text::{RenderOptions, WHOLE_TOKENS};

/// One painting projected to per-byte labels, `[before, after]` - `None` where nothing paints that
/// byte.
pub(crate) type PaintedLabels = [Vec<Option<TextLabel>>; 2];

/// Where a violation is, on one side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViolationSite {
    /// 0 = before, 1 = after - the same side convention `TextDiff::all` and `PaintedLabels` use.
    pub side: usize,
    /// **0-based rows, byte columns** (the [`HumanTextSpan`] convention, for tools). Messages say
    /// 1-based rows, as a gutter shows them.
    pub span: HumanTextSpan,
}

/// One way a fixture's ground truth contradicts itself: which rule, what it says, and where to
/// look. The sites let a tool (`human_solver`'s `V` popup) jump to each location.
#[derive(Debug, Clone)]
pub struct GroundTruthViolation {
    /// Which of the rules, numbered as the module doc lists them.
    pub invariant: u8,
    /// The painting this is about, or `None` for a rule that reads only the tree mapping.
    pub painting: Option<String>,
    /// The human-readable line - what a test failure prints and what the popup lists.
    pub message: String,
    /// Every place to look, with runs of contiguous bytes already collapsed into one span each.
    pub sites: Vec<ViolationSite>,
}

impl std::fmt::Display for GroundTruthViolation {
    /// `[9] painting 'Extended' before paints ...` - the rule's number, then its sentence. Not part
    /// of
    /// `message` because `human_solver`'s popup shows the number in its own column.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.invariant, self.message)
    }
}

impl GroundTruthViolation {
    fn new(
        invariant: u8,
        painting: Option<&str>,
        message: String,
        sites: Vec<ViolationSite>,
    ) -> Self {
        Self {
            invariant,
            painting: painting.map(str::to_string),
            message,
            sites,
        }
    }
}

/// At most this many sites are carried per violation. The message's count stays exact; this only
/// bounds how many can be jumped to.
const MAX_SITES: usize = 20;

/// The span covering `start..end` of `contents`, in 0-based rows and byte columns.
fn span_of_bytes(contents: &str, start: usize, end: usize) -> HumanTextSpan {
    let row_and_column = |offset: usize| {
        let row = contents[..offset].matches('\n').count();
        let column = offset - contents[..offset].rfind('\n').map_or(0, |index| index + 1);
        (row, column)
    };
    let (start_row, start_column) = row_and_column(start);
    let (end_row, end_column) = row_and_column(end);
    HumanTextSpan {
        start_row,
        start_column,
        end_row,
        end_column,
    }
}

/// The span a node occupies (`tree_sitter::Point::column` is already a byte offset).
fn span_of_node(node: Node) -> HumanTextSpan {
    HumanTextSpan {
        start_row: node.start_position().row,
        start_column: node.start_position().column,
        end_row: node.end_position().row,
        end_column: node.end_position().column,
    }
}

/// Byte offsets on one side as sites, with contiguous offsets collapsed into one span each (a
/// jump per byte is useless). `offsets` must be ascending.
fn sites_from_offsets(side: usize, contents: &str, offsets: &[usize]) -> Vec<ViolationSite> {
    let mut sites: Vec<ViolationSite> = Vec::new();
    let mut run: Option<(usize, usize)> = None;
    for &offset in offsets {
        match run {
            Some((start, end)) if end == offset => run = Some((start, offset + 1)),
            Some((start, end)) => {
                sites.push(ViolationSite {
                    side,
                    span: span_of_bytes(contents, start, end),
                });
                run = Some((offset, offset + 1));
            }
            None => run = Some((offset, offset + 1)),
        }
        if sites.len() >= MAX_SITES {
            return sites;
        }
    }
    if let Some((start, end)) = run {
        sites.push(ViolationSite {
            side,
            span: span_of_bytes(contents, start, end),
        });
    }
    sites
}

/// What invariants 2 and 8 carry while scoring one `Minimal` alternative against every `Extended`
/// one: both report only the closest counterpart, since the alternatives are a disjunction (see
/// [`extended_painting_covers_minimal`]).
struct ClosestExtended<'a> {
    /// Bytes the two disagree about - the number being minimised.
    count: usize,
    /// The `Extended` alternative's own name (invariant 2's message).
    name: &'a str,
    /// 1-based rows, per side, for the message's row list.
    rows: [Vec<usize>; 2],
    /// Byte offsets, per side, for the violation's sites.
    offsets: [Vec<usize>; 2],
    /// One example, already phrased (invariant 8's message); empty where there is none.
    detail: String,
}

/// One site covering a whole row's `start_column..end_column`, 0-based.
fn site_on_row(side: usize, row: usize, start_column: usize, end_column: usize) -> ViolationSite {
    ViolationSite {
        side,
        span: HumanTextSpan {
            start_row: row,
            start_column,
            end_row: row,
            end_column,
        },
    }
}

/// Every way `name`'s ground truth contradicts itself, in a stable order. Empty is a pass.
pub fn ground_truth_invariant_violations(name: &str) -> Result<Vec<GroundTruthViolation>> {
    let (before, after) = &*crate::test::helper::handmade_test_code_pair(name)?;
    ground_truth_invariant_violations_for(&load_with(name, before, after)?, before, after)
}

/// [`ground_truth_invariant_violations`] over an already-loaded mapping and code pair.
/// **`human_solver` must call this one**: its mapping is in memory and usually unsaved, so the
/// by-name form would report violations the reader has just repaired.
pub fn ground_truth_invariant_violations_for(
    mapping: &super::HumanMapping,
    before: &Code,
    after: &Code,
) -> Result<Vec<GroundTruthViolation>> {
    let mut violations = Vec::new();

    // Every check reads the painting through the scorer's own projection (`label_bytes`), so an
    // invariant can never fire on a byte no comparison looks at.
    let mut paintings: Vec<(&str, PaintedLabels)> = Vec::new();
    for named in &mapping.text_mappings {
        paintings.push((named.name.as_str(), painted_labels(named, before, after)?));
    }

    // Invariant 1 in its strict form for every painting `Minimal` answers to, a lone one
    // included, and in its Extended form for a painting only `Extended` reads: no painted run
    // ends on trailing whitespace, and the trailing whitespace that changed is painted whole.
    let answers_to_minimal: Vec<&str> = paintings_answering(mapping, RenderOptions::MINIMAL)
        .into_iter()
        .map(|named| named.name.as_str())
        .collect();
    for (name, labels) in &paintings {
        if answers_to_minimal.contains(name) {
            violations.extend(minimal_never_paints_trailing_whitespace(
                name, labels, before, after,
            ));
        } else {
            violations.extend(rows_end_on_visible_characters(name, labels, before, after));
            violations.extend(extended_paints_changed_trailing_whitespace(
                name, labels, before, after,
            ));
        }
    }
    // Reads the spans, not the labels - see `painted_ranges_do_not_overlap`.
    for named in &mapping.text_mappings {
        violations.extend(painted_ranges_do_not_overlap(named, before, after));
    }
    violations.extend(extended_painting_covers_minimal(mapping, before, after)?);
    violations.extend(presets_agree_on_what_survives(mapping, before, after)?);
    violations.extend(extended_is_coarser_where_presets_differ(
        mapping, before, after,
    )?);
    // Built once: resolving the mapping's paths into `Caches` is most of what a tree-reading rule
    // costs on a large fixture, and 3 and 9 read the same caches the context holds.
    let context = match (before.ast.as_ref(), after.ast.as_ref()) {
        (Some(before_tree), Some(after_tree)) => Some(TreeContext::build(
            mapping,
            before_tree.root_node(),
            after_tree.root_node(),
        )),
        _ => None,
    };
    let caches = context.as_ref().map(|context| &context.caches);
    violations.extend(mapping_and_painting_agree_on_what_survives(
        mapping, &paintings, caches, before, after,
    )?);
    violations.extend(delimiter_pairs_agree(
        mapping, &paintings, caches, before, after,
    ));
    if let Some(context) = &context {
        for (name, labels) in &paintings {
            violations.extend(paired_leaves_are_not_deleted_and_inserted(
                name, labels, context, before, after,
            ));
            violations.extend(updated_leaves_are_not_deleted_and_inserted(
                name, labels, context, before, after,
            ));
            violations.extend(removed_leaves_are_painted(
                name, labels, context, before, after,
            ));
            violations.extend(edited_leaves_are_painted(
                name, labels, context, before, after,
            ));
        }
        for named in &mapping.text_mappings {
            violations.extend(painting_implies_mapping_edits(
                mapping, named, before, after,
            ));
        }
        for named in &mapping.text_mappings {
            let labels = &paintings
                .iter()
                .find(|(name, _)| *name == named.name.as_str())
                .expect("one labelling per painting")
                .1;
            violations.extend(painted_updates_are_not_removed(
                named, labels, context, before, after,
            ));
            violations.extend(identical_pairs_are_not_painted_removed(
                &named.name,
                labels,
                context,
                before,
                after,
            ));
            violations.extend(painted_matches_hold_the_mapping_partner(
                named, context, before, after,
            ));
        }
        for (name, labels) in &paintings {
            violations.extend(identifier_updates_are_painted_by_preset(
                name, labels, context, before, after,
            ));
            violations.extend(tokens_are_painted_whole(
                name, labels, context, before, after,
            ));
            violations.extend(call_dots_go_with_their_member(
                name, labels, context, before, after,
            ));
            violations.extend(removed_statements_take_their_terminator(
                name, labels, context, before, after,
            ));
        }
        violations.extend(terminators_follow_their_statements(context, before, after));
        violations.extend(removed_nodes_are_not_made_of_kept_ones(
            context, before, after,
        ));
        violations.extend(boolean_flips_are_one_edit(
            &paintings, context, before, after,
        ));
        violations.extend(identical_entries_are_token_identical(
            context, before, after,
        ));
        violations.extend(match_but_not_identical_entries_differ(
            context, before, after,
        ));
        violations.extend(single_valued_fields_hold_a_pair(context, before, after));
        violations.extend(wrapped_tokens_are_paired(context, before, after));
    }
    // Invariants 4 and 5 read only the paintings `EXTENDED` answers to.
    let (leading, interior, minimal_indentation) =
        extended_painting_whitespace_violations(mapping, before, after)?;
    violations.extend(leading);
    violations.extend(interior);
    violations.extend(minimal_indentation);
    violations.extend(whitespace_only_changes_split_by_preset(
        mapping, before, after,
    )?);
    violations.extend(spaces_before_edits_follow_their_count(
        mapping, before, after,
    )?);
    violations.extend(changed_parts_are_painted_whole(mapping, before, after)?);
    violations.extend(reindented_lines_paint_their_indentation_change(
        mapping, before, after,
    )?);
    violations.extend(block_openers_paint_their_indentation(
        mapping, before, after,
    )?);
    violations.extend(settings_example_standard_violations(
        mapping, before, after,
    )?);
    if let Some(context) = &context {
        violations.extend(reordered_sequences_are_moves(context, before, after));
        violations.extend(reordered_separators_follow_their_elements(
            &paintings, context, before, after,
        ));
    }

    // An embedded layer is a file of its own: every rule reads it against its decoded pair. Its
    // sites are in the decoded text, which the host's rows do not show, so they are dropped here;
    // the same violations, sites and all, are what the layer reports when it is open. A painted
    // layer paints its stretch of the host files, so the host's own rules do not judge a site
    // there: the host painting is not what grading reads for those bytes.
    let mut painted_stretches: Vec<(usize, std::ops::Range<usize>)> = Vec::new();
    let mut layer_violations = Vec::new();
    for layer in &mapping.embedded {
        let decoded = layer.resolve(before, after)?;
        if !layer.mapping.text_mappings.is_empty() {
            for (side, offsets) in [(0, &decoded.before_offsets), (1, &decoded.after_offsets)] {
                let end = *offsets.last().expect("a byte map is never empty");
                painted_stretches.push((side, offsets[0]..end));
            }
        }
        for violation in
            ground_truth_invariant_violations_for(&layer.mapping, &decoded.before, &decoded.after)?
        {
            layer_violations.push(GroundTruthViolation {
                message: format!(
                    "[embedded {} at {:?}] {}",
                    layer.language, layer.before_path, violation.message
                ),
                sites: Vec::new(),
                ..violation
            });
        }
    }
    if !painted_stretches.is_empty() {
        let contents = [&before.contents, &after.contents];
        let in_a_layer = |site: &ViolationSite| {
            let start = super::byte_offset(
                contents[site.side],
                site.span.start_row,
                site.span.start_column,
            );
            let end =
                super::byte_offset(contents[site.side], site.span.end_row, site.span.end_column);
            let (Some(start), Some(end)) = (start, end) else {
                return false;
            };
            painted_stretches.iter().any(|(side, stretch)| {
                *side == site.side && stretch.start <= start && end <= stretch.end
            })
        };
        violations.retain(|violation| {
            violation.sites.is_empty() || !violation.sites.iter().all(in_a_layer)
        });
    }
    violations.extend(layer_violations);

    Ok(violations)
}

/// One painting reduced to per-byte labels, `[before, after]`.
pub(crate) fn painted_labels(
    named: &NamedTextMapping,
    before: &Code,
    after: &Code,
) -> Result<PaintedLabels> {
    let mut spans: [Vec<(HumanTextSpan, TextLabel)>; 2] = [Vec::new(), Vec::new()];
    for entry in &named.mapping.entries {
        let label = TextLabel::from_verdict(entry.verdict(&before.contents, &after.contents)?);
        for span in &entry.before {
            spans[0].push((*span, label));
        }
        for span in &entry.after {
            spans[1].push((*span, label));
        }
    }
    Ok([
        label_bytes(&before.contents, &spans[0]),
        label_bytes(&after.contents, &spans[1]),
    ])
}

// ─────────────────────────────────────────────────────────────────────────────────────────────
// Invariant 1: Minimal never paints trailing whitespace; Extended paints the trailing whitespace
// that changed, and ends no other painted run on it
// ─────────────────────────────────────────────────────────────────────────────────────────────

/// **Invariant 1**, the `Extended` half: no painted run may end in a row's **trailing**
/// whitespace, a stripe of colour hanging off the end of a line, pointing at nothing.
///
/// A run ending on a space mid-row is the ordinary shape of an edit (deleting `foo ` from
/// `foo bar`), and a run that is *entirely* whitespace has no visible character to end on; both
/// pass. The second is how `Extended` paints trailing whitespace that changed, the change
/// `RenderOptions::changed_trailing_whitespace` paints: the run is the whitespace alone, never
/// glued to the code before it. That painting is required of `Extended` by
/// [`extended_paints_changed_trailing_whitespace`]. A row with nothing visible is skipped for
/// the same reason.
///
/// Held only to paintings `Minimal` does not answer to; those get
/// [`minimal_never_paints_trailing_whitespace`].
///
/// Checked against the projected labels, not raw spans, so the `\n` a span ending at column 0 of
/// the next row swallows is not reported: nothing paints it.
pub(crate) fn rows_end_on_visible_characters(
    painting: &str,
    labels: &PaintedLabels,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let mut violations = Vec::new();
    for (side, contents) in [(0usize, &before.contents), (1usize, &after.contents)] {
        let mut offset = 0usize;
        for (row, line) in contents.split('\n').enumerate() {
            let start = offset;
            offset += line.len() + 1;
            if !line.chars().any(|c| !c.is_whitespace()) {
                continue;
            }
            let Some(last) = (0..line.len())
                .rev()
                .find(|&i| labels[side][start + i].is_some())
            else {
                continue;
            };
            // `last` can land inside a multi-byte character; the character it belongs to is the
            // one a reader sees at the end of the painted run.
            let boundary = (0..=last)
                .rev()
                .find(|&i| line.is_char_boundary(i))
                .unwrap_or(0);
            let Some(character) = line[boundary..].chars().next() else {
                continue;
            };
            if !character.is_whitespace() {
                continue;
            }
            // Only *trailing* whitespace counts.
            if line[boundary..].chars().any(|c| !c.is_whitespace()) {
                continue;
            }
            // An all-whitespace run is exempt. Both ends snap to character boundaries: `last` is a
            // byte index.
            let run_start = (0..=last)
                .rev()
                .take_while(|&i| labels[side][start + i].is_some())
                .last()
                .unwrap_or(last);
            let run_start = (0..=run_start)
                .rev()
                .find(|&i| line.is_char_boundary(i))
                .unwrap_or(0);
            let run_end = boundary + character.len_utf8();
            if line[run_start..run_end].chars().all(char::is_whitespace) {
                continue;
            }
            violations.push(GroundTruthViolation::new(
                1,
                Some(painting),
                format!(
                    "painting '{painting}' {} row {} ends its last painted run on {character:?}, \
                     not on a visible character: {line:?}",
                    side_name(side),
                    row + 1,
                ),
                vec![site_on_row(side, row, run_start, run_end)],
            ));
        }
    }
    violations
}

/// **Invariant 1**, the `Minimal` half: a painting `Minimal` answers to never paints a byte of a
/// row's trailing whitespace, not even whitespace that changed, and not on a row with nothing
/// visible either. The data side of `RenderOptions::changed_trailing_whitespace` being off under
/// `MINIMAL`. A lone painting answers to `Minimal` too, so it is held to this form.
///
/// A `\r` ending the row is the line break, not whitespace on it (invariant 29 leaves line breaks
/// out the same way).
pub(crate) fn minimal_never_paints_trailing_whitespace(
    painting: &str,
    labels: &PaintedLabels,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let mut violations = Vec::new();
    for (side, contents) in [(0usize, &before.contents), (1usize, &after.contents)] {
        // Whitespace inside a string literal is the string's content, not the line's trailing
        // whitespace: a `Minimal` painting may end a highlight on it with the string (the mirror
        // of invariant 6's leading-whitespace exemption).
        let strings = string_ranges(if side == 0 { before } else { after });
        for (row, start, line) in rows_of(contents) {
            let line = line.strip_suffix('\r').unwrap_or(line);
            let content_end = line.trim_end().len();
            let painted: Vec<usize> = (content_end..line.len())
                .filter(|&i| labels[side][start + i].is_some())
                .filter(|&i| !in_ranges(&strings, start + i))
                .collect();
            if let (Some(&low), Some(&high)) = (painted.first(), painted.last()) {
                violations.push(GroundTruthViolation::new(
                    1,
                    Some(painting),
                    format!(
                        "painting '{painting}' {} row {} paints columns {low}..{} of its trailing \
                         whitespace ({} byte(s)) - Minimal never paints trailing whitespace, \
                         changed or not: {line:?}",
                        side_name(side),
                        row + 1,
                        high + 1,
                        painted.len(),
                    ),
                    vec![site_on_row(side, row, low, high + 1)],
                ));
            }
        }
    }
    violations
}

/// **Invariant 1**, the `Extended` requirement: a painting only `Extended` answers to paints
/// every byte of a row's trailing whitespace that changed. "Changed" is the reading
/// [`changed_trailing_whitespace`] gives the two files - the one
/// `RenderOptions::changed_trailing_whitespace` paints - so the rows line up here as in the
/// engine: a row kept on both sides whose trailing run differs from its partner's is one change,
/// painted whole on each side that has a run. A row with no partner is a new or gone line, and
/// its trailing whitespace goes with the line and asks nothing; a `\r` is the line break, not
/// whitespace on the row; when the line diff gives up, nothing is asked.
///
/// Held only to paintings `Minimal` does not answer to; those get
/// [`minimal_never_paints_trailing_whitespace`], which forbids painting any of it.
///
/// Checked against the projected labels, like the rest of the painting rules.
pub(crate) fn extended_paints_changed_trailing_whitespace(
    painting: &str,
    labels: &PaintedLabels,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let (before_runs, after_runs) = changed_trailing_whitespace(&before.contents, &after.contents);
    let contents = [&before.contents, &after.contents];
    let mut violations = Vec::new();
    for (side, runs) in [(0usize, &before_runs), (1usize, &after_runs)] {
        for run in runs {
            let source = &run.source;
            let (Some(start), Some(end)) = (
                super::byte_offset(contents[side], source.start_row, source.start_column),
                super::byte_offset(contents[side], source.end_row, source.end_column),
            ) else {
                continue;
            };
            let total = end - start;
            let painted = (start..end)
                .filter(|&offset| labels[side][offset].is_some())
                .count();
            if painted == total {
                continue;
            }
            let line = rows_of(contents[side])
                .find(|(row, _, _)| *row == source.start_row)
                .map(|(_, _, line)| line.strip_suffix('\r').unwrap_or(line))
                .unwrap_or("");
            violations.push(GroundTruthViolation::new(
                1,
                Some(painting),
                format!(
                    "painting '{painting}' {} row {} leaves {} of {total} byte(s) of the \
                     trailing whitespace that changed (against {} row {}) unpainted: {line:?}",
                    side_name(side),
                    source.start_row + 1,
                    total - painted,
                    side_name(1 - side),
                    run.destination.start_row + 1,
                ),
                vec![site_on_row(
                    side,
                    source.start_row,
                    source.start_column,
                    source.end_column,
                )],
            ));
        }
    }
    violations
}

// ─────────────────────────────────────────────────────────────────────────────────────────────
// Invariant 2: Extended paints everything Minimal paints
// ─────────────────────────────────────────────────────────────────────────────────────────────

/// Whatever `Minimal` paints, `Extended` paints too.
///
/// The presets differ in *how much* of an edit to highlight, not in *what* the edit is. Only
/// painted-or-not is compared, since `Extended` routinely widens a `Move` into the enclosing
/// `Update`. A lone painting answers for both presets, so nothing is compared. With several
/// alternatives per preset, each `Minimal` need only be covered by *some* `Extended`: holding one
/// arm of a disjunction to another's `Extended` asserts a pairing the painter never claimed.
fn extended_painting_covers_minimal(
    mapping: &super::HumanMapping,
    before: &Code,
    after: &Code,
) -> Result<Vec<GroundTruthViolation>> {
    let (Ok(minimal), Ok(extended)) = (
        paintings_for_mode(mapping, RenderOptions::MINIMAL),
        paintings_for_mode(mapping, RenderOptions::EXTENDED),
    ) else {
        return Ok(Vec::new());
    };
    // A single painting is trivially its own superset.
    if minimal
        .iter()
        .all(|m| extended.iter().any(|f| std::ptr::eq(*m, *f)))
    {
        return Ok(Vec::new());
    }

    let mut violations = Vec::new();
    for minimal in &minimal {
        let minimal_labels = painted_labels(minimal, before, after)?;
        let mut closest: Option<ClosestExtended> = None;
        for extended in &extended {
            let extended_labels = painted_labels(extended, before, after)?;
            let mut missing = 0usize;
            let mut rows: [Vec<usize>; 2] = [Vec::new(), Vec::new()];
            let mut offsets: [Vec<usize>; 2] = [Vec::new(), Vec::new()];
            for (side, contents) in [(0usize, &before.contents), (1usize, &after.contents)] {
                for (offset, (minimal, extended)) in minimal_labels[side]
                    .iter()
                    .zip(extended_labels[side].iter())
                    .enumerate()
                {
                    if minimal.is_some() && extended.is_none() {
                        missing += 1;
                        rows[side].push(row_of(contents, offset));
                        offsets[side].push(offset);
                    }
                }
            }
            if closest.as_ref().is_none_or(|best| missing < best.count) {
                closest = Some(ClosestExtended {
                    count: missing,
                    name: extended.name.as_str(),
                    rows,
                    offsets,
                    detail: String::new(),
                });
            }
        }
        if let Some(ClosestExtended {
            count: missing,
            name: extended,
            rows,
            offsets,
            ..
        }) = closest
            && missing > 0
        {
            violations.push(GroundTruthViolation::new(
                2,
                Some(&minimal.name),
                format!(
                    "painting '{}' paints {missing} byte(s) that '{extended}' leaves unpainted, on \
                     {} - an Extended painting must cover everything its Minimal counterpart \
                     covers",
                    minimal.name,
                    site_rows(&rows),
                ),
                [
                    sites_from_offsets(0, &before.contents, &offsets[0]),
                    sites_from_offsets(1, &after.contents, &offsets[1]),
                ]
                .concat(),
            ));
        }
    }
    Ok(violations)
}

// ─────────────────────────────────────────────────────────────────────────────────────────────
// Invariants 4, 5 and 6: what each preset may and may not do with whitespace
// ─────────────────────────────────────────────────────────────────────────────────────────────

/// Every painting of `mapping` that `options`' own rules can be held to, paired with its per-byte
/// labels. A lone painting counts for both presets - **except** when it is explicitly named for
/// the *other* preset: holding a reading labelled *minimal* to the generous preset's rules
/// asserts something the painter never claimed.
pub(crate) fn paintings_with_labels<'a>(
    mapping: &'a super::HumanMapping,
    before: &Code,
    after: &Code,
    options: RenderOptions,
) -> Result<Vec<(&'a str, PaintedLabels)>> {
    paintings_answering(mapping, options)
        .into_iter()
        .map(|named| Ok((named.name.as_str(), painted_labels(named, before, after)?)))
        .collect()
}

/// The paintings [`paintings_with_labels`] reads, without projecting them.
fn paintings_answering(
    mapping: &super::HumanMapping,
    options: RenderOptions,
) -> Vec<&NamedTextMapping> {
    let Ok(paintings) = paintings_for_mode(mapping, options) else {
        return Vec::new();
    };
    // Only a *lone* painting can be misnamed this way: with several, `paintings_for_mode` has
    // already filtered by name.
    let wanted_minimal = options == RenderOptions::MINIMAL;
    let several = paintings.len() > 1;
    paintings
        .into_iter()
        .filter(|named| {
            several
                || !(designates_minimal(&named.name) || designates_extended(&named.name))
                || designates_minimal(&named.name) == wanted_minimal
        })
        .collect()
}

/// Whether a painting's name declares it the `Minimal` reading (the name, or the name and a
/// qualifier - `human_mapping::designates_preset`'s rule). `pub` for `human_solver`, which keeps
/// invariant 6 for the painter as they paint.
pub fn designates_minimal(name: &str) -> bool {
    super::designates_preset(name, "Minimal")
}

/// Whether a painting's name declares it the `Extended` reading. `pub` for `human_solver`, which
/// keeps invariant 4 for the painter when branching a painting.
pub fn designates_extended(name: &str) -> bool {
    super::designates_preset(name, "Extended")
}

/// Rows of `contents` as `(row index, byte offset of the row, the row itself)`.
fn rows_of(contents: &str) -> impl Iterator<Item = (usize, usize, &str)> {
    let mut offset = 0usize;
    contents.split('\n').enumerate().map(move |(row, line)| {
        let start = offset;
        offset += line.len() + 1;
        (row, start, line)
    })
}

/// **Invariant 4.** If an `Extended` painting calls *every* visible character on a line inserted,
/// or every one deleted, the whole line up to its last visible character - whitespace included - is
/// accounted for. A line entering or leaving the file does so whole; unpainted whitespace in it
/// reads as several edits to a surviving line. The data-side counterpart of
/// `RenderOptions::leading_whitespace`.
///
/// "All of them", not "the first one": a *surviving* line may begin with an inserted token.
/// Only `Insert`/`Delete`: a wholly `Move`d or `Update`d line survives, and its whitespace may
/// genuinely be unchanged. Any verdict on the whitespace passes, only **unpainted** bytes are
/// reported: pairing shared indentation in a `Match` is a stronger claim, not a weaker one
/// (`go-lazygit-switch-to-strings` row 22). A line with nothing visible is skipped.
///
/// The one exception is *kept* indentation: a wholly changed line may leave unpainted the leading
/// whitespace it shares with a row of the other side in the same line-diff stretch - the tabs a
/// tab-indented line keeps from the row it displaced (c-linux-small-bugfix: `\t\tif (omr.omr_hitm)`
/// inserted whole, its `\t\t` identical to the deleted `\t\tif (snoop == 0x0)`'s). The painting
/// differentiates added spaces from kept tabs; the rule only asks that the kept run be accounted
/// for, and it is - on the other side.
pub(crate) fn extended_paints_a_wholly_changed_line_whole(
    painting: &str,
    labels: &PaintedLabels,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let mut violations = Vec::new();
    let stretches = line_diff_stretches(before, after);
    for (side, contents) in [(0usize, &before.contents), (1usize, &after.contents)] {
        for (row, start, line) in rows_of(contents) {
            let visible: Vec<usize> = line
                .char_indices()
                .filter(|(_, c)| !c.is_whitespace())
                .map(|(i, _)| i)
                .collect();
            if visible.is_empty() {
                continue;
            }
            let Some(label) = labels[side][start + visible[0]] else {
                continue;
            };
            if !matches!(label, TextLabel::Insert | TextLabel::Delete) {
                continue;
            }
            if !visible
                .iter()
                .all(|&i| labels[side][start + i] == Some(label))
            {
                continue;
            }
            // Never past the last visible character: trailing whitespace is what invariant 1
            // forbids painting, so including it would make the two rules contradict each other.
            let end = visible.last().copied().unwrap_or(0)
                + line[visible.last().copied().unwrap_or(0)..]
                    .chars()
                    .next()
                    .map_or(1, char::len_utf8);
            let unpainted: Vec<usize> = (0..end)
                .filter(|&i| labels[side][start + i].is_none())
                // Kept indentation is accounted for on the other side: the leading run's
                // unpainted prefix, when it reads as a row the other side kept with the same
                // indentation, is not a gap in this line's edit.
                .filter(|&i| {
                    let first_visible = visible[0];
                    if i >= first_visible {
                        return true;
                    }
                    let kept_prefix = (0..first_visible)
                        .take_while(|&k| labels[side][start + k].is_none())
                        .count();
                    let Some((per_stretch, stretch_of)) = &stretches else {
                        return true;
                    };
                    !(i < kept_prefix
                        && per_stretch[1 - side][stretch_of[side][row]]
                            .contains(&line.as_bytes()[..kept_prefix]))
                })
                .collect();
            // The exact columns: a human repairing the painting needs *which* bytes.
            if let (Some(&low), Some(&high)) = (unpainted.first(), unpainted.last()) {
                violations.push(GroundTruthViolation::new(
                    4,
                    Some(painting),
                    format!(
                        "painting '{painting}' {} row {} paints every visible character {label:?} \
                         but leaves columns {low}..{} unpainted ({} byte(s) of whitespace inside \
                         the line's own content): {line:?}",
                        side_name(side),
                        row + 1,
                        high + 1,
                        unpainted.len(),
                    ),
                    vec![site_on_row(side, row, low, high + 1)],
                ));
            }
        }
    }
    violations
}

/// The line diff's unmatched stretches: per side, each stretch's leading-whitespace runs, and each
/// row's stretch index.
type LineDiffStretches<'a> = (
    [Vec<std::collections::HashSet<&'a [u8]>>; 2],
    [Vec<usize>; 2],
);

/// The line diff's unmatched stretches, each with the leading-whitespace runs of its rows, per
/// side; and each row's stretch index. Invariant 4 reads from a wholly changed row's stretch the
/// other side's runs: the indentation it may share with the rows it was inserted among (or
/// deleted from), and so leave unpainted. One set per stretch, not per pair of rows, so a large
/// rewrite stays linear.
fn line_diff_stretches<'a>(before: &'a Code, after: &'a Code) -> Option<LineDiffStretches<'a>> {
    let core =
        crate::diff::text::line_diff_core(&before.contents, &after.contents, ROW_LINE_UP_MAX_EDIT)?;
    let rows = [
        rows_without_cr(&before.contents),
        rows_without_cr(&after.contents),
    ];
    let leading_run = |row: Row<'a>| {
        let len = row.text.iter().take_while(|&&b| is_spacing(b)).count();
        &row.text[..len]
    };
    let mut per_stretch: [Vec<std::collections::HashSet<&'a [u8]>>; 2] = [Vec::new(), Vec::new()];
    let mut stretch_of: [Vec<usize>; 2] = [vec![0; rows[0].len()], vec![0; rows[1].len()]];
    let mut previous = (0usize, 0usize);
    let ends = core
        .pairs
        .iter()
        .copied()
        .chain(std::iter::once((rows[0].len(), rows[1].len())));
    for (stretch, (before_end, after_end)) in ends.enumerate() {
        let mut leads: [std::collections::HashSet<&'a [u8]>; 2] = Default::default();
        for row in &rows[0][previous.0..before_end] {
            leads[0].insert(leading_run(*row));
            stretch_of[0][row.index] = stretch;
        }
        for row in &rows[1][previous.1..after_end] {
            leads[1].insert(leading_run(*row));
            stretch_of[1][row.index] = stretch;
        }
        per_stretch[0].push(std::mem::take(&mut leads[0]));
        per_stretch[1].push(std::mem::take(&mut leads[1]));
        previous = (before_end + 1, after_end + 1);
    }
    Some((per_stretch, stretch_of))
}

/// **Invariant 5.** An `Extended` painting never leaves an all-whitespace run unpainted between two
/// painted regions on the same row: that breaks one highlight into two edits. A gap holding any
/// visible character is a real gap between two edits and passes.
pub(crate) fn no_unpainted_whitespace_between_painted_regions(
    painting: &str,
    labels: &PaintedLabels,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let mut violations = Vec::new();
    for (side, contents) in [(0usize, &before.contents), (1usize, &after.contents)] {
        for (row, start, line) in rows_of(contents) {
            let painted: Vec<usize> = (0..line.len())
                .filter(|&i| labels[side][start + i].is_some())
                .collect();
            let (Some(&first), Some(&last)) = (painted.first(), painted.last()) else {
                continue;
            };
            let mut run: Option<usize> = None;
            for i in first..=last {
                if labels[side][start + i].is_some() {
                    if let Some(run_start) = run.take()
                        && line[run_start..i].chars().all(char::is_whitespace)
                    {
                        violations.push(GroundTruthViolation::new(
                            5,
                            Some(painting),
                            format!(
                                "painting '{painting}' {} row {} leaves columns {}..{} unpainted \
                                 between two painted regions, and they are only whitespace: \
                                 {line:?}",
                                side_name(side),
                                row + 1,
                                run_start,
                                i,
                            ),
                            vec![site_on_row(side, row, run_start, i)],
                        ));
                    }
                } else if run.is_none() {
                    run = Some(i);
                }
            }
        }
    }
    violations
}

/// Byte ranges of `code`'s string literals - nodes whose kind names a string (`string`,
/// `string_content`, `template_string`, `raw_string`, ...), the same substring test
/// `diff::text::is_content_node` uses. Whitespace inside them is the string's content, not the
/// code's indentation: a row inside Lua's `[[...]]` or Python's `"""..."""` may lead with spaces
/// a painting legitimately claims with the string they belong to.
fn string_ranges(code: &Code) -> Vec<std::ops::Range<usize>> {
    let mut ranges = Vec::new();
    let Some(tree) = code.ast.as_ref() else {
        return ranges;
    };
    let mut stack = vec![tree.root_node()];
    while let Some(node) = stack.pop() {
        if node.kind().contains("string") {
            ranges.push(node.byte_range());
        }
        let mut cursor = node.walk();
        stack.extend(node.children(&mut cursor));
    }
    ranges.sort_by_key(|range| range.start);
    ranges
}

/// Whether `byte` lies inside one of `ranges`, sorted by start - string-literal content.
fn in_ranges(ranges: &[std::ops::Range<usize>], byte: usize) -> bool {
    ranges
        .binary_search_by(|range| {
            if byte < range.start {
                std::cmp::Ordering::Greater
            } else if byte >= range.end {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

/// **Invariant 6.** A `Minimal` painting never paints a line's leading whitespace.
///
/// The mirror of invariant 4, and the data side of `RenderOptions::leading_whitespace` being off
/// under `MINIMAL`: a `Minimal` painting that claims indentation grades omnidiff against a
/// reading `MINIMAL` never produces. Unconditional on the verdict, `Insert` on a new line
/// included - that is exactly where the presets part company. A line with nothing visible is
/// skipped, as in invariants 1 and 4. Whitespace inside a string literal is exempt: it is the
/// string's content, not indentation (lua-neovim-neovim-constant-changes' expected-screen rows
/// inside `[[...]]`), so a `Minimal` painting may claim it with the string. Where indentation is
/// syntax ([`crate::code::language::indentation_is_syntax`]) two more are exempt, painted
/// `Insert` on the after side or `Delete` on the before side: the indentation a kept line gained
/// or lost, which re-indenting a Python line changes the meaning of (`settings-example-python`'s
/// loop moved under `if __debug__:`, invariant 32), and a block opener's whole indentation
/// (invariant 36). Any other new line's indentation stays unpainted there too.
///
/// The mapping, when given, also lines up a line that changed besides its indentation (see
/// [`syntax_indentation`]).
pub(crate) fn minimal_never_paints_leading_whitespace(
    painting: &str,
    labels: &PaintedLabels,
    mapping: Option<&super::HumanMapping>,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let mut violations = Vec::new();
    let syntax =
        crate::code::language::indentation_is_syntax(before.metadata.language.unwrap_or_default());
    let claimed = if syntax {
        syntax_indentation(mapping, before, after)
    } else {
        None
    };
    for (side, contents) in [(0usize, &before.contents), (1usize, &after.contents)] {
        let code = if side == 0 { before } else { after };
        let strings = string_ranges(code);
        // How many bytes from column 0 of `row` this side may paint as indentation that came or
        // went: a re-indented kept row's change, a block opener's whole indentation.
        let claimable = |row: usize, first: usize| -> usize {
            claimed.as_ref().map_or(0, |claimed| {
                if claimed.openers.contains(&(side, row)) {
                    first
                } else {
                    claimed.reindented[side].get(&row).copied().unwrap_or(0)
                }
            })
        };
        for (row, start, line) in rows_of(contents) {
            let Some(first) = line.find(|c: char| !c.is_whitespace()) else {
                continue;
            };
            let painted: Vec<usize> = (0..first)
                .filter(|&i| labels[side][start + i].is_some())
                .filter(|&i| !in_ranges(&strings, start + i))
                .filter(|&i| {
                    !(i < claimable(row, first)
                        && labels[side][start + i]
                            == Some([TextLabel::Delete, TextLabel::Insert][side]))
                })
                .collect();
            if let (Some(&low), Some(&high)) = (painted.first(), painted.last()) {
                violations.push(GroundTruthViolation::new(
                    6,
                    Some(painting),
                    format!(
                        "painting '{painting}' {} row {} paints columns {low}..{} of its own \
                         leading whitespace ({} byte(s)) - Minimal never claims a line's \
                         indentation: {line:?}",
                        side_name(side),
                        row + 1,
                        high + 1,
                        painted.len(),
                    ),
                    vec![site_on_row(side, row, low, high + 1)],
                ));
            }
        }
    }
    violations
}

/// The three preset-scoped whitespace rules, as `(invariant 4, invariant 5, invariant 6)`, kept
/// apart so a corpus sweep can say which one a fixture fails.
pub fn extended_painting_whitespace_violations(
    mapping: &super::HumanMapping,
    before: &Code,
    after: &Code,
) -> Result<(
    Vec<GroundTruthViolation>,
    Vec<GroundTruthViolation>,
    Vec<GroundTruthViolation>,
)> {
    let mut leading = Vec::new();
    let mut interior = Vec::new();
    let mut minimal_indentation = Vec::new();
    // A lone painting asserts its rendering is unambiguous, not that it follows `Extended`'s
    // conventions, so invariant 5 applies only to a painting actually named for `Extended`.
    let named_for_extended = mapping.text_mappings.len() > 1;
    for (painting, labels) in
        paintings_with_labels(mapping, before, after, RenderOptions::EXTENDED)?
    {
        leading.extend(extended_paints_a_wholly_changed_line_whole(
            painting, &labels, before, after,
        ));
        if named_for_extended {
            interior.extend(no_unpainted_whitespace_between_painted_regions(
                painting, &labels, before, after,
            ));
        }
    }
    for (painting, labels) in paintings_with_labels(mapping, before, after, RenderOptions::MINIMAL)?
    {
        minimal_indentation.extend(minimal_never_paints_leading_whitespace(
            painting,
            &labels,
            Some(mapping),
            before,
            after,
        ));
    }
    Ok((leading, interior, minimal_indentation))
}

// ─────────────────────────────────────────────────────────────────────────────────────────────
// Invariant 8: a byte one preset calls Move is not removed or added by the other
// ─────────────────────────────────────────────────────────────────────────────────────────────

/// **Invariant 8.** A byte one preset paints `Move` is never painted `Insert` or `Delete` by the
/// other. `Move` says the bytes *survive*; two renderings of one edit cannot disagree about that.
///
/// `Move` against `Update` is the ordinary widening between presets (see
/// [`extended_painting_covers_minimal`]) and is not reported. Alternatives are a disjunction, as in
/// invariant 2: each `Minimal` is scored against its closest `Extended`. A lone painting is
/// skipped.
fn presets_agree_on_what_survives(
    mapping: &super::HumanMapping,
    before: &Code,
    after: &Code,
) -> Result<Vec<GroundTruthViolation>> {
    /// Whether one byte's two readings disagree about the code being there at all.
    fn contradicts(minimal: TextLabel, extended: TextLabel) -> bool {
        matches!(
            (minimal, extended),
            (TextLabel::Move, TextLabel::Insert | TextLabel::Delete)
                | (TextLabel::Insert | TextLabel::Delete, TextLabel::Move)
        )
    }

    Ok(closest_preset_disagreements(mapping, before, after, contradicts)?
        .into_iter()
        .map(|(minimal, closest)| {
            GroundTruthViolation::new(
                8,
                Some(minimal),
                format!(
                    "{} byte(s) survive under one preset and do not under the other, on {} - {}. \
                     A Move says the code is still there, so the other preset cannot call it \
                     removed or added",
                    closest.count,
                    site_rows(&closest.rows),
                    closest.detail,
                ),
                closest_sites(&closest, before, after),
            )
        })
        .collect())
}

/// For each `Minimal` painting, the bytes both it and its closest `Extended` alternative paint
/// where `disagree(minimal label, extended label)` holds - only for a `Minimal` whose closest
/// alternative still disagrees somewhere. Alternatives are a disjunction (see
/// [`extended_painting_covers_minimal`]), so only the closest counts. Empty when one painting
/// answers for both presets.
fn closest_preset_disagreements<'a>(
    mapping: &'a super::HumanMapping,
    before: &Code,
    after: &Code,
    disagree: fn(TextLabel, TextLabel) -> bool,
) -> Result<Vec<(&'a str, ClosestExtended<'a>)>> {
    let (Ok(minimal), Ok(extended)) = (
        paintings_for_mode(mapping, RenderOptions::MINIMAL),
        paintings_for_mode(mapping, RenderOptions::EXTENDED),
    ) else {
        return Ok(Vec::new());
    };
    if minimal
        .iter()
        .all(|m| extended.iter().any(|f| std::ptr::eq(*m, *f)))
    {
        return Ok(Vec::new());
    }

    let mut found = Vec::new();
    for minimal in minimal {
        let minimal_labels = painted_labels(minimal, before, after)?;
        let mut closest: Option<ClosestExtended> = None;
        for extended in &extended {
            let extended_labels = painted_labels(extended, before, after)?;
            let mut count = 0usize;
            let mut first = String::new();
            let mut rows: [Vec<usize>; 2] = [Vec::new(), Vec::new()];
            let mut offsets: [Vec<usize>; 2] = [Vec::new(), Vec::new()];
            for (side, contents) in [(0usize, &before.contents), (1usize, &after.contents)] {
                for (offset, (left, right)) in minimal_labels[side]
                    .iter()
                    .zip(extended_labels[side].iter())
                    .enumerate()
                {
                    let (Some(left), Some(right)) = (left, right) else {
                        continue;
                    };
                    if !disagree(*left, *right) {
                        continue;
                    }
                    if count == 0 {
                        first = format!(
                            "the first reads {left:?} under '{}' and {right:?} under '{}'",
                            minimal.name, extended.name,
                        );
                    }
                    rows[side].push(row_of(contents, offset));
                    offsets[side].push(offset);
                    count += 1;
                }
            }
            if closest.as_ref().is_none_or(|best| count < best.count) {
                closest = Some(ClosestExtended {
                    count,
                    name: extended.name.as_str(),
                    rows,
                    offsets,
                    detail: first,
                });
            }
        }
        if let Some(closest) = closest
            && closest.count > 0
        {
            found.push((minimal.name.as_str(), closest));
        }
    }
    Ok(found)
}

/// A [`ClosestExtended`]'s offsets as the violation's sites, before then after.
fn closest_sites(closest: &ClosestExtended, before: &Code, after: &Code) -> Vec<ViolationSite> {
    [
        sites_from_offsets(0, &before.contents, &closest.offsets[0]),
        sites_from_offsets(1, &after.contents, &closest.offsets[1]),
    ]
    .concat()
}

// ─────────────────────────────────────────────────────────────────────────────────────────────
// Invariant 35: where the presets label a byte differently, Extended reads it as an Update
// ─────────────────────────────────────────────────────────────────────────────────────────────

/// **Invariant 35.** A byte `Minimal` paints `Update` is painted `Update` by `Extended` too, when
/// `Extended` paints it. Put the other way round: wherever the two presets give a byte different
/// labels, `Extended`'s label is `Update`.
///
/// The presets differ in how finely they split an edit, and `Extended` is the coarser one: it
/// paints a renamed word whole as one `Update` where `Minimal` marks only the characters that
/// changed, so `Minimal` may read part of `Extended`'s `Update` as `Insert`, `Delete` or `Move`
/// (`renderWrappedText` -> `renderWrappedTextBlock`: `Extended` updates the identifier, `Minimal`
/// inserts `Block`). The reverse - `Minimal` updating what `Extended` moves, inserts or deletes -
/// is `Minimal` reading coarser than `Extended`. Over every fixture with both presets when this was
/// written (1,081 painted by hand since August), each byte the two label differently is
/// `Extended` `Update`.
///
/// A byte only `Minimal` paints is invariant 2's, and `Move` against `Insert`/`Delete` is
/// invariant 8's; neither is reported here. Alternatives and a lone painting are treated as in 8.
fn extended_is_coarser_where_presets_differ(
    mapping: &super::HumanMapping,
    before: &Code,
    after: &Code,
) -> Result<Vec<GroundTruthViolation>> {
    fn finer_in_extended(minimal: TextLabel, extended: TextLabel) -> bool {
        minimal == TextLabel::Update && extended != TextLabel::Update
    }

    Ok(
        closest_preset_disagreements(mapping, before, after, finer_in_extended)?
            .into_iter()
            .map(|(minimal, closest)| {
                GroundTruthViolation::new(
                    35,
                    Some(minimal),
                    format!(
                        "{} byte(s) '{minimal}' paints Update are painted otherwise by '{}', on {} \
                         - {}. Extended reads an edit at least as whole as Minimal does, so where \
                         the two differ Extended's label is Update",
                        closest.count,
                        closest.name,
                        site_rows(&closest.rows),
                        closest.detail,
                    ),
                    closest_sites(&closest, before, after),
                )
            })
            .collect(),
    )
}

// ─────────────────────────────────────────────────────────────────────────────────────────────
// Invariant 7: two painted ranges never claim the same byte
// ─────────────────────────────────────────────────────────────────────────────────────────────

/// **Invariant 7.** No two ranges of one painting claim the same byte.
///
/// An overlap renders one way (`render_paint_side` takes the highest-ranked verdict) and scores
/// another (`label_bytes` takes the last entry). `human_solver` refuses new ones at the keystroke
/// (`overlapping_painted_range`); this checks what is on disk.
///
/// **Checked against the raw spans**, unlike every other rule: the projection is exactly what
/// hides a double claim. Line terminators are never painted, so ranges meeting at a line break do
/// not overlap. One violation per range that lands on an earlier range's ground, per side.
///
/// Each side is read on its own, which is what lets `human_changeset` run this per file.
pub(crate) fn painted_ranges_do_not_overlap(
    named: &NamedTextMapping,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let mut violations = Vec::new();
    for (side, contents) in [(0usize, &before.contents), (1usize, &after.contents)] {
        let bytes = contents.as_bytes();
        // Which entry claimed each byte, in list order - the order `label_bytes` resolves by.
        let mut claimed: Vec<Option<usize>> = vec![None; contents.len()];
        for (index, entry) in named.mapping.entries.iter().enumerate() {
            let spans = if side == 0 {
                &entry.before
            } else {
                &entry.after
            };
            for span in spans {
                let (Some(start), Some(end)) = (
                    super::byte_offset(contents, span.start_row, span.start_column),
                    super::byte_offset(contents, span.end_row, span.end_column),
                ) else {
                    continue;
                };
                let mut clash: Option<(usize, usize)> = None;
                for offset in start..end.min(contents.len()) {
                    if bytes[offset] == b'\n'
                        || (bytes[offset] == b'\r' && bytes.get(offset + 1) == Some(&b'\n'))
                    {
                        continue;
                    }
                    match claimed[offset] {
                        Some(owner) if clash.is_none() => clash = Some((owner, offset)),
                        _ => {}
                    }
                    claimed[offset] = Some(index);
                }
                if let Some((owner, offset)) = clash {
                    let row = contents[..offset].matches('\n').count();
                    violations.push(GroundTruthViolation::new(
                        7,
                        Some(&named.name),
                        format!(
                            "painting '{}' {} range {} claims byte {offset} (row {}) already \
                             claimed by range {owner} - an overlap renders by highest verdict and \
                             scores by list order, so it reads as one painting and grades as \
                             another",
                            named.name,
                            side_name(side),
                            index,
                            row + 1,
                        ),
                        // The whole offending range: shortening a range is the repair.
                        vec![ViolationSite {
                            side,
                            span: span_of_bytes(contents, start, end.min(contents.len())),
                        }],
                    ));
                }
            }
        }
    }
    violations
}

// ─────────────────────────────────────────────────────────────────────────────────────────────
// Invariant 9: the mapping and the painting agree on what survives
// ─────────────────────────────────────────────────────────────────────────────────────────────

/// **Invariant 9.** A byte the painting calls `Move` is not one the tree mapping leaves unmatched.
///
/// The two ground truths chunk one edit differently by design (see
/// [`super::text_mapping_disagreements`]), but a painted `Move` says the code survives and an
/// unmatched node says it has no counterpart; only one can hold.
///
/// **Only that direction**: the tree side's own `Move` labels come from `TextDiff::from`'s
/// column-shift heuristic, so a tree `Move` against a painted `Delete` measures the renderer, not
/// the humans. **And only where the mapping really leaves the byte unmatched**, per
/// [`unmatched_bytes`]: `TextDiff::from` also emits `Delete`/`Insert` for characters edited inside
/// a matched leaf (`rust-rust-lang-rust-update-comment`).
///
/// Every painting is checked, not the best one: each claims to be a correct rendering.
/// `paintings` is every painting's labels in `mapping.text_mappings` order, and `caches` the
/// mapping's [`rebuild_caches_for_mapping`], `None` without both trees - the driver's, so neither
/// is built twice.
fn mapping_and_painting_agree_on_what_survives(
    mapping: &super::HumanMapping,
    paintings: &[(&str, PaintedLabels)],
    caches: Option<&Caches>,
    before: &Code,
    after: &Code,
) -> Result<Vec<GroundTruthViolation>> {
    if mapping.text_mappings.is_empty() || mapping.entries.is_empty() {
        return Ok(Vec::new());
    }
    let Ok(ast_diff) = super::as_ast_diff_for_mapping(mapping, before, after) else {
        return Ok(Vec::new());
    };
    let (Some(before_tree), Some(after_tree), Some(caches)) =
        (before.ast.as_ref(), after.ast.as_ref(), caches)
    else {
        return Ok(Vec::new());
    };
    let node_cache = crate::diff::NodeCache::build(before, after);
    let text_diff = crate::diff::text::TextDiff::from(before, after, &ast_diff, &node_cache);
    let tree = [
        super::label_bytes_from_ranges(&before.contents, &text_diff.all(0)),
        super::label_bytes_from_ranges(&after.contents, &text_diff.all(1)),
    ];
    let unmatched = [
        unmatched_bytes(
            before_tree.root_node(),
            before.contents.len(),
            0,
            &mapping.groups,
            caches,
        ),
        unmatched_bytes(
            after_tree.root_node(),
            after.contents.len(),
            1,
            &mapping.groups,
            caches,
        ),
    ];

    let mut violations = Vec::new();
    for (name, painted) in paintings {
        violations.extend(move_against_unmatched(
            name, painted, &tree, &unmatched, before, after,
        ));
    }
    Ok(violations)
}

/// Per byte of one side, whether the **smallest node containing it** is one the tree mapping
/// leaves unmatched.
///
/// A node its multi-map group leaves free does not count: which member is left over is
/// [`representative_entries`](super::representative_entries)' choice, not the human's
/// (`java-defects4j-chart-9-timeseries`). Painted in preorder so a child overwrites its parent,
/// and whitespace between children keeps the parent's answer - what `descendant_for_byte_range`
/// would say per byte, in one walk.
///
/// Linear in the tree, not in bytes times depth: the walk carries down whether an ancestor is
/// removed with its children (what [`status_before`]'s `is_inherited_removed` climbs up for, per
/// node) and the parent's answer, and a node that agrees with its parent writes nothing, since the
/// parent already wrote that answer over the node's bytes. That relies on siblings not
/// overlapping, which tree-sitter guarantees.
fn unmatched_bytes(
    root: Node,
    len: usize,
    side: usize,
    groups: &[super::MultiMapGroup],
    caches: &Caches,
) -> Vec<bool> {
    let (matched, removed) = if side == 0 {
        (&caches.before_match, &caches.before_removed)
    } else {
        (&caches.after_match, &caches.after_removed)
    };
    let mut mask = vec![false; len];
    // (node, whether a strict ancestor is removed with its children, the parent's answer). The
    // root's "parent" answers `false`, as the mask starts.
    let mut stack = vec![(root, false, false)];
    while let Some((node, inherited, parent_unmatched)) = stack.pop() {
        let own = removed.get(&node.id()).copied();
        // `NodeStatus::Marked` from `status_before`/`status_after`: not matched, and removed
        // itself or under an ancestor removed with its children.
        let marked = !matched.contains_key(&node.id()) && (own.is_some() || inherited);
        let unmatched = marked && !group_leaves_status_open(node, side, groups, caches);
        if unmatched != parent_unmatched {
            let (start, end) = (node.start_byte().min(len), node.end_byte().min(len));
            mask[start..end].fill(unmatched);
        }
        let inherited = inherited || own == Some(true);
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            stack.push((child, inherited, unmatched));
        }
    }
    mask
}

/// [`mapping_and_painting_agree_on_what_survives`]' comparison over the built projections, split
/// out to test against label vectors. `unmatched` is [`unmatched_bytes`]' output per side.
fn move_against_unmatched(
    painting: &str,
    painted: &PaintedLabels,
    tree: &PaintedLabels,
    unmatched: &[Vec<bool>; 2],
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let mut violations = Vec::new();
    for (side, contents) in [(0usize, &before.contents), (1usize, &after.contents)] {
        let mut count = 0usize;
        let mut rows = Vec::new();
        let mut offsets = Vec::new();
        let mut labels: Vec<&'static str> = Vec::new();
        for (offset, (paint, from_tree)) in painted[side].iter().zip(tree[side].iter()).enumerate()
        {
            if *paint != Some(TextLabel::Move)
                || !matches!(from_tree, Some(TextLabel::Delete | TextLabel::Insert))
                // The renderer says these bytes went away; only the mapping can say whether that
                // is a node with no counterpart or a character edited out of one that has one.
                || !unmatched[side].get(offset).copied().unwrap_or(false)
                // Whitespace lives between tokens, where the tree has no node, so neither ground
                // truth really describes it: `unmatched_bytes` gives it the enclosing verdict while
                // an `Extended` painting takes indentation with its construct.
                || contents.as_bytes()[offset].is_ascii_whitespace()
            {
                continue;
            }
            let label = if *from_tree == Some(TextLabel::Delete) {
                "Delete"
            } else {
                "Insert"
            };
            if !labels.contains(&label) {
                labels.push(label);
            }
            rows.push(row_of(contents, offset));
            offsets.push(offset);
            count += 1;
        }
        if count > 0 {
            violations.push(GroundTruthViolation::new(
                9,
                Some(painting),
                format!(
                    "painting '{painting}' {} paints {count} byte(s) Move on {} that the tree \
                     mapping reads {} - a Move says the code survives and an unmatched node says \
                     it does not",
                    side_name(side),
                    row_list(&rows),
                    labels.join("/"),
                ),
                sites_from_offsets(side, contents, &offsets),
            ));
        }
    }
    violations
}

// ─────────────────────────────────────────────────────────────────────────────────────────────
// Invariant 3: a delimiter and its partner carry one verdict
// ─────────────────────────────────────────────────────────────────────────────────────────────

/// The delimiters this pairs, opener to the closers that may end it: every anonymous leaf in the
/// corpus whose kind *is* its own text. `kind == text` keeps a `)` inside a string or comment
/// out. `<` also takes `/>`; a `<` with no closer among its siblings (`a < b`) never pairs.
const DELIMITERS: &[(&str, &[&str])] = &[
    ("(", &[")"]),
    ("[", &["]"]),
    ("{", &["}"]),
    ("<", &[">", "/>"]),
    ("</", &[">"]),
    ("<?", &["?>"]),
];

fn closers_of(kind: &str) -> Option<&'static [&'static str]> {
    DELIMITERS
        .iter()
        .find(|(open, _)| *open == kind)
        .map(|(_, close)| *close)
}

fn is_closer(kind: &str) -> bool {
    DELIMITERS
        .iter()
        .any(|(_, closers)| closers.contains(&kind))
}

/// **Invariant 3.** A delimiter and its partner carry one status in the tree mapping: nobody
/// deletes a `(` and keeps its `)`. And in every painting, a painted delimiter's partner is
/// painted too: if a `(` is highlighted, its `)` is highlighted with it - a one-sided bracket is
/// not a convention any preset follows.
///
/// **The mapping** compares status (deleted, inserted, matched), not the derived move flag, which
/// is a numbering consequence. An `Unmarked` half makes no claim, so the pair is not counted.
///
/// **The paintings** compare painted-ness only, whatever the label: a `Move`d `(` with an
/// `Insert`ed `)` still says the pair changed, and only one side of it is marked.
///
/// Pairing is structural, within one parent's direct children: a stack pairs each closer with the
/// nearest unclosed opener that admits it, so nothing crosses a parent. A pair with a parse error
/// between its halves is skipped, since error recovery invents pairs no human saw.
///
/// A half its multi-map group leaves free is not a claim ([`group_leaves_status_open`]): the
/// question is whether *some* admissible pairing agrees, as `check_group_entry` asks of omnidiff.
/// Checked per pair, so two pairs jointly infeasible through one group's count go unreported -
/// a false negative, never a false positive.
///
/// `caches` is the mapping's [`rebuild_caches_for_mapping`], `None` without both trees.
fn delimiter_pairs_agree(
    mapping: &super::HumanMapping,
    paintings: &[(&str, PaintedLabels)],
    caches: Option<&Caches>,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let (Some(before_tree), Some(after_tree), Some(caches)) =
        (before.ast.as_ref(), after.ast.as_ref(), caches)
    else {
        return Vec::new();
    };

    let mut violations = Vec::new();
    for (side, code, root) in [
        (0usize, before, before_tree.root_node()),
        (1usize, after, after_tree.root_node()),
    ] {
        let errors = error_ranges(root);
        for (open, close) in delimiter_pairs(root, &code.contents) {
            let (from, to) = (open.end_byte(), close.start_byte());
            if errors.iter().any(|&(start, end)| start < to && end > from) {
                continue;
            }

            let (opened, closed) = (
                mark_of(open, side, &mapping.groups, caches),
                mark_of(close, side, &mapping.groups, caches),
            );
            if let (Some(opened), Some(closed)) = (opened, closed)
                && opened != closed
            {
                violations.push(GroundTruthViolation::new(
                    3,
                    None,
                    format!(
                        "mapping {} marks {:?} on row {} as {opened} but its matching {:?} on row \
                         {} as {closed}",
                        side_name(side),
                        open.kind(),
                        open.start_position().row + 1,
                        close.kind(),
                        close.start_position().row + 1,
                    ),
                    vec![
                        ViolationSite {
                            side,
                            span: span_of_node(open),
                        },
                        ViolationSite {
                            side,
                            span: span_of_node(close),
                        },
                    ],
                ));
            }

            // The painting half: one painted half of a pair, the other bare.
            for (painting, labels) in paintings {
                let painted = |node: Node| {
                    node.byte_range()
                        .any(|byte| labels[side].get(byte).is_some_and(Option::is_some))
                };
                if painted(open) != painted(close) {
                    violations.push(GroundTruthViolation::new(
                        3,
                        Some(painting),
                        format!(
                            "painting '{painting}' {} paints {:?} on row {} but not its matching \
                             {:?} on row {} - a painted delimiter's partner is painted too",
                            side_name(side),
                            open.kind(),
                            open.start_position().row + 1,
                            close.kind(),
                            close.start_position().row + 1,
                        ),
                        vec![
                            ViolationSite {
                                side,
                                span: span_of_node(open),
                            },
                            ViolationSite {
                                side,
                                span: span_of_node(close),
                            },
                        ],
                    ));
                }
            }
        }
    }
    violations
}

/// Byte ranges of every `ERROR`/`MISSING` node in `root`'s tree. A zero-width `MISSING` node is
/// widened to one byte, or it could never overlap the pairs invented around it.
pub(crate) fn error_ranges(root: Node) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.is_error() || node.is_missing() {
            ranges.push((
                node.start_byte(),
                node.end_byte().max(node.start_byte() + 1),
            ));
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            stack.push(child);
        }
    }
    ranges
}

/// Every (opener, closer) pair in `root`'s tree - see [`delimiter_pairs_agree`] for the rule.
pub(crate) fn delimiter_pairs<'tree>(
    root: Node<'tree>,
    contents: &str,
) -> Vec<(Node<'tree>, Node<'tree>)> {
    let mut pairs = Vec::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        let mut open: Vec<Node<'tree>> = Vec::new();
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            stack.push(child);
            let kind = child.kind();
            if child.child_count() != 0 || contents.get(child.byte_range()) != Some(kind) {
                continue;
            }
            if closers_of(kind).is_some() {
                open.push(child);
            } else if is_closer(kind)
                && let Some(at) = open
                    .iter()
                    .rposition(|node| closers_of(node.kind()).is_some_and(|c| c.contains(&kind)))
            {
                pairs.push((open.remove(at), child));
            }
        }
    }
    pairs
}

/// True when the pairings `node`'s [`MultiMapGroup`](super::MultiMapGroup) admits disagree about
/// whether *this* member is matched, so the mapping makes no claim here.
///
/// With N before and M after members, `min(N, M)` pairs match: every member of the shorter side is
/// always matched, and if the other side is empty none is. Strictly between, which member is left
/// over is not something the human wrote down. An
/// [`AllToAll`](super::GroupPairing::AllToAll) group leaves nothing open. Nothing propagates to
/// descendants: both halves of a delimiter pair share a parent, so one member holds both.
fn group_leaves_status_open(
    node: Node,
    side: usize,
    groups: &[super::MultiMapGroup],
    caches: &Caches,
) -> bool {
    let index = if side == 0 {
        caches.before_group.get(&node.id())
    } else {
        caches.after_group.get(&node.id())
    };
    let Some(group) = index.and_then(|index| groups.get(*index)) else {
        return false;
    };
    if group.pairing == super::GroupPairing::AllToAll {
        return false;
    }
    let (mine, theirs) = if side == 0 {
        (group.before_paths.len(), group.after_paths.len())
    } else {
        (group.after_paths.len(), group.before_paths.len())
    };
    let matched = mine.min(theirs);
    matched > 0 && matched < mine
}

/// What the tree mapping says happened to `node`, or `None` if it says nothing.
fn mark_of(
    node: Node,
    side: usize,
    groups: &[super::MultiMapGroup],
    caches: &Caches,
) -> Option<&'static str> {
    if group_leaves_status_open(node, side, groups, caches) {
        return None;
    }
    let status = if side == 0 {
        status_before(node, caches)
    } else {
        status_after(node, caches)
    };
    match status {
        NodeStatus::Unmarked => None,
        NodeStatus::Matched => Some("matched"),
        NodeStatus::Marked {
            kind: MarkKind::Deleted,
            ..
        } => Some("deleted"),
        NodeStatus::Marked {
            kind: MarkKind::Inserted,
            ..
        } => Some("inserted"),
    }
}

fn side_name(side: usize) -> &'static str {
    if side == 0 { "before" } else { "after" }
}

/// One side's sites as a sorted, deduplicated row list, capped at `MAX_LISTED_ROWS` with the
/// remainder counted.
fn row_list(rows: &[usize]) -> String {
    const MAX_LISTED_ROWS: usize = 10;
    let mut rows = rows.to_vec();
    rows.sort_unstable();
    rows.dedup();
    let shown = rows
        .iter()
        .take(MAX_LISTED_ROWS)
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    match rows.len().checked_sub(MAX_LISTED_ROWS) {
        None | Some(0) if rows.len() == 1 => format!("row {shown}"),
        None | Some(0) => format!("rows {shown}"),
        Some(rest) => format!("rows {shown} and {rest} more"),
    }
}

/// Both sides' sites as one row list, naming each side - `before rows 3, 4 and after row 7`. A
/// side with no sites is left out.
fn site_rows(rows: &[Vec<usize>; 2]) -> String {
    [0usize, 1]
        .into_iter()
        .filter(|&side| !rows[side].is_empty())
        .map(|side| format!("{} {}", side_name(side), row_list(&rows[side])))
        .collect::<Vec<_>>()
        .join(" and ")
}

// ─────────────────────────────────────────────────────────────────────────────────────────────
// Invariants 10-15: the tree mapping read at the leaf, against the painting and against itself
// ─────────────────────────────────────────────────────────────────────────────────────────────

/// What the tree mapping says about one leaf: the nearest entry on the path from it to the root,
/// its own or an ancestor's, since a mapping speaks about subtrees, not leaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LeafStatus<'tree> {
    /// Paired with a leaf that reads the same: the leaf's own `Identical` entry, or the leaf at
    /// the same offset under an `Identical` ancestor - well defined because such subtrees read
    /// token-for-token the same (invariant 14).
    Same(Node<'tree>),
    /// Paired by the leaf's own `Update` or `MatchButNotIdentical` entry.
    Paired(Node<'tree>),
    /// Deleted or inserted, by its own entry or under a `*WithChildren` ancestor.
    Removed,
    /// Under an `Update`/`MatchButNotIdentical` ancestor, or a childless `Delete`/`Insert`, with no
    /// entry of its own, or in a group member the group could leave over: the mapping has not said.
    Undecided,
}

/// The two trees indexed for the leaf-level invariants, built once per fixture.
pub(crate) struct TreeContext<'tree> {
    caches: Caches,
    /// The mapping's multi-map groups: a leaf whose group could leave it over is `Undecided`.
    groups: Vec<super::MultiMapGroup>,
    /// Node id to node, per side - how a partner id from [`Caches`] becomes a node again.
    ids: [std::collections::HashMap<usize, Node<'tree>>; 2],
    /// Every leaf per side, in source order.
    pub(crate) leaves: [Vec<Node<'tree>>; 2],
}

impl<'tree> TreeContext<'tree> {
    pub(crate) fn build(
        mapping: &super::HumanMapping,
        before_root: Node<'tree>,
        after_root: Node<'tree>,
    ) -> Self {
        let caches = rebuild_caches_for_mapping(mapping, before_root, after_root);
        let (before_ids, before_leaves) = index_tree(before_root);
        let (after_ids, after_leaves) = index_tree(after_root);
        Self {
            caches,
            groups: mapping.groups.clone(),
            ids: [before_ids, after_ids],
            leaves: [before_leaves, after_leaves],
        }
    }

    pub(crate) fn status(&self, leaf: Node<'tree>, side: usize) -> LeafStatus<'tree> {
        if group_leaves_status_open(leaf, side, &self.groups, &self.caches) {
            return LeafStatus::Undecided;
        }
        let (matches, operations, removed) = if side == 0 {
            (
                &self.caches.before_match,
                &self.caches.before_operation,
                &self.caches.before_removed,
            )
        } else {
            (
                &self.caches.after_match,
                &self.caches.after_operation,
                &self.caches.after_removed,
            )
        };
        let mut current = leaf;
        loop {
            if let Some(&partner) = matches.get(&current.id()) {
                let identical = operations.get(&current.id()).copied()
                    == Some(super::HumanOperation::Identical);
                let Some(partner) = self.ids[1 - side].get(&partner).copied() else {
                    return LeafStatus::Undecided;
                };
                if current.id() == leaf.id() {
                    return if identical {
                        LeafStatus::Same(partner)
                    } else {
                        LeafStatus::Paired(partner)
                    };
                }
                if !identical {
                    return LeafStatus::Undecided;
                }
                // The leaf at the same offset in the partner subtree.
                let start = partner.start_byte() + (leaf.start_byte() - current.start_byte());
                let end = start + (leaf.end_byte() - leaf.start_byte());
                return match partner.descendant_for_byte_range(start, end) {
                    Some(twin)
                        if twin.start_byte() == start
                            && twin.end_byte() == end
                            && twin.kind() == leaf.kind() =>
                    {
                        LeafStatus::Same(twin)
                    }
                    _ => LeafStatus::Undecided,
                };
            }
            if let Some(&with_children) = removed.get(&current.id()) {
                return if group_leaves_status_open(current, side, &self.groups, &self.caches) {
                    // The group could equally have left another member over.
                    LeafStatus::Undecided
                } else if current.id() == leaf.id() || with_children {
                    LeafStatus::Removed
                } else {
                    LeafStatus::Undecided
                };
            }
            match current.parent() {
                Some(parent) => current = parent,
                None => return LeafStatus::Undecided,
            }
        }
    }

    /// Whether the mapping deletes or inserts `node`: by an entry of its own, childless or not, or
    /// under a `*WithChildren` ancestor - and no multi-map group could have left it over instead.
    pub(crate) fn removed(&self, node: Node<'tree>, side: usize) -> bool {
        let (matches, removed) = if side == 0 {
            (&self.caches.before_match, &self.caches.before_removed)
        } else {
            (&self.caches.after_match, &self.caches.after_removed)
        };
        let mut current = node;
        loop {
            if matches.contains_key(&current.id()) {
                return false;
            }
            if let Some(&with_children) = removed.get(&current.id()) {
                return (current.id() == node.id() || with_children)
                    && !group_leaves_status_open(current, side, &self.groups, &self.caches);
            }
            match current.parent() {
                Some(parent) => current = parent,
                None => return false,
            }
        }
    }

    /// The index into [`TreeContext::groups`] of the multi-map group `node` is a member of, if any.
    pub(crate) fn group_of(&self, node: Node<'tree>, side: usize) -> Option<usize> {
        let groups = if side == 0 {
            &self.caches.before_group
        } else {
            &self.caches.after_group
        };
        groups.get(&node.id()).copied()
    }

    /// Whether `node` is a member of one of the mapping's multi-map groups.
    pub(crate) fn in_group(&self, node: Node<'tree>, side: usize) -> bool {
        self.group_of(node, side).is_some()
    }

    /// Every node of group `index` on `side`, in source order.
    pub(crate) fn group_members(&self, index: usize, side: usize) -> Vec<Node<'tree>> {
        let groups = if side == 0 {
            &self.caches.before_group
        } else {
            &self.caches.after_group
        };
        let mut members: Vec<Node<'tree>> = self.ids[side]
            .values()
            .filter(|node| groups.get(&node.id()) == Some(&index))
            .copied()
            .collect();
        members.sort_by_key(|member| member.start_byte());
        members
    }

    /// Every node `node` may correspond to on the other side: its one partner, or, for a member of
    /// a multi-map group, every member of that group on the other side.
    pub(crate) fn partners(&self, node: Node<'tree>, side: usize) -> Vec<Node<'tree>> {
        let (mine, theirs) = if side == 0 {
            (&self.caches.before_group, &self.caches.after_group)
        } else {
            (&self.caches.after_group, &self.caches.before_group)
        };
        if let Some(&group) = mine.get(&node.id()) {
            let mut members: Vec<Node<'tree>> = theirs
                .iter()
                .filter(|&(_, &index)| index == group)
                .filter_map(|(id, _)| self.ids[1 - side].get(id).copied())
                .collect();
            members.sort_by_key(|member| member.start_byte());
            return members;
        }
        self.partner(node, side).into_iter().collect()
    }

    /// The node `node` is matched with on the other side, or `None` when the mapping pairs it with
    /// nothing.
    pub(crate) fn partner(&self, node: Node<'tree>, side: usize) -> Option<Node<'tree>> {
        let matches = if side == 0 {
            &self.caches.before_match
        } else {
            &self.caches.after_match
        };
        matches
            .get(&node.id())
            .and_then(|id| self.ids[1 - side].get(id))
            .copied()
    }
}

fn index_tree<'tree>(
    root: Node<'tree>,
) -> (
    std::collections::HashMap<usize, Node<'tree>>,
    Vec<Node<'tree>>,
) {
    let mut ids = std::collections::HashMap::new();
    let mut leaves = Vec::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        ids.insert(node.id(), node);
        if node.child_count() == 0 {
            leaves.push(node);
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            stack.push(child);
        }
    }
    leaves.sort_by_key(|node| node.start_byte());
    (ids, leaves)
}

/// A leaf with something visible in it. Zero-width and whitespace-only leaves (Python's `indent`
/// and `newline`, and the like) carry nothing a painting could colour.
pub(crate) fn is_visible_leaf(leaf: Node, contents: &str) -> bool {
    contents
        .get(leaf.byte_range())
        .is_some_and(|text| !text.trim().is_empty())
}

/// A leaf whose text is not its own kind name: identifiers, literals, comments, string contents.
/// Punctuation is excluded where a rule says so, since which of two `}` survives is each ground
/// truth's own choice.
fn is_named_leaf(leaf: Node, contents: &str) -> bool {
    contents.get(leaf.byte_range()) != Some(leaf.kind())
}

/// The painting's verdict over a whole byte range: `Some(None)` unpainted, `Some(Some(label))`
/// one label over every byte, `None` a mixture.
fn whole_range_label(
    labels: &[Option<TextLabel>],
    range: std::ops::Range<usize>,
) -> Option<Option<TextLabel>> {
    let slice = labels.get(range)?;
    let first = *slice.first()?;
    slice.iter().all(|label| *label == first).then_some(first)
}

/// The painting's verdict over a whole leaf, via [`whole_range_label`].
fn whole_leaf_label(labels: &[Option<TextLabel>], leaf: Node) -> Option<Option<TextLabel>> {
    whole_range_label(labels, leaf.byte_range())
}

/// The byte span `members` cover when they form one sequence: all children of a single parent,
/// sitting in consecutive positions (a lone member is a sequence of one). `None` when they are
/// scattered - under different parents, or with other children between them.
fn sequence_span(members: &[Node]) -> Option<std::ops::Range<usize>> {
    let mut members = members.to_vec();
    members.sort_by_key(|node| node.start_byte());
    let (first, last) = (members.first()?, members.last()?);
    let parent = first.parent()?;
    if !members
        .iter()
        .all(|member| member.parent().is_some_and(|p| p.id() == parent.id()))
    {
        return None;
    }
    let mut cursor = parent.walk();
    let mut positions: Vec<usize> = parent
        .children(&mut cursor)
        .enumerate()
        .filter(|(_, child)| members.iter().any(|member| member.id() == child.id()))
        .map(|(position, _)| position)
        .collect();
    if positions.len() != members.len() {
        return None;
    }
    positions.sort_unstable();
    if positions.windows(2).any(|pair| pair[1] != pair[0] + 1) {
        return None;
    }
    Some(first.start_byte()..last.end_byte())
}

fn leaf_text(leaf: Node, contents: &str) -> String {
    contents[leaf.byte_range()].chars().take(40).collect()
}

fn row_of(contents: &str, byte: usize) -> usize {
    contents[..byte].matches('\n').count() + 1
}

/// The text with all whitespace removed: a reformatting is not an edit to a token.
fn without_whitespace(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Invariant 10: a leaf the mapping pairs with a byte-identical leaf is never painted `Delete`
/// while that partner is painted `Insert`.
///
/// The mirror of invariant 9, asked of the tree's pairs. `Identical` says one text; `Delete` and
/// `Insert` say it left and something new arrived. A line painted whole leaves the mapper's
/// tokens under `Update` ancestors, which [`LeafStatus::Undecided`] skips.
pub(crate) fn paired_leaves_are_not_deleted_and_inserted(
    painting: &str,
    painted: &PaintedLabels,
    context: &TreeContext,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    leaf_pairs_painted_deleted_and_inserted(10, painting, painted, context, before, after)
}

/// Invariant 27: a leaf the mapping pairs with a leaf that reads differently is never painted
/// `Delete` while that partner is painted `Insert`.
///
/// Invariant 10 for an edit: `Update` says this token became that one, where `Delete` and
/// `Insert` say it left and an unrelated one arrived. `color="inherit"` -> `sx={{ color:
/// 'inherit' }}` pairs the attribute's `=` with the object's `:`, so painting the `=` deleted and
/// the `:` inserted contradicts it (`tsx-mui-material-ui-move-colour-to-a-new-attribute`). One of
/// the two is wrong: the mapping should delete and insert them too, or the painting mark them as
/// one edit.
pub(crate) fn updated_leaves_are_not_deleted_and_inserted(
    painting: &str,
    painted: &PaintedLabels,
    context: &TreeContext,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    leaf_pairs_painted_deleted_and_inserted(27, painting, painted, context, before, after)
}

/// Invariants 10 (`Same` pairs) and 27 (`Paired` ones): the leaf pairs painted wholly `Delete` on
/// the before side and wholly `Insert` on the after side, as one violation.
fn leaf_pairs_painted_deleted_and_inserted(
    invariant: u8,
    painting: &str,
    painted: &PaintedLabels,
    context: &TreeContext,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let mut count = 0usize;
    let mut first = String::new();
    let mut rows: [Vec<usize>; 2] = [Vec::new(), Vec::new()];
    let mut sites = Vec::new();
    for leaf in &context.leaves[0] {
        if !is_visible_leaf(*leaf, &before.contents) {
            continue;
        }
        let partner = match (invariant, context.status(*leaf, 0)) {
            (10, LeafStatus::Same(partner)) | (27, LeafStatus::Paired(partner)) => partner,
            _ => continue,
        };
        if whole_leaf_label(&painted[0], *leaf) != Some(Some(TextLabel::Delete))
            || whole_leaf_label(&painted[1], partner) != Some(Some(TextLabel::Insert))
        {
            continue;
        }
        if count == 0 {
            first = leaf_text(*leaf, &before.contents);
        }
        rows[0].push(row_of(&before.contents, leaf.start_byte()));
        rows[1].push(row_of(&after.contents, partner.start_byte()));
        if sites.len() < MAX_SITES {
            sites.push(ViolationSite {
                side: 0,
                span: span_of_node(*leaf),
            });
            sites.push(ViolationSite {
                side: 1,
                span: span_of_node(partner),
            });
        }
        count += 1;
    }
    if count == 0 {
        return Vec::new();
    }
    let mapping_says = if invariant == 10 {
        "calls the same text"
    } else {
        "pairs as one edit"
    };
    vec![GroundTruthViolation::new(
        invariant,
        Some(painting),
        format!(
            "painting '{painting}' paints {count} leaf pair(s) gone on one side and new on the \
             other that the tree mapping {mapping_says}, on {} - the first is `{first}`",
            site_rows(&rows),
        ),
        sites,
    )]
}

/// Invariant 11: a named leaf the mapping deletes or inserts has at least one painted byte.
///
/// Unpainted text claims "unchanged, and in place". Named leaves only ([`is_named_leaf`]): a
/// deleted `}` whose partner the painter kept instead is the ordinary brace-identity difference.
pub(crate) fn removed_leaves_are_painted(
    painting: &str,
    painted: &PaintedLabels,
    context: &TreeContext,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let mut violations = Vec::new();
    for (side, code) in [(0usize, before), (1usize, after)] {
        let mut count = 0usize;
        let mut first = String::new();
        let mut rows = Vec::new();
        let mut sites = Vec::new();
        for leaf in &context.leaves[side] {
            if !is_visible_leaf(*leaf, &code.contents) || !is_named_leaf(*leaf, &code.contents) {
                continue;
            }
            if context.status(*leaf, side) != LeafStatus::Removed
                || whole_leaf_label(&painted[side], *leaf) != Some(None)
            {
                continue;
            }
            if count == 0 {
                first = format!("{:?} `{}`", leaf.kind(), leaf_text(*leaf, &code.contents));
            }
            rows.push(row_of(&code.contents, leaf.start_byte()));
            if sites.len() < MAX_SITES {
                sites.push(ViolationSite {
                    side,
                    span: span_of_node(*leaf),
                });
            }
            count += 1;
        }
        if count > 0 {
            violations.push(GroundTruthViolation::new(
                11,
                Some(painting),
                format!(
                    "painting '{painting}' {} leaves {count} removed leaf/leaves unpainted on {}, \
                     the first {first} - unpainted text is unchanged and in place, and the tree \
                     mapping says this is gone",
                    side_name(side),
                    row_list(&rows),
                ),
                sites,
            ));
        }
    }
    violations
}

/// Invariant 12: a leaf the mapping pairs with a leaf that reads differently is painted on at
/// least one side.
///
/// *At least one side*: `Minimal` paints a rename's deleted prefix and nothing on the after side,
/// which is exact. Whitespace-only differences are exempt, as in invariant 14.
///
/// A leaf that is a member of a multi-node group (more than one node on either side) is judged
/// with its whole group, not alone. When the group's members on each side form one sequence -
/// children of a single parent in consecutive positions, via [`sequence_span`] - the edit is the
/// sequence's: the two sequences' texts are compared, and the invariant asks only whether the
/// whole spans are unpainted. The quoted `"^[.0-9]+$"`'s `string_content` and `$` becoming the one
/// `regex` `^[.0-9]+$` (shellscript-scikit-learn-scikit-learn-string-to-regex) reads the same
/// sequence against sequence, so nothing is edited and nothing need be painted. When the members
/// do not form sequences, the group says the nodes changed but not what they changed as, and the
/// rule stays silent about them.
pub(crate) fn edited_leaves_are_painted(
    painting: &str,
    painted: &PaintedLabels,
    context: &TreeContext,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let mut count = 0usize;
    let mut first = String::new();
    let mut rows: [Vec<usize>; 2] = [Vec::new(), Vec::new()];
    let mut sites = Vec::new();
    // Multi-node groups already judged as one sequence, by group index.
    let mut judged_groups = std::collections::HashSet::new();
    for leaf in &context.leaves[0] {
        if !is_visible_leaf(*leaf, &before.contents) {
            continue;
        }
        let LeafStatus::Paired(partner) = context.status(*leaf, 0) else {
            continue;
        };
        if let Some(index) = context.group_of(*leaf, 0)
            && context
                .groups
                .get(index)
                .is_some_and(|group| group.before_paths.len() != 1 || group.after_paths.len() != 1)
        {
            // N nodes becoming M nodes is one edit of the sequences they form, not N leaf edits.
            if !judged_groups.insert(index) {
                continue;
            }
            let members = [
                context.group_members(index, 0),
                context.group_members(index, 1),
            ];
            let (Some(before_span), Some(after_span)) =
                (sequence_span(&members[0]), sequence_span(&members[1]))
            else {
                continue;
            };
            if without_whitespace(&before.contents[before_span.clone()])
                == without_whitespace(&after.contents[after_span.clone()])
            {
                continue;
            }
            if whole_range_label(&painted[0], before_span.clone()) != Some(None)
                || whole_range_label(&painted[1], after_span.clone()) != Some(None)
            {
                continue;
            }
            if count == 0 {
                first = format!(
                    "`{}` becoming `{}`",
                    &before.contents[before_span.clone()],
                    &after.contents[after_span.clone()],
                );
            }
            rows[0].push(row_of(&before.contents, before_span.start));
            rows[1].push(row_of(&after.contents, after_span.start));
            if sites.len() < MAX_SITES {
                sites.push(ViolationSite {
                    side: 0,
                    span: span_of_bytes(&before.contents, before_span.start, before_span.end),
                });
                sites.push(ViolationSite {
                    side: 1,
                    span: span_of_bytes(&after.contents, after_span.start, after_span.end),
                });
            }
            count += 1;
            continue;
        }
        if without_whitespace(&before.contents[leaf.byte_range()])
            == without_whitespace(&after.contents[partner.byte_range()])
        {
            continue;
        }
        if whole_leaf_label(&painted[0], *leaf) != Some(None)
            || whole_leaf_label(&painted[1], partner) != Some(None)
        {
            continue;
        }
        if count == 0 {
            first = format!(
                "`{}` becoming `{}`",
                leaf_text(*leaf, &before.contents),
                leaf_text(partner, &after.contents),
            );
        }
        rows[0].push(row_of(&before.contents, leaf.start_byte()));
        rows[1].push(row_of(&after.contents, partner.start_byte()));
        if sites.len() < MAX_SITES {
            sites.push(ViolationSite {
                side: 0,
                span: span_of_node(*leaf),
            });
            sites.push(ViolationSite {
                side: 1,
                span: span_of_node(partner),
            });
        }
        count += 1;
    }
    if count == 0 {
        return Vec::new();
    }
    vec![GroundTruthViolation::new(
        12,
        Some(painting),
        format!(
            "painting '{painting}' paints nothing on either side of {count} edited leaf/leaves, \
             on {} - the first is {first}; the tree mapping says the text changed",
            site_rows(&rows),
        ),
        sites,
    )]
}

/// Invariant 13: a painting that records an edit belongs to a mapping that records one too.
///
/// An all-`Identical` mapping with balanced groups says nothing changed, and grades omnidiff
/// against nothing. A painting with a visible `Delete`/`Insert`, or a `Match` differing beyond
/// whitespace, says otherwise. Whitespace is exempt: it lives between nodes, where the tree cannot
/// record it.
fn painting_implies_mapping_edits(
    mapping: &super::HumanMapping,
    named: &NamedTextMapping,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    if mapping.entries.is_empty()
        || mapping
            .entries
            .iter()
            .any(|entry| entry.operation != super::HumanOperation::Identical)
        || mapping
            .groups
            .iter()
            .any(|group| group.before_paths.len() != group.after_paths.len())
    {
        return Vec::new();
    }
    let side_text = |contents: &str, spans: &[HumanTextSpan]| -> String {
        spans
            .iter()
            .filter_map(|span| super::span_text(contents, *span))
            .map(without_whitespace)
            .collect()
    };
    let mut edits = 0usize;
    let mut rows: [Vec<usize>; 2] = [Vec::new(), Vec::new()];
    let mut sites = Vec::new();
    for entry in &named.mapping.entries {
        let before_text = side_text(&before.contents, &entry.before);
        let after_text = side_text(&after.contents, &entry.after);
        let is_edit = match entry.operation {
            super::HumanTextOperation::Match => before_text != after_text,
            super::HumanTextOperation::Delete => !before_text.is_empty(),
            super::HumanTextOperation::Insert => !after_text.is_empty(),
        };
        if !is_edit {
            continue;
        }
        edits += 1;
        for (side, spans) in [(0usize, &entry.before), (1usize, &entry.after)] {
            rows[side].extend(spans.iter().map(|span| span.start_row + 1));
            sites.extend(
                spans
                    .iter()
                    .take(MAX_SITES.saturating_sub(sites.len()))
                    .map(|span| ViolationSite { side, span: *span }),
            );
        }
    }
    if edits == 0 {
        return Vec::new();
    }
    vec![GroundTruthViolation::new(
        13,
        Some(&named.name),
        format!(
            "painting '{}' records {edits} edit(s) to visible text on {} but every entry of the \
             tree mapping is Identical - one of the two records has not been finished",
            named.name,
            site_rows(&rows),
        ),
        sites,
    )]
}

/// The visible tokens under `node`, in source order, as (kind, text).
fn tokens_of(node: Node, contents: &str) -> Vec<(&'static str, String)> {
    let mut tokens = Vec::new();
    let mut stack = vec![node];
    while let Some(current) = stack.pop() {
        if current.child_count() == 0 {
            if is_visible_leaf(current, contents) {
                tokens.push((current.kind(), contents[current.byte_range()].to_string()));
            }
        } else {
            let mut cursor = current.walk();
            let children: Vec<Node> = current.children(&mut cursor).collect();
            stack.extend(children.into_iter().rev());
        }
    }
    tokens
}

/// Invariant 14: an `Identical` entry's two subtrees carry the same tokens. Tokens, not text,
/// since a reformatting is not an edit. The leaf-level rules rely on it to find a leaf's twin.
fn identical_entries_are_token_identical(
    context: &TreeContext,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let mut violations = Vec::new();
    let mut pairs: Vec<(usize, usize)> = context
        .caches
        .before_match
        .iter()
        .filter(|(b, _)| {
            context.caches.before_operation.get(*b).copied()
                == Some(super::HumanOperation::Identical)
        })
        .map(|(b, a)| (*b, *a))
        .collect();
    pairs.sort_by_key(|(b, _)| context.ids[0].get(b).map(|n| n.start_byte()));
    for (b, a) in pairs {
        let (Some(before_node), Some(after_node)) =
            (context.ids[0].get(&b), context.ids[1].get(&a))
        else {
            continue;
        };
        let before_tokens = tokens_of(*before_node, &before.contents);
        let after_tokens = tokens_of(*after_node, &after.contents);
        if before_tokens == after_tokens {
            continue;
        }
        let difference = before_tokens
            .iter()
            .zip(after_tokens.iter())
            .find(|(x, y)| x != y)
            .map(|(x, y)| format!("`{}` against `{}`", x.1, y.1))
            .unwrap_or_else(|| {
                format!(
                    "{} token(s) against {}",
                    before_tokens.len(),
                    after_tokens.len()
                )
            });
        violations.push(GroundTruthViolation::new(
            14,
            None,
            format!(
                "mapping calls {:?} on before row {} Identical to {:?} on after row {}, but their \
                 tokens differ: {difference}",
                before_node.kind(),
                row_of(&before.contents, before_node.start_byte()),
                after_node.kind(),
                row_of(&after.contents, after_node.start_byte()),
            ),
            vec![
                ViolationSite {
                    side: 0,
                    span: span_of_node(*before_node),
                },
                ViolationSite {
                    side: 1,
                    span: span_of_node(*after_node),
                },
            ],
        ));
    }
    violations
}

/// Which field of `parent` holds `node`, or `None` when the grammar gives it no field.
pub(crate) fn field_of<'tree>(parent: Node<'tree>, node: Node<'tree>) -> Option<String> {
    let mut cursor = parent.walk();
    let children: Vec<Node<'tree>> = parent.children(&mut cursor).collect();
    children
        .iter()
        .position(|child| child.id() == node.id())
        .and_then(|i| parent.field_name_for_child(i as u32))
        .map(str::to_string)
}

/// How many of `parent`'s children carry `field`. More than one makes it a list, and a position
/// in a list is not an identity.
pub(crate) fn field_arity(parent: Node, field: &str) -> usize {
    let mut cursor = parent.walk();
    let count = parent.children(&mut cursor).count();
    (0..count)
        .filter(|i| parent.field_name_for_child(*i as u32) == Some(field))
        .count()
}

/// The after-side node that occupies the same unambiguous position as `before_leaf`, or `None`.
///
/// * **By name** - a *named* field holding exactly one child on both sides.
/// * **By elimination** - equal child counts with every *other* position paired. Needed because
///   some grammars name no fields where position is obvious (tree-sitter-java's `argument_list`).
pub(crate) fn pinned_counterpart<'tree>(
    context: &TreeContext<'tree>,
    before_leaf: Node<'tree>,
    before_parent: Node<'tree>,
    after_parent: Node<'tree>,
) -> Option<Node<'tree>> {
    if let Some(field) = field_of(before_parent, before_leaf)
        && field_arity(before_parent, &field) == 1
        && field_arity(after_parent, &field) == 1
        && let Some(after_leaf) = after_parent.child_by_field_name(field.as_str())
    {
        return Some(after_leaf);
    }

    let mut before_cursor = before_parent.walk();
    let before_children: Vec<Node<'tree>> = before_parent.children(&mut before_cursor).collect();
    let mut after_cursor = after_parent.walk();
    let after_children: Vec<Node<'tree>> = after_parent.children(&mut after_cursor).collect();
    if before_children.len() != after_children.len() {
        return None;
    }
    let index = before_children
        .iter()
        .position(|child| child.id() == before_leaf.id())?;
    // Every other position paired, in order. One unpaired position is pinned; two are a guess.
    for (i, (b, a)) in before_children
        .iter()
        .zip(after_children.iter())
        .enumerate()
    {
        if i == index {
            continue;
        }
        if context.caches.before_match.get(&b.id()) != Some(&a.id()) {
            return None;
        }
    }
    Some(after_children[index])
}

/// The token a node reads as: the node itself when it is a leaf, or its only child when that is
/// an unnamed leaf spanning all of it, as in the C grammar's `null` around `NULL` or `nullptr`.
/// `None` for anything larger - a Rust `line_comment` whose only child is its `//` reads as more
/// than that token.
pub(crate) fn lexeme_token(node: Node) -> Option<Node> {
    match node.child_count() {
        0 => Some(node),
        1 => node.child(0).filter(|child| {
            !child.is_named() && child.child_count() == 0 && child.byte_range() == node.byte_range()
        }),
        _ => None,
    }
}

/// A node that is nothing but one unnamed token ([`lexeme_token`]): C's `null`, not `NULL`.
fn wraps_one_token(node: Node) -> bool {
    lexeme_token(node).is_some_and(|token| token.id() != node.id())
}

/// Every position a matched pair pins ([`pinned_counterpart`]) whose occupant reads as one token
/// ([`lexeme_token`]) and is deleted on the before side while the after side's is inserted, as
/// `(before, after)` occupants. An occupant is the token itself, or the node wrapping it when that
/// node is unmatched too; a wrapper the mapping pairs puts its token in its own pinned position.
/// Visible tokens only.
pub(crate) fn pinned_removed_lexemes<'tree>(
    context: &TreeContext<'tree>,
    before: &Code,
    after: &Code,
) -> Vec<(Node<'tree>, Node<'tree>)> {
    let mut found = Vec::new();
    for &token in &context.leaves[0] {
        if !is_visible_leaf(token, &before.contents)
            || context.status(token, 0) != LeafStatus::Removed
        {
            continue;
        }
        let mut occupants = vec![token];
        if let Some(wrapper) = token.parent()
            && lexeme_token(wrapper).is_some_and(|inner| inner.id() == token.id())
            && context.partner(wrapper, 0).is_none()
        {
            occupants.push(wrapper);
        }
        for occupant in occupants {
            let Some(parent) = occupant.parent() else {
                continue;
            };
            let Some(after_parent) = context.partner(parent, 0) else {
                continue;
            };
            let Some(after_occupant) = pinned_counterpart(context, occupant, parent, after_parent)
            else {
                continue;
            };
            let Some(after_token) = lexeme_token(after_occupant) else {
                continue;
            };
            if after_occupant.id() != after_token.id()
                && context.partner(after_occupant, 1).is_some()
            {
                continue;
            }
            if !is_visible_leaf(after_token, &after.contents)
                || context.status(after_token, 1) != LeafStatus::Removed
            {
                continue;
            }
            found.push((occupant, after_occupant));
        }
    }
    found
}

/// Invariant 18: an unambiguous position of a matched pair holds a matched pair, never a
/// delete beside an insert: the parent match already says the role persists.
///
/// Each condition prevents a real false positive: nodes that *read as one token*
/// ([`lexeme_token`]: a leaf, or a node around one unnamed token spanning all of it - an empty
/// container has no named children either, but `()` is two tokens), a *named* field (two adjacent
/// comments share no role), and arity *one* (a removed flag beside an added subcommand in one
/// argument list is not a pair). `LeafStatus::Undecided` is not a violation.
///
/// Wrappers count: C's `nullptr` is a `null` node around the token, so a leaf-only test would miss
/// `0` -> `nullptr`, and Java's `?` (a `wildcard`). Two wrappers against each
/// other are not this rule's: see invariant 20.
fn single_valued_fields_hold_a_pair(
    context: &TreeContext,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let mut violations = Vec::new();
    for (before_leaf, after_leaf) in pinned_removed_lexemes(context, before, after) {
        if !before_leaf.is_named() || !after_leaf.is_named() {
            continue;
        }
        // Two wrappers are left out: of one kind they are invariant 20's, and of two kinds they are
        // two roles, not one element (`static` -> `const`, see `wrapped_tokens_are_paired`).
        if wraps_one_token(before_leaf) && wraps_one_token(after_leaf) {
            continue;
        }
        let Some(before_parent) = before_leaf.parent() else {
            continue;
        };
        // Cross-kind pairs only: `Update` requires equal kinds, so a cross-kind pair has no
        // schema representation, while a same-kind delete+insert is a decision the author was
        // entitled to make.
        if before_leaf.kind() == after_leaf.kind() {
            continue;
        }
        violations.push(GroundTruthViolation::new(
            18,
            None,
            format!(
                "{} holds {} `{}` on before row {} and {} `{}` on after row {}, but the mapping \
                 deletes one and inserts the other - the parents are matched and nothing else can \
                 occupy that position, so the two are the same element",
                field_of(before_parent, before_leaf).map_or_else(
                    || before_parent.kind().to_string(),
                    |field| format!("{}.{field}", before_parent.kind()),
                ),
                before_leaf.kind(),
                before_leaf
                    .utf8_text(before.contents.as_bytes())
                    .unwrap_or("<unreadable>"),
                row_of(&before.contents, before_leaf.start_byte()),
                after_leaf.kind(),
                after_leaf
                    .utf8_text(after.contents.as_bytes())
                    .unwrap_or("<unreadable>"),
                row_of(&after.contents, after_leaf.start_byte()),
            ),
            vec![
                ViolationSite {
                    side: 0,
                    span: span_of_node(before_leaf),
                },
                ViolationSite {
                    side: 1,
                    span: span_of_node(after_leaf),
                },
            ],
        ));
    }
    violations
}

/// Invariant 20: a node that is nothing but one unnamed token, in a position a matched pair pins
/// ([`pinned_counterpart`]), is paired. The mapping can break that two ways, both reported:
///
/// * **The node is matched and its token deleted and inserted.** Matching `null` with `null`
///   already says the element persists, and the token is all of it.
/// * **The node is deleted and inserted whole.** Its parents are matched and nothing else can
///   occupy the position, so `NULL` -> `nullptr` is one element changing its text.
///
/// Unlike invariant 18 this holds for equal kinds too: `null` against `null` is the case it exists
/// for. What makes a same-kind delete+insert a judgment there (a renamed field of `a.b`) is a name
/// the author may call unrelated; a node that is only a keyword-like token has no identity beside
/// its position. Nodes of that shape: C/C++ `null`, Rust `boolean_literal`, C++
/// `access_specifier`. A leaf against a wrapped token (`0` -> `nullptr`) is invariant 18's.
///
/// **Same kind only.** Two wrappers of different kinds are two different roles, not one element:
/// `static auto width{...}` -> `const auto w = ...` removes a storage class and adds a type
/// qualifier in the one position of a declaration's specifiers that elimination pins
/// (`cpp-microsoft-terminal-funny-code-comment`). Neither this rule nor 18 checks that pair.
fn wrapped_tokens_are_paired(
    context: &TreeContext,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let mut violations = Vec::new();
    for (before_node, after_node) in pinned_removed_lexemes(context, before, after) {
        let whole = wraps_one_token(before_node) && wraps_one_token(after_node);
        let token_of_matched = |token: Node| {
            !token.is_named()
                && token.parent().is_some_and(|parent| {
                    lexeme_token(parent).is_some_and(|t| t.id() == token.id())
                })
        };
        let inside = token_of_matched(before_node) && token_of_matched(after_node);
        if !whole && !inside {
            continue;
        }
        // The wrappers' kinds: the nodes themselves, or the matched parents of the two tokens.
        let wrapper_kinds = if whole {
            (Some(before_node.kind()), Some(after_node.kind()))
        } else {
            (
                before_node.parent().map(|parent| parent.kind()),
                after_node.parent().map(|parent| parent.kind()),
            )
        };
        if wrapper_kinds.0 != wrapper_kinds.1 {
            continue;
        }
        let before_token = lexeme_token(before_node).unwrap_or(before_node);
        let after_token = lexeme_token(after_node).unwrap_or(after_node);
        let text = |node: Node, contents: &str| {
            node.utf8_text(contents.as_bytes())
                .unwrap_or("<unreadable>")
                .to_string()
        };
        let wrapper_kind = if whole {
            before_node.kind()
        } else {
            before_token.parent().map_or("?", |parent| parent.kind())
        };
        let how = if whole {
            "deletes the one and inserts the other whole - their parents are matched and nothing \
             else can occupy that position"
        } else {
            "pairs the two but deletes one token and inserts the other - the node is nothing but \
             its token"
        };
        violations.push(GroundTruthViolation::new(
            20,
            None,
            format!(
                "`{wrapper_kind}` reads `{}` on before row {} and `{}` on after row {}, and the \
                 mapping {how}, so `{}` -> `{}` is one element changing its text",
                text(before_token, &before.contents),
                row_of(&before.contents, before_token.start_byte()),
                text(after_token, &after.contents),
                row_of(&after.contents, after_token.start_byte()),
                text(before_token, &before.contents),
                text(after_token, &after.contents),
            ),
            vec![
                ViolationSite {
                    side: 0,
                    span: span_of_node(before_token),
                },
                ViolationSite {
                    side: 1,
                    span: span_of_node(after_token),
                },
            ],
        ));
    }
    violations
}

// ─────────────────────────────────────────────────────────────────────────────────────────────
// Invariants 21-23: what a painting says about a token against what the tree mapping says
// ─────────────────────────────────────────────────────────────────────────────────────────────

/// Every span of `named`'s `Match` entries as byte ranges, per side.
fn match_spans(named: &NamedTextMapping, codes: [&Code; 2]) -> Vec<[Vec<(usize, usize)>; 2]> {
    named
        .mapping
        .entries
        .iter()
        .filter(|entry| entry.operation == super::HumanTextOperation::Match)
        .map(|entry| {
            let bytes = |side: usize, spans: &[HumanTextSpan]| {
                spans
                    .iter()
                    .filter_map(|span| {
                        let contents = &codes[side].contents;
                        Some((
                            super::byte_offset(contents, span.start_row, span.start_column)?,
                            super::byte_offset(contents, span.end_row, span.end_column)?,
                        ))
                    })
                    .collect()
            };
            [bytes(0, &entry.before), bytes(1, &entry.after)]
        })
        .collect()
}

/// Collects one violation per painting and rule: a count, the first token, the rows, and sites.
struct Tally {
    count: usize,
    first: String,
    rows: [Vec<usize>; 2],
    sites: Vec<ViolationSite>,
}

impl Tally {
    fn new() -> Self {
        Self {
            count: 0,
            first: String::new(),
            rows: [Vec::new(), Vec::new()],
            sites: Vec::new(),
        }
    }

    fn add(&mut self, side: usize, leaf: Node, contents: &str) {
        if self.count == 0 {
            self.first = leaf_text(leaf, contents);
        }
        self.count += 1;
        self.rows[side].push(row_of(contents, leaf.start_byte()));
        if self.sites.len() < MAX_SITES {
            self.sites.push(ViolationSite {
                side,
                span: span_of_node(leaf),
            });
        }
    }
}

/// Invariant 21: a token painted as one `Update` span of its own is not deleted or inserted by the
/// tree mapping. The painting says the token became the other side's; the mapping says it is gone
/// (`&` -> `*`, `as` -> `as_if`, `cpp-ladybird-refactor-variables-if-changes`).
///
/// Only a span that is exactly the token: a byte of a larger edited span may well be new - `val` in
/// `width: Double` -> `val width: Double` (`kotlin-refactor-function`). Punctuation included.
fn painted_updates_are_not_removed(
    named: &NamedTextMapping,
    labels: &PaintedLabels,
    context: &TreeContext,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let codes = [before, after];
    let mut exact: [std::collections::HashSet<(usize, usize)>; 2] = Default::default();
    for spans in match_spans(named, codes) {
        for side in 0..2 {
            exact[side].extend(spans[side].iter().copied());
        }
    }
    let mut tally = Tally::new();
    for side in 0..2 {
        for leaf in &context.leaves[side] {
            if !is_visible_leaf(*leaf, &codes[side].contents)
                || !exact[side].contains(&(leaf.start_byte(), leaf.end_byte()))
                || whole_leaf_label(&labels[side], *leaf) != Some(Some(TextLabel::Update))
                || context.status(*leaf, side) != LeafStatus::Removed
            {
                continue;
            }
            tally.add(side, *leaf, &codes[side].contents);
        }
    }
    if tally.count == 0 {
        return Vec::new();
    }
    vec![GroundTruthViolation::new(
        21,
        Some(&named.name),
        format!(
            "painting '{}' paints {} token(s) as an update of their own that the tree mapping \
             deletes or inserts, on {} - the first is `{}`; an update says the token became the \
             other side's, an unmatched node says it is gone",
            named.name,
            tally.count,
            site_rows(&tally.rows),
            tally.first,
        ),
        tally.sites,
    )]
}

/// Invariant 22: a named leaf the tree mapping pairs with an identical leaf is not painted wholly
/// `Delete` (before) or `Insert` (after), whatever its partner's painting - invariant 10 asks for
/// both. `active_view_box` is painted new on after row 206 of
/// `cpp-ladybird-refactor-variables-if-changes` while the mapping moves it there.
///
/// Named leaves only: which of two identical delimiters survives is each ground truth's choice. A
/// partner that reads differently is not this rule's: whether a paired replacement
/// (`nextLineTabStop`
/// -> `0`) may be painted gone and new is an open convention.
pub(crate) fn identical_pairs_are_not_painted_removed(
    painting: &str,
    labels: &PaintedLabels,
    context: &TreeContext,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let codes = [before, after];
    let mut tally = Tally::new();
    for side in 0..2 {
        let removed = if side == 0 {
            TextLabel::Delete
        } else {
            TextLabel::Insert
        };
        for leaf in &context.leaves[side] {
            let contents = &codes[side].contents;
            if !is_visible_leaf(*leaf, contents)
                || !is_named_leaf(*leaf, contents)
                || whole_leaf_label(&labels[side], *leaf) != Some(Some(removed))
                || !matches!(context.status(*leaf, side), LeafStatus::Same(_))
            {
                continue;
            }
            tally.add(side, *leaf, contents);
        }
    }
    if tally.count == 0 {
        return Vec::new();
    }
    vec![GroundTruthViolation::new(
        22,
        Some(painting),
        format!(
            "painting '{painting}' paints {} leaf/leaves wholly deleted or inserted that the tree \
             mapping pairs with an identical leaf, on {} - the first is `{}`",
            tally.count,
            site_rows(&tally.rows),
            tally.first,
        ),
        tally.sites,
    )]
}

/// Invariant 23: a named leaf inside a painted `Match` has its tree-mapping partner inside, or
/// overlapping, that `Match`'s spans on the other side: the painting pairs the two places, and the
/// mapping may not pair the leaf with a third. `parent` on after row 550 of
/// `cpp-ladybird-refactor-variables-if-changes` is painted moved from there while the mapping
/// renames it from `parent_node` on before row 527.
///
/// Overlap, not containment: Minimal paints part of a token (`Linked` inserted and `HashMap`
/// matched in `HashMap` -> `LinkedHashMap`). Named leaves only, as for 22; it also keeps out the
/// alternative paintings of an ambiguous parenthesis ("Extended (outer)", "Extended (inner)"), of
/// which the mapping can agree with one.
fn painted_matches_hold_the_mapping_partner(
    named: &NamedTextMapping,
    context: &TreeContext,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let codes = [before, after];
    let mut tally = Tally::new();
    for spans in match_spans(named, codes) {
        for side in 0..2 {
            for leaf in &context.leaves[side] {
                let contents = &codes[side].contents;
                let range = leaf.byte_range();
                if !is_visible_leaf(*leaf, contents)
                    || !is_named_leaf(*leaf, contents)
                    || !spans[side]
                        .iter()
                        .any(|&(start, end)| start <= range.start && range.end <= end)
                {
                    continue;
                }
                let partner = match context.status(*leaf, side) {
                    LeafStatus::Same(partner) | LeafStatus::Paired(partner) => partner,
                    _ => continue,
                };
                let theirs = partner.byte_range();
                if spans[1 - side]
                    .iter()
                    .any(|&(start, end)| start < theirs.end && theirs.start < end)
                {
                    continue;
                }
                tally.add(side, *leaf, contents);
            }
        }
    }
    if tally.count == 0 {
        return Vec::new();
    }
    vec![GroundTruthViolation::new(
        23,
        Some(&named.name),
        format!(
            "painting '{}' matches {} leaf/leaves to a place the tree mapping does not pair them \
             with, on {} - the first is `{}`",
            named.name,
            tally.count,
            site_rows(&tally.rows),
            tally.first,
        ),
        tally.sites,
    )]
}

/// Invariant 15: a `MatchButNotIdentical` entry's two subtrees do not read byte-identically with
/// every descendant paired inside. Such an entry could only be satisfied by omnidiff calling an
/// identical subtree not identical, since `check_entry` is strict about the operation. Group
/// members are skipped: the operation describes the whole group.
fn match_but_not_identical_entries_differ(
    context: &TreeContext,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let mut violations = Vec::new();
    let mut pairs: Vec<(usize, usize)> = context
        .caches
        .before_match
        .iter()
        .filter(|(b, a)| {
            context.caches.before_operation.get(*b).copied()
                == Some(super::HumanOperation::MatchButNotIdentical)
                && !context.caches.before_group.contains_key(*b)
                && !context.caches.after_group.contains_key(*a)
        })
        .map(|(b, a)| (*b, *a))
        .collect();
    pairs.sort_by_key(|(b, _)| context.ids[0].get(b).map(|n| n.start_byte()));
    for (b, a) in pairs {
        let (Some(before_node), Some(after_node)) =
            (context.ids[0].get(&b), context.ids[1].get(&a))
        else {
            continue;
        };
        if before_node.kind() != after_node.kind()
            || before.contents[before_node.byte_range()] != after.contents[after_node.byte_range()]
        {
            continue;
        }
        let mut descendants_stay = true;
        let mut stack = vec![*before_node];
        while let Some(node) = stack.pop() {
            if node.id() != before_node.id() {
                if context.caches.before_removed.contains_key(&node.id()) {
                    descendants_stay = false;
                }
                if let Some(partner) = context
                    .caches
                    .before_match
                    .get(&node.id())
                    .and_then(|id| context.ids[1].get(id))
                    && !(after_node.start_byte() <= partner.start_byte()
                        && partner.end_byte() <= after_node.end_byte())
                {
                    descendants_stay = false;
                }
            }
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                stack.push(child);
            }
        }
        if !descendants_stay {
            continue;
        }
        violations.push(GroundTruthViolation::new(
            15,
            None,
            format!(
                "mapping calls {:?} on before row {} MatchButNotIdentical to after row {}, but \
                 the two read byte-identically and every descendant with an entry pairs inside it",
                before_node.kind(),
                row_of(&before.contents, before_node.start_byte()),
                row_of(&after.contents, after_node.start_byte()),
            ),
            vec![
                ViolationSite {
                    side: 0,
                    span: span_of_node(*before_node),
                },
                ViolationSite {
                    side: 1,
                    span: span_of_node(*after_node),
                },
            ],
        ));
    }
    violations
}

// ─────────────────────────────────────────────────────────────────────────────────────────────
// Invariant 16: an identifier the mapping calls edited is painted narrow by Minimal, whole by
// Extended
// ─────────────────────────────────────────────────────────────────────────────────────────────

/// Byte offsets inside an identifier at which a word may be cut: 0, both ends of any run of `_`,
/// and any uppercase letter that begins a word (`fooBar` -> 3; `HTTPServer` -> 0, 4, where an
/// uppercase followed by lowercase ends an acronym). Always ends with the identifier's length.
///
/// Both ends of a `_` run: `open_read_only` -> `open_read_only_with_config` appends text starting
/// *at* the underscore.
pub(crate) fn identifier_word_starts(text: &str) -> Vec<usize> {
    let characters: Vec<(usize, char)> = text.char_indices().collect();
    let mut starts = vec![0usize];
    for (index, &(offset, character)) in characters.iter().enumerate() {
        if index == 0 {
            continue;
        }
        let previous = characters[index - 1].1;
        let next = characters.get(index + 1).map(|&(_, character)| character);
        let underscore_edge = (character == '_') != (previous == '_');
        let starts_a_word = character.is_uppercase()
            && (!previous.is_uppercase() || next.is_some_and(char::is_lowercase));
        if underscore_edge || starts_a_word {
            starts.push(offset);
        }
    }
    starts.push(text.len());
    starts.dedup();
    starts
}

/// The part of `text` that differs from `other`, widened outward to whole identifier words: a
/// highlight split inside a word is not something a reader would draw (`calculateArea` -> `area`
/// widens to the whole of both, `EVENT_NEW_FRAME` -> `SC_EVENT_NEW_FRAME` gives `SC_`).
///
/// An empty span (`start == end`) means every byte of this side survives into the other.
pub(crate) fn differing_affix(text: &str, other: &str) -> (usize, usize) {
    let (prefix, end) = raw_affix(text, other);
    let starts = identifier_word_starts(text);
    let start = starts
        .iter()
        .rev()
        .find(|&&start| start <= prefix)
        .copied()
        .unwrap_or(0);
    let end = starts
        .iter()
        .find(|&&start| start >= end)
        .copied()
        .unwrap_or(text.len());
    (start, end.max(start))
}

/// The bare common-prefix/common-suffix span, before any widening. The common suffix is taken
/// first, placing an ambiguous run as far left as it goes: `last_packet_timestamp` ->
/// `last_filtered_packet_timestamp` yields `_filtered`, which is what the corpus paints.
fn raw_affix(text: &str, other: &str) -> (usize, usize) {
    let suffix: usize = text
        .chars()
        .rev()
        .zip(other.chars().rev())
        .take_while(|(ours, theirs)| ours == theirs)
        .map(|(ours, _)| ours.len_utf8())
        .sum();
    let end = text.len() - suffix;
    let prefix = text[..end]
        .char_indices()
        .zip(other[..other.len() - suffix].char_indices())
        .take_while(|((_, ours), (_, theirs))| ours == theirs)
        .last()
        .map_or(0, |((offset, ours), _)| offset + ours.len_utf8());
    (prefix, end.max(prefix))
}

/// A `start..end` byte span inside an identifier.
type WordSpan = (usize, usize);

/// Every set of spans a `Minimal` painting may legitimately mark on this side of a rename: the
/// differing words (the widened span) or the differing characters (the bare affix). The corpus
/// holds both readings, and words alone misfire on case fixes (`PRIU64` -> `PRIu64`). What is
/// rejected is marking the unchanged rest of the identifier.
///
/// When this side is the other with one run inserted, the run may sit wherever both sides still
/// line up, and every such placement is a reading: `computeValue` -> `compute` is `eValu` by the
/// bare affix (the shared `e` taken as the suffix) but `Value` to a reader
/// (`java-defects4j-jxpath-10-coreoperationrelationalexpression`). So is the word-by-word reading
/// of [`word_aligned_spans`].
fn minimal_affix_candidates(text: &str, other: &str) -> Vec<Vec<WordSpan>> {
    let widened = differing_affix(text, other);
    let (start, end) = raw_affix(text, other);
    let mut candidates = vec![vec![widened]];
    let mut push = |candidate: Vec<(usize, usize)>| {
        if !candidates.contains(&candidate) {
            candidates.push(candidate);
        }
    };
    push(vec![(start, end.max(start))]);
    for placement in inserted_run_placements(text, other) {
        push(vec![placement]);
    }
    push(word_aligned_spans(text, other));
    candidates
}

/// The rename read word by word ([`identifier_word_starts`]): words pair up in order where they
/// read the same ignoring case, an unpaired word is painted whole, and a paired word only at the
/// characters whose case changed. `normalName` -> `name` pairs `Name` with `name`: `normal` is
/// deleted and `N` becomes `n`, where the shared `ame` suffix would cut `ormalN` instead
/// (`java-defects4j-jsoup-62-htmltreebuilderstate`). Adjacent spans are merged.
fn word_aligned_spans(text: &str, other: &str) -> Vec<(usize, usize)> {
    let words = |text: &str| -> Vec<(usize, usize)> {
        identifier_word_starts(text)
            .windows(2)
            .map(|pair| (pair[0], pair[1]))
            .collect()
    };
    let (ours, theirs) = (words(text), words(other));
    let same = |a: (usize, usize), b: (usize, usize)| {
        text[a.0..a.1].to_lowercase() == other[b.0..b.1].to_lowercase()
    };
    // Longest common subsequence of words, case-insensitively.
    let mut longest = vec![vec![0usize; theirs.len() + 1]; ours.len() + 1];
    for i in (0..ours.len()).rev() {
        for j in (0..theirs.len()).rev() {
            longest[i][j] = if same(ours[i], theirs[j]) {
                longest[i + 1][j + 1] + 1
            } else {
                longest[i + 1][j].max(longest[i][j + 1])
            };
        }
    }
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut paint = |start: usize, end: usize| match spans.last_mut() {
        Some(last) if last.1 == start => last.1 = end,
        _ => spans.push((start, end)),
    };
    let (mut i, mut j) = (0, 0);
    while i < ours.len() {
        if j < theirs.len() && same(ours[i], theirs[j]) {
            let (word, partner) = (
                &text[ours[i].0..ours[i].1],
                &other[theirs[j].0..theirs[j].1],
            );
            for ((offset, character), (_, counterpart)) in
                word.char_indices().zip(partner.char_indices())
            {
                if character != counterpart {
                    let at = ours[i].0 + offset;
                    paint(at, at + character.len_utf8());
                }
            }
            i += 1;
            j += 1;
        } else if j < theirs.len() && longest[i][j + 1] >= longest[i + 1][j] {
            j += 1;
        } else {
            paint(ours[i].0, ours[i].1);
            i += 1;
        }
    }
    spans
}

/// Every `(start, end)` at which removing `text[start..end]` leaves exactly `other`; empty unless
/// `text` is longer.
fn inserted_run_placements(text: &str, other: &str) -> Vec<(usize, usize)> {
    let Some(length) = text.len().checked_sub(other.len()).filter(|&l| l > 0) else {
        return Vec::new();
    };
    (0..=other.len())
        .filter(|&start| {
            other.is_char_boundary(start)
                && text.is_char_boundary(start)
                && text.is_char_boundary(start + length)
                && text[..start] == other[..start]
                && text[start + length..] == other[start..]
        })
        .map(|start| (start, start + length))
        .collect()
}

/// A leaf that is an identifier: a named leaf whose text reads as one, and not a keyword. Judged
/// by text shape, not a per-grammar list of kinds.
fn is_identifier_leaf(leaf: Node, contents: &str) -> bool {
    if leaf.child_count() != 0 || !is_named_leaf(leaf, contents) {
        return false;
    }
    let Some(text) = contents.get(leaf.byte_range()) else {
        return false;
    };
    let mut characters = text.chars();
    characters
        .next()
        .is_some_and(|first| first.is_alphabetic() || first == '_' || first == '$')
        && characters
            .all(|character| character.is_alphanumeric() || character == '_' || character == '$')
}

/// Whether `leaf` is prose, not a name: HTML or XML text, or the content of a string or a
/// comment. A word there reads like an identifier (`office` -> `ice` in an HTML text,
/// `html-mozilla-firefox-firefox-test-span`) but is not one, and invariant 31 judges it.
fn is_prose_leaf(leaf: Node) -> bool {
    let kind = leaf.kind();
    kind == "text" || kind.contains("string") || crate::diff::nodes::is_comment(kind)
}

/// **Invariant 16.** When the tree mapping pairs two identifiers that differ, `Minimal` paints
/// only the differing words or characters and `Extended` paints the whole identifier on both sides.
///
/// The presets are two conventions (`text_painting_findings.md`, rule 1), and a rename is the edit
/// where they must differ. Only paintings named for a preset are checked: a lone painting is held
/// to both presets, whose halves of this rule contradict each other. Prose is not an identifier,
/// however it reads ([`is_prose_leaf`]).
pub(crate) fn identifier_updates_are_painted_by_preset(
    painting: &str,
    painted: &PaintedLabels,
    context: &TreeContext,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let minimal = super::designates_preset(painting, "Minimal");
    let extended = super::designates_preset(painting, "Extended");
    if !minimal && !extended {
        return Vec::new();
    }
    let mut violations = Vec::new();
    for leaf in &context.leaves[0] {
        let LeafStatus::Paired(partner) = context.status(*leaf, 0) else {
            continue;
        };
        // A multi-map group is one edit of the sequences its members form, not a 1:1 rename:
        // which word of a member differs is not defined when N nodes become M
        // (csharp-lidarr-lidarr-small-but-complex-mapping: `FindByProviderId` and `Delete`
        // both becoming `DeleteByProviderId`). Invariant 12 judges the group as a whole.
        if let Some(index) = context.group_of(*leaf, 0)
            && context
                .groups
                .get(index)
                .is_some_and(|group| group.before_paths.len() != 1 || group.after_paths.len() != 1)
        {
            continue;
        }
        if !is_identifier_leaf(*leaf, &before.contents)
            || !is_identifier_leaf(partner, &after.contents)
            || is_prose_leaf(*leaf)
            || is_prose_leaf(partner)
        {
            continue;
        }
        let (Some(ours), Some(theirs)) = (
            before.contents.get(leaf.byte_range()),
            after.contents.get(partner.byte_range()),
        ) else {
            continue;
        };
        if ours == theirs {
            continue;
        }
        for (side, node, text, other) in [
            (0usize, *leaf, ours, theirs),
            (1usize, partner, theirs, ours),
        ] {
            let contents = if side == 0 {
                &before.contents
            } else {
                &after.contents
            };
            let labels = &painted[side];
            if extended {
                if whole_leaf_label(labels, node).is_some_and(|label| label.is_some()) {
                    continue;
                }
                violations.push(GroundTruthViolation::new(
                    16,
                    Some(painting),
                    format!(
                        "painting {painting:?} {} row {} does not paint the whole of {text:?}, \
                         which the mapping pairs with {other:?} - an Extended painting marks a \
                         renamed identifier entire on both sides",
                        side_name(side),
                        row_of(contents, node.start_byte()),
                    ),
                    vec![ViolationSite {
                        side,
                        span: span_of_node(node),
                    }],
                ));
                continue;
            }
            let candidates = minimal_affix_candidates(text, other);
            // The closest reading: its spans, then the bytes painted outside and unpainted inside.
            let mut nearest: Option<(&[WordSpan], Vec<usize>, Vec<usize>)> = None;
            for spans in &candidates {
                let inside = |offset: &usize| {
                    spans
                        .iter()
                        .any(|&(start, end)| (start..end).contains(offset))
                };
                let painted_outside: Vec<usize> = (0..text.len())
                    .filter(|offset| !inside(offset))
                    .filter(|offset| labels[node.start_byte() + offset].is_some())
                    .map(|offset| node.start_byte() + offset)
                    .collect();
                let unpainted_inside: Vec<usize> = (0..text.len())
                    .filter(|offset| inside(offset))
                    .filter(|offset| labels[node.start_byte() + offset].is_none())
                    .map(|offset| node.start_byte() + offset)
                    .collect();
                if painted_outside.is_empty() && unpainted_inside.is_empty() {
                    nearest = None;
                    break;
                }
                let wrong = painted_outside.len() + unpainted_inside.len();
                if nearest
                    .as_ref()
                    .is_none_or(|(_, outside, inside)| wrong < outside.len() + inside.len())
                {
                    nearest = Some((spans.as_slice(), painted_outside, unpainted_inside));
                }
            }
            // Any candidate matching exactly is agreement; the message names the closest one.
            let Some((spans, painted_outside, unpainted_inside)) = nearest else {
                continue;
            };
            let words: Vec<String> = spans
                .iter()
                .filter(|(start, end)| start < end)
                .map(|&(start, end)| format!("{:?}", &text[start..end]))
                .collect();
            let message = if words.is_empty() {
                format!(
                    "painting {painting:?} {} row {} paints {text:?} against {other:?} wrongly for \
                     a Minimal reading - no word of {text:?} differs, {other:?} only adds to it or \
                     takes from it, so none of it should be painted",
                    side_name(side),
                    row_of(contents, node.start_byte()),
                )
            } else {
                format!(
                    "painting {painting:?} {} row {} paints {text:?} against {other:?} wrongly for \
                     a Minimal reading - the differing words are {}, and everything else in the \
                     identifier should be left alone",
                    side_name(side),
                    row_of(contents, node.start_byte()),
                    words.join(" and "),
                )
            };
            violations.push(GroundTruthViolation::new(
                16,
                Some(painting),
                message,
                sites_from_offsets(
                    side,
                    contents,
                    &painted_outside
                        .into_iter()
                        .chain(unpainted_inside)
                        .collect::<Vec<usize>>(),
                ),
            ));
        }
    }
    violations
}

// ─────────────────────────────────────────────────────────────────────────────────────────────
// Invariant 17: a boolean that flipped is an edit to one token, not a deletion and an insertion
// ─────────────────────────────────────────────────────────────────────────────────────────────

/// `true` against `false`, either way round.
fn opposite_boolean(text: &str) -> Option<&'static str> {
    match text {
        "true" => Some("false"),
        "false" => Some("true"),
        _ => None,
    }
}

/// **Invariant 17.** A `true` that became a `false` in the same place is one token edited, not a
/// token deleted and another inserted - in the tree mapping and in every painting.
///
/// * **mapping** - a boolean leaf the mapping removes, whose partner subtree (under ancestors the
///   mapping pairs) contains the opposite literal also removed. Correspondence, not
///   co-occurrence: a `true` deleted in one method and a `false` added in another is fine.
/// * **painting** - a boolean pair the mapping pairs, painted `Delete` on one side and `Insert`
///   on the other. Invariant 10 cannot reach these, since the two sides differ.
pub(crate) fn boolean_flips_are_one_edit(
    paintings: &[(&str, PaintedLabels)],
    context: &TreeContext,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let mut violations = Vec::new();
    for leaf in &context.leaves[0] {
        let Some(text) = before.contents.get(leaf.byte_range()) else {
            continue;
        };
        let Some(opposite) = opposite_boolean(text) else {
            continue;
        };

        if let LeafStatus::Paired(partner) = context.status(*leaf, 0)
            && after.contents.get(partner.byte_range()) == Some(opposite)
        {
            for (name, painted) in paintings {
                let ours = whole_leaf_label(&painted[0], *leaf);
                let theirs = whole_leaf_label(&painted[1], partner);
                if ours == Some(Some(TextLabel::Delete)) && theirs == Some(Some(TextLabel::Insert))
                {
                    violations.push(GroundTruthViolation::new(
                        17,
                        Some(name),
                        format!(
                            "painting {name:?} deletes {text:?} on before row {} and inserts \
                             {opposite:?} on after row {}, which the mapping pairs as one edited \
                             token",
                            row_of(&before.contents, leaf.start_byte()),
                            row_of(&after.contents, partner.start_byte()),
                        ),
                        vec![
                            ViolationSite {
                                side: 0,
                                span: span_of_node(*leaf),
                            },
                            ViolationSite {
                                side: 1,
                                span: span_of_node(partner),
                            },
                        ],
                    ));
                }
            }
            continue;
        }

        if !matches!(context.status(*leaf, 0), LeafStatus::Removed) {
            continue;
        }
        // The nearest ancestor the mapping pairs: the flip has to have happened *here*.
        let mut ancestor = Some(*leaf);
        let partner_subtree = loop {
            let Some(node) = ancestor else { break None };
            if let Some(partner) = context
                .caches
                .before_match
                .get(&node.id())
                .and_then(|id| context.ids[1].get(id))
            {
                break Some(*partner);
            }
            ancestor = node.parent();
        };
        let Some(partner_subtree) = partner_subtree else {
            continue;
        };
        let Some(twin) = context.leaves[1]
            .iter()
            .filter(|candidate| {
                partner_subtree.start_byte() <= candidate.start_byte()
                    && candidate.end_byte() <= partner_subtree.end_byte()
            })
            .find(|candidate| {
                after.contents.get(candidate.byte_range()) == Some(opposite)
                    && matches!(context.status(**candidate, 1), LeafStatus::Removed)
            })
        else {
            continue;
        };
        violations.push(GroundTruthViolation::new(
            17,
            None,
            format!(
                "mapping removes {text:?} on before row {} and adds {opposite:?} on after row {} \
                 inside the subtree it pairs with - one flipped literal, which an Update entry on \
                 the two says and a delete plus an insert does not",
                row_of(&before.contents, leaf.start_byte()),
                row_of(&after.contents, twin.start_byte()),
            ),
            vec![
                ViolationSite {
                    side: 0,
                    span: span_of_node(*leaf),
                },
                ViolationSite {
                    side: 1,
                    span: span_of_node(*twin),
                },
            ],
        ));
    }
    violations
}

// ─────────────────────────────────────────────────────────────────────────────────────────────
// Invariant 19: an operator, a boolean or an access modifier is painted whole
// ─────────────────────────────────────────────────────────────────────────────────────────────

/// **Invariant 19.** Every byte of a token in [`WHOLE_TOKENS`] carries the same highlighting, in
/// every painting, on both sides. Each is one symbol to a reader: `<=` becoming `<` is a different
/// comparison, not a surviving `<`; `private` becoming `protected` keeps no `pr`. The presets may
/// disagree about *whether* such a token is painted, never about painting part of one. The list
/// is the renderer's own, which follows the same rule.
pub(crate) fn tokens_are_painted_whole(
    painting: &str,
    painted: &PaintedLabels,
    context: &TreeContext,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let mut violations = Vec::new();
    for (side, code) in [(0usize, before), (1usize, after)] {
        for leaf in &context.leaves[side] {
            let Some(text) = code.contents.get(leaf.byte_range()) else {
                continue;
            };
            if !WHOLE_TOKENS.contains(&text) || whole_leaf_label(&painted[side], *leaf).is_some() {
                continue;
            }
            violations.push(GroundTruthViolation::new(
                19,
                Some(painting),
                format!(
                    "painting '{painting}' paints only part of `{text}` on {} row {}",
                    side_name(side),
                    row_of(&code.contents, leaf.start_byte()),
                ),
                vec![ViolationSite {
                    side,
                    span: span_of_node(*leaf),
                }],
            ));
        }
    }
    violations
}

// ─────────────────────────────────────────────────────────────────────────────────────────────
// Invariant 24: a call's dot goes with the member it calls
// ─────────────────────────────────────────────────────────────────────────────────────────────

/// Whether the member access holding a dot is called: it is the callee of a call, or (Java's
/// `method_invocation`, Ruby's `call`, PHP's `member_call_expression`) is the call itself. Kotlin
/// and Swift put the dot one level down, in a `navigation_suffix`.
fn access_is_called(access: Node) -> bool {
    fn is_call(node: Node) -> bool {
        node.kind().contains("call") || node.kind().contains("invocation")
    }
    let access = if access.kind() == "navigation_suffix" {
        access.parent().unwrap_or(access)
    } else {
        access
    };
    is_call(access)
        || access.parent().is_some_and(|parent| {
            is_call(parent)
                && parent
                    .named_child(0)
                    .is_some_and(|callee| callee.id() == access.id())
        })
}

/// **Invariant 24.** In a call `foo.bar()` whose member `bar` is inserted, deleted or moved whole
/// while the object `foo` stays, the dot is painted like `bar`: a reader sees `.bar()` arrive or
/// leave, not `bar()` with `foo.` left holding a dot. A line break between the two reverses it:
/// in `a().\nb()` the dot ends `a().`'s row and is painted like the object.
///
/// Only that shape is held. A renamed member (`Update`, or painted in part as `Minimal` paints
/// `unsafe_` before `layout_node`) leaves the dot alone, since the dot itself did not change. An
/// object that is inserted or deleted takes the dot with it necessarily - the dot has no partner
/// either - so there is nothing to choose. `.`, `?.` and `->` are dots.
pub(crate) fn call_dots_go_with_their_member(
    painting: &str,
    painted: &PaintedLabels,
    context: &TreeContext,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let mut violations = Vec::new();
    for (side, code) in [(0usize, before), (1usize, after)] {
        let contents = code.contents.as_str();
        let label = |byte: usize| painted[side].get(byte).copied().flatten();
        for dot in &context.leaves[side] {
            if !matches!(dot.kind(), "." | "?." | "->") {
                continue;
            }
            if !dot.parent().is_some_and(access_is_called) {
                continue;
            }
            let mut member = dot.next_named_sibling();
            while member.is_some_and(|m| m.kind().contains("comment")) {
                member = member.and_then(|m| m.next_named_sibling());
            }
            let Some(member) = member else { continue };
            let Some(member_label) = whole_leaf_label(&painted[side], member)
                .flatten()
                .filter(|l| *l != TextLabel::Update)
            else {
                continue;
            };
            let Some(object_end) = contents[..dot.start_byte()].trim_end().len().checked_sub(1)
            else {
                continue;
            };
            let object_label = label(object_end);
            if object_label == Some(member_label)
                || matches!(object_label, Some(TextLabel::Insert | TextLabel::Delete))
            {
                continue;
            }
            let trailing = dot.start_position().row != member.start_position().row;
            let (expected, owner) = if trailing {
                (
                    object_label,
                    "the object before it, since the member starts a later row",
                )
            } else {
                (Some(member_label), "the member it calls")
            };
            if label(dot.start_byte()) == expected {
                continue;
            }
            violations.push(GroundTruthViolation::new(
                24,
                Some(painting),
                format!(
                    "painting '{painting}' {} row {} paints the `{}` before `{}` apart from {owner}",
                    side_name(side),
                    row_of(contents, dot.start_byte()),
                    &contents[dot.byte_range()],
                    leaf_text(member, contents),
                ),
                vec![ViolationSite {
                    side,
                    span: span_of_node(*dot),
                }],
            ));
        }
    }
    violations
}

// ─────────────────────────────────────────────────────────────────────────────────────────────
// Invariant 25: a statement that enters or leaves takes its `;` along
// ─────────────────────────────────────────────────────────────────────────────────────────────

/// **Invariant 25.** A statement the tree mapping deletes or inserts is painted alike at its first
/// byte and at the `;` that ends it. The `;` belongs to its statement: `break;` becoming
/// `continue;` as two statements removes one `;` and adds another, rather than keeping a `;` that
/// outlives the `break` before it.
///
/// A statement the mapping pairs is not held: a prefix added to a surviving statement
/// (`pub mod plugins;`) or contents replaced inside a paired one (`this.x = x;` ->
/// `setX(x);`) rightly leave the `;` unpainted while the first token is painted. Nor is a new
/// statement around a surviving value whose `;` survives with it: `x.run();` -> `Object y =
/// x.run();` inserts the declaration but pairs the call, at any depth, and the `;` into one
/// statement, so only `Object y =` entered (`java-defects4j-mockito-28-defaultinjectionengine`).
/// A value pulled out into a statement of its own - `double d = x.get().value();` -> `Number n =
/// x.get();` - is still held: its `;` is new. Nor is one the
/// painting reads as surviving, `Move` or `Update` at both ends and nowhere `Insert`/`Delete`:
/// `break` -> `continue` painted as one update keeps its `;`, and whether the mapping should then
/// pair the two statements is a question for the mapping invariants.
pub(crate) fn removed_statements_take_their_terminator(
    painting: &str,
    painted: &PaintedLabels,
    context: &TreeContext,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let mut violations = Vec::new();
    for (side, code) in [(0usize, before), (1usize, after)] {
        let contents = code.contents.as_str();
        let label = |byte: usize| painted[side].get(byte).copied().flatten();
        for semicolon in &context.leaves[side] {
            if semicolon.kind() != ";" {
                continue;
            }
            let Some(statement) = semicolon.parent().filter(|statement| {
                statement.end_byte() == semicolon.end_byte()
                    && statement.start_byte() < semicolon.start_byte()
            }) else {
                continue;
            };
            if !context.removed(statement, side) {
                continue;
            }
            let Some(first) = first_leaf(statement) else {
                continue;
            };
            // A new statement around a surviving one - `template <...>` before a class, `typedef`
            // around an enum - hangs the `;` on the wrapper, but it closes the survivor.
            let mut cursor = statement.walk();
            if statement
                .named_children(&mut cursor)
                .any(|child| context.partner(child, side).is_some())
            {
                continue;
            }
            if context
                .partner(*semicolon, side)
                .and_then(|partner| partner.parent())
                .is_some_and(|owner| holds_a_survivor_of(statement, owner, side, context))
            {
                continue;
            }
            let (head, end) = (label(statement.start_byte()), label(semicolon.start_byte()));
            let removed = |label| matches!(label, Some(TextLabel::Insert | TextLabel::Delete));
            if head == end || !(removed(head) || removed(end)) {
                continue;
            }
            violations.push(GroundTruthViolation::new(
                25,
                Some(painting),
                format!(
                    "painting '{painting}' {} row {} paints the removed `{}` {} at its start but \
                     its `;` {} - the `;` belongs to its statement",
                    side_name(side),
                    row_of(contents, statement.start_byte()),
                    statement.kind(),
                    label_word(head),
                    label_word(end),
                ),
                vec![
                    ViolationSite {
                        side,
                        span: span_of_node(first),
                    },
                    ViolationSite {
                        side,
                        span: span_of_node(*semicolon),
                    },
                ],
            ));
        }
    }
    violations
}

/// Whether a subtree below `statement` (not a lone token) is paired into `owner` on the other
/// side: the value a new statement wraps, or an old one unwraps, surviving inside `owner`.
fn holds_a_survivor_of(statement: Node, owner: Node, side: usize, context: &TreeContext) -> bool {
    let mut stack = vec![statement];
    while let Some(node) = stack.pop() {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            let survives = child.child_count() > 0
                && context.partner(child, side).is_some_and(|partner| {
                    owner.start_byte() <= partner.start_byte()
                        && partner.end_byte() <= owner.end_byte()
                });
            if survives {
                return true;
            }
            stack.push(child);
        }
    }
    false
}

// ─────────────────────────────────────────────────────────────────────────────────────────────
// Invariant 26: a `;` is paired, deleted or inserted with its statement
// ─────────────────────────────────────────────────────────────────────────────────────────────

/// The statement `semicolon` ends, when it is its parent's last child and not its only one.
fn statement_ended_by(semicolon: Node) -> Option<Node> {
    let statement = semicolon.parent()?;
    (semicolon.kind() == ";"
        && statement.child_count() > 1
        && statement
            .child(statement.child_count() - 1)
            .map(|last| last.id())
            == Some(semicolon.id()))
    .then_some(statement)
}

/// The `;` that ends `statement`, if one does.
fn semicolon_ending(statement: Node) -> Option<Node> {
    let last = statement.child(statement.child_count().checked_sub(1)?)?;
    statement_ended_by(last)
        .is_some_and(|ended| ended.id() == statement.id())
        .then_some(last)
}

/// **Invariant 26.** The tree mapping treats a `;` as part of its statement: a statement paired
/// with another has its `;` paired with that statement's `;`, and a statement deleted or inserted
/// takes its `;` along. `const EVP_MD *md;` -> `EVP_MD *md = NULL;` merged out of `EVP_MD *evp_md =
/// NULL;` keeps the `;` of the declaration that survives, not of the one deleted beside it
/// (`c-openssl-openssl-big-multi-map-change`).
///
/// The `;` may instead go with a value the statement wraps, which survives into the statement
/// holding the `;`'s partner: `x.run();` -> `Object y = x.run();`, or `T v = x;` split into
/// `T v;` and `v = x;` with the `;` beside `x` ([`removed_statements_take_their_terminator`] reads
/// the painting the same way). A multi-map group decides its own pairing - any of the `;` merged
/// into one may be the survivor - so its members are not held, nor is a statement whose partner
/// has no `;`, nor one inside a parse error. A pair of statements is reported once, from the
/// before side.
fn terminators_follow_their_statements(
    context: &TreeContext,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let codes = [before, after];
    let place = |node: Node, side: usize| {
        format!(
            "{} row {}",
            side_name(side),
            row_of(&codes[side].contents, node.start_byte())
        )
    };
    let mut violations = Vec::new();
    for side in 0..2 {
        for semicolon in &context.leaves[side] {
            let Some(statement) = statement_ended_by(*semicolon) else {
                continue;
            };
            if statement.is_error()
                || context.in_group(statement, side)
                || context.in_group(*semicolon, side)
            {
                continue;
            }
            let goes_to = match context.status(*semicolon, side) {
                LeafStatus::Same(partner) | LeafStatus::Paired(partner) => Some(partner),
                LeafStatus::Removed => None,
                LeafStatus::Undecided => continue,
            };
            let keeps_value = goes_to
                .and_then(|partner| partner.parent())
                .is_some_and(|owner| holds_a_survivor_of(statement, owner, side, context));
            let mut sites = vec![ViolationSite {
                side,
                span: span_of_node(*semicolon),
            }];
            let message = if let Some(partner) = context.partner(statement, side) {
                if context.in_group(partner, 1 - side) {
                    continue;
                }
                let Some(theirs) = semicolon_ending(partner) else {
                    continue;
                };
                let mutual = context
                    .partner(partner, 1 - side)
                    .is_some_and(|back| back.id() == statement.id());
                if goes_to.is_some_and(|ours| ours.id() == theirs.id())
                    || keeps_value
                    || (side == 1 && mutual)
                {
                    continue;
                }
                sites.push(ViolationSite {
                    side: 1 - side,
                    span: span_of_node(theirs),
                });
                let instead = match goes_to {
                    Some(other) => format!("paired with the `;` on {}", place(other, 1 - side)),
                    None if side == 0 => "deleted".to_string(),
                    None => "inserted".to_string(),
                };
                format!(
                    "the `{}` on {} is paired with the `{}` on {}, but its `;` is {instead} rather \
                     than paired with that statement's own - a `;` goes with its statement",
                    statement.kind(),
                    place(statement, side),
                    partner.kind(),
                    place(partner, 1 - side),
                )
            } else if context.removed(statement, side) {
                let Some(other) = goes_to.filter(|_| !keeps_value) else {
                    continue;
                };
                // Two removed statements trading a `;` are one fact, reported from before.
                if side == 1
                    && statement_ended_by(other).is_some_and(|theirs| context.removed(theirs, 0))
                {
                    continue;
                }
                sites.push(ViolationSite {
                    side: 1 - side,
                    span: span_of_node(other),
                });
                format!(
                    "the `{}` on {} is {}, but its `;` is paired with the `;` on {} - a `;` \
                     leaves with its statement",
                    statement.kind(),
                    place(statement, side),
                    if side == 0 { "deleted" } else { "inserted" },
                    place(other, 1 - side),
                )
            } else {
                continue;
            };
            violations.push(GroundTruthViolation::new(26, None, message, sites));
        }
    }
    violations
}

// ─────────────────────────────────────────────────────────────────────────────────────────────
// Invariant 28: a removed node is not made of another node's children
// ─────────────────────────────────────────────────────────────────────────────────────────────

/// The node on the other side that removed `node` is made of, if there is one: every child of
/// `node` survives (paired, or in a multi-map group), all their partners have one parent of
/// `node`'s kind, and every child of that parent has its partner among `node`'s children. `None`
/// for a leaf, a node the mapping keeps, or a group member, whose group decides its pairing.
pub(crate) fn removed_node_made_of<'tree>(
    node: Node<'tree>,
    side: usize,
    context: &TreeContext<'tree>,
) -> Option<Node<'tree>> {
    if node.child_count() == 0 || !context.removed(node, side) || context.in_group(node, side) {
        return None;
    }
    let mut cursor = node.walk();
    let children: Vec<Node> = node.children(&mut cursor).collect();
    let mut common: Option<Vec<Node>> = None;
    for child in &children {
        let parents: Vec<Node> = context
            .partners(*child, side)
            .iter()
            .filter_map(|partner| partner.parent())
            .filter(|parent| parent.kind() == node.kind())
            .collect();
        let shared: Vec<Node> = match common {
            None => parents,
            Some(so_far) => so_far
                .into_iter()
                .filter(|kept| parents.iter().any(|parent| parent.id() == kept.id()))
                .collect(),
        };
        if shared.is_empty() {
            return None;
        }
        common = Some(shared);
    }
    common?.into_iter().find(|parent| {
        let mut cursor = parent.walk();
        parent.children(&mut cursor).all(|theirs| {
            context
                .partners(theirs, 1 - side)
                .iter()
                .any(|partner| children.iter().any(|child| child.id() == partner.id()))
        })
    })
}

/// **Invariant 28.** A node the tree mapping deletes or inserts is not made of exactly the
/// children of one node of its own kind on the other side. When every child survives into that
/// node and that node has nothing else, the two are the same node, and the mapping says both
/// that it stays (its children) and that it does not (itself).
///
/// The shapes it catches: two copies of a node in a multi-map group by their children but not
/// by themselves (`[` and `]` of one `[]` grouped with three new lambdas' `[]`, which are
/// inserted - `cpp-laydbird-change-function-signature`); one node deleted and inserted while its
/// children pair across; and wrapped code paired with its new wrapper (`a` with `a || b`) while
/// `a`'s children go to the new inner `a`, which `solve_wrap_growth` pairs with the old `a`.
///
/// Held to the same kind on purpose: a node that changes kind (`T v = x;` -> `v = x;`, a
/// `start_tag` -> `self_closing_tag`) is a legitimate delete beside an insert, whatever its
/// children do. And to *all* of the other node's children: a new block that takes some of an old
/// block's statements, the rest staying, is a container extracted, not the old one again. A node
/// deleted on one side and inserted on the other is one fact, reported from the before side.
fn removed_nodes_are_not_made_of_kept_ones(
    context: &TreeContext,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let codes = [before, after];
    let roots = [before.ast.as_ref(), after.ast.as_ref()];
    let mut violations = Vec::new();
    for side in 0..2 {
        let Some(tree) = roots[side] else { continue };
        let mut stack = vec![tree.root_node()];
        while let Some(node) = stack.pop() {
            let mut cursor = node.walk();
            stack.extend(node.children(&mut cursor));
            let Some(kept) = removed_node_made_of(node, side, context) else {
                continue;
            };
            if side == 1
                && removed_node_made_of(kept, 0, context).is_some_and(|back| back.id() == node.id())
            {
                continue;
            }
            let instead = if context.removed(kept, 1 - side) {
                format!(
                    "is itself {}",
                    if side == 0 { "inserted" } else { "deleted" }
                )
            } else if context.in_group(kept, 1 - side) {
                "is in a multi-map group without it".to_string()
            } else {
                "is paired elsewhere".to_string()
            };
            let message = format!(
                "the `{}` on {} row {} is {}, but every child of it is paired with a child of the \
                 `{}` on {} row {}, and that is all that node holds - which {instead}: the two are \
                 one node",
                node.kind(),
                side_name(side),
                row_of(&codes[side].contents, node.start_byte()),
                if side == 0 { "deleted" } else { "inserted" },
                kept.kind(),
                side_name(1 - side),
                row_of(&codes[1 - side].contents, kept.start_byte()),
            );
            violations.push(GroundTruthViolation::new(
                28,
                None,
                message,
                vec![
                    ViolationSite {
                        side,
                        span: span_of_node(node),
                    },
                    ViolationSite {
                        side: 1 - side,
                        span: span_of_node(kept),
                    },
                ],
            ));
        }
    }
    violations
}

// ─────────────────────────────────────────────────────────────────────────────────────────────
// Invariant 29: a whitespace-only change is empty under Minimal and painted under Extended
// ─────────────────────────────────────────────────────────────────────────────────────────────

/// Whether the two files differ only in whitespace: the same visible characters, split into the
/// same tokens. Token boundaries matter because whitespace can be one: `new String` ->
/// `newString` is a different program with the same visible characters. Inside a token,
/// whitespace counts as whitespace (`Team.  All` -> `Team. All` in a comment). Without a grammar,
/// the whitespace-separated words stand in for the tokens.
fn is_whitespace_only_change(before: &Code, after: &Code) -> bool {
    if before.contents == after.contents
        || without_whitespace(&before.contents) != without_whitespace(&after.contents)
    {
        return false;
    }
    let tokens = |code: &Code, root: Node| -> Vec<String> {
        index_tree(root)
            .1
            .into_iter()
            .map(|leaf| without_whitespace(&code.contents[leaf.byte_range()]))
            .filter(|text| !text.is_empty())
            .collect()
    };
    match (before.ast.as_ref(), after.ast.as_ref()) {
        (Some(before_tree), Some(after_tree)) => {
            tokens(before, before_tree.root_node()) == tokens(after, after_tree.root_node())
        }
        _ => before
            .contents
            .split_whitespace()
            .eq(after.contents.split_whitespace()),
    }
}

/// The byte range of each whitespace run in `contents`: the run before each visible character,
/// then the one after the last. Two files with the same visible characters have as many runs, and
/// the `k`th of one corresponds to the `k`th of the other.
fn whitespace_runs(contents: &str) -> Vec<std::ops::Range<usize>> {
    let mut runs = Vec::new();
    let mut start = 0usize;
    for (offset, character) in contents.char_indices() {
        if !character.is_whitespace() {
            runs.push(start..offset);
            start = offset + character.len_utf8();
        }
    }
    runs.push(start..contents.len());
    runs
}

/// How many bytes of `run` its counterpart `other` lacks, once their common start and end are set
/// aside, counting only bytes a painting can colour: never a line break, which `label_bytes`
/// leaves unlabelled. `"  "` against `" "` lacks one; four spaces against a tab lack four.
fn unshared_paintable_bytes(run: &str, other: &str) -> usize {
    let prefix: usize = run
        .chars()
        .zip(other.chars())
        .take_while(|(ours, theirs)| ours == theirs)
        .map(|(ours, _)| ours.len_utf8())
        .sum();
    let suffix: usize = run[prefix..]
        .chars()
        .rev()
        .zip(other[prefix.min(other.len())..].chars().rev())
        .take_while(|(ours, theirs)| ours == theirs)
        .map(|(ours, _)| ours.len_utf8())
        .sum();
    run[prefix..run.len() - suffix]
        .bytes()
        .filter(|byte| !matches!(byte, b'\n' | b'\r'))
        .count()
}

/// For one painting `Extended` answers to, every changed whitespace run it under-paints: `(side,
/// run, painted, needed)`.
fn extended_whitespace_shortfalls(
    labels: &PaintedLabels,
    contents: [&str; 2],
    runs: &[Vec<std::ops::Range<usize>>; 2],
) -> Vec<(usize, std::ops::Range<usize>, usize, usize)> {
    let mut shortfalls = Vec::new();
    for (ours, theirs) in runs[0].iter().zip(&runs[1]) {
        let texts = [&contents[0][ours.clone()], &contents[1][theirs.clone()]];
        if texts[0] == texts[1] {
            continue;
        }
        for (side, run) in [(0usize, ours), (1usize, theirs)] {
            let needed = unshared_paintable_bytes(texts[side], texts[1 - side]);
            let painted = labels[side][run.clone()]
                .iter()
                .filter(|label| label.is_some())
                .count();
            if painted < needed {
                // Line breaks are never painted, so the site starts and ends on what can be.
                let paintable =
                    |offset: &usize| !matches!(contents[side].as_bytes()[*offset], b'\n' | b'\r');
                let start = run.clone().find(paintable).unwrap_or(run.start);
                let end = run
                    .clone()
                    .rev()
                    .find(paintable)
                    .map_or(run.end, |last| last + 1);
                shortfalls.push((side, start..end, painted, needed));
            }
        }
    }
    shortfalls
}

/// **Invariant 29.** When the two files differ only in whitespace (see
/// [`is_whitespace_only_change`]), the presets split: `Minimal` paints nothing, which
/// `human_solver`'s `Z` records, and `Extended` paints the whitespace that changed.
///
/// "Paints the whitespace" is counted, not placed: in each run of whitespace that changed,
/// `Extended` paints at least as many bytes as the run has that its counterpart lacks. Removing 22
/// of 34 spaces of indentation paints 22 of the 34, whichever 22 the painter picked, with any
/// label. Line breaks are never painted, so a change made only of them (a blank line added, `\r\n`
/// ->
/// `\n`) asks nothing of `Extended`.
///
/// A lone painting answers for both presets and cannot be empty and painted at once, so it is one
/// violation: the fixture needs a `Minimal` and an `Extended` painting. Unless nothing changed that
/// a painting could show, in which case an empty lone painting passes.
///
/// Not where indentation is syntax ([`crate::code::language::indentation_is_syntax`]) and a line
/// changed block ([`syntax_indentation`]): `send('done')` dedented out of an `if` reads the same
/// without whitespace but does something else (`python-dedent-out-of-if-block`, issue #147), and
/// `Minimal` paints it. A Python file re-indented with every block kept is still held to this.
fn whitespace_only_changes_split_by_preset(
    mapping: &super::HumanMapping,
    before: &Code,
    after: &Code,
) -> Result<Vec<GroundTruthViolation>> {
    if mapping.text_mappings.is_empty() || !is_whitespace_only_change(before, after) {
        return Ok(Vec::new());
    }
    // Where indentation is syntax, a line that changed block changed the code: the whitespace is
    // the edit, which invariants 32 and 36 judge, and `Minimal` paints it.
    if crate::code::language::indentation_is_syntax(before.metadata.language.unwrap_or_default())
        && syntax_indentation(Some(mapping), before, after)
            .is_some_and(|claimed| claimed.reindented.iter().any(|rows| !rows.is_empty()))
    {
        return Ok(Vec::new());
    }
    let contents = [before.contents.as_str(), after.contents.as_str()];
    let runs = [whitespace_runs(contents[0]), whitespace_runs(contents[1])];
    let painted_offsets = |labels: &PaintedLabels, side: usize| -> Vec<usize> {
        (0..labels[side].len())
            .filter(|&offset| labels[side][offset].is_some())
            .collect()
    };
    let painted_sites = |labels: &PaintedLabels| -> Vec<ViolationSite> {
        let mut sites = sites_from_offsets(0, contents[0], &painted_offsets(labels, 0));
        sites.extend(sites_from_offsets(
            1,
            contents[1],
            &painted_offsets(labels, 1),
        ));
        sites.truncate(MAX_SITES);
        sites
    };
    let shortfall_sites =
        |shortfalls: &[(usize, std::ops::Range<usize>, usize, usize)]| -> Vec<ViolationSite> {
            shortfalls
                .iter()
                .take(MAX_SITES)
                .map(|(side, run, _, _)| ViolationSite {
                    side: *side,
                    span: span_of_bytes(contents[*side], run.start, run.end),
                })
                .collect()
        };
    let shortfall_summary = |shortfalls: &[(usize, std::ops::Range<usize>, usize, usize)]| {
        let (side, run, painted, needed) = &shortfalls[0];
        format!(
            "{} changed whitespace run(s) under-painted, the first on {} row {} ({painted} of the \
             {needed} byte(s) it changed painted)",
            shortfalls.len(),
            side_name(*side),
            row_of(contents[*side], run.start),
        )
    };

    let mut violations = Vec::new();
    if let [lone] = &mapping.text_mappings[..] {
        let labels = painted_labels(lone, before, after)?;
        let name = lone.name.as_str();
        let painted = painted_offsets(&labels, 0).len() + painted_offsets(&labels, 1).len();
        let shortfalls = extended_whitespace_shortfalls(&labels, contents, &runs);
        if painted > 0 {
            violations.push(GroundTruthViolation::new(
                29,
                Some(name),
                format!(
                    "the files differ only in whitespace, and lone painting '{name}' paints \
                     {painted} byte(s) - it answers for Minimal too, which paints nothing here: \
                     keep it as 'Extended' and add an empty 'Minimal' (Z)"
                ),
                painted_sites(&labels),
            ));
        } else if !shortfalls.is_empty() {
            violations.push(GroundTruthViolation::new(
                29,
                Some(name),
                format!(
                    "the files differ only in whitespace, and lone painting '{name}' is empty - it \
                     answers for Extended too, which paints the whitespace that changed: {}; \
                     add an 'Extended' painting",
                    shortfall_summary(&shortfalls)
                ),
                shortfall_sites(&shortfalls),
            ));
        }
        return Ok(violations);
    }

    for (name, labels) in paintings_with_labels(mapping, before, after, RenderOptions::MINIMAL)? {
        let painted = painted_offsets(&labels, 0).len() + painted_offsets(&labels, 1).len();
        if painted > 0 {
            violations.push(GroundTruthViolation::new(
                29,
                Some(name),
                format!(
                    "the files differ only in whitespace, and Minimal painting '{name}' paints \
                     {painted} byte(s) - Minimal paints nothing here: remove them and mark it \
                     empty (Z)"
                ),
                painted_sites(&labels),
            ));
        }
    }
    for (name, labels) in paintings_with_labels(mapping, before, after, RenderOptions::EXTENDED)? {
        let shortfalls = extended_whitespace_shortfalls(&labels, contents, &runs);
        if !shortfalls.is_empty() {
            violations.push(GroundTruthViolation::new(
                29,
                Some(name),
                format!(
                    "the files differ only in whitespace, and Extended painting '{name}' leaves \
                     some of it unpainted: {}",
                    shortfall_summary(&shortfalls)
                ),
                shortfall_sites(&shortfalls),
            ));
        }
    }
    Ok(violations)
}

// ─────────────────────────────────────────────────────────────────────────────────────────────
// Invariant 30: the space before an edit goes with it when the edit changed the spaces
// ─────────────────────────────────────────────────────────────────────────────────────────────

/// A byte of a row's spacing: what this rule counts. Line breaks never reach it (rows are split
/// on them, and a CRLF row's `\r` is dropped).
fn is_spacing(byte: u8) -> bool {
    byte == b' ' || byte == b'\t'
}

/// The line diff's edit budget for lining rows up, the plain-text diff's own; past it a fixture
/// is not judged.
const ROW_LINE_UP_MAX_EDIT: usize = 10_000;

/// One row of one side: its text without a trailing `\r`, and where it starts in the file.
#[derive(Clone, Copy)]
struct Row<'a> {
    index: usize,
    start: usize,
    text: &'a [u8],
}

fn rows_without_cr(contents: &str) -> Vec<Row<'_>> {
    rows_of(contents)
        .map(|(index, start, line)| Row {
            index,
            start,
            text: line.strip_suffix('\r').unwrap_or(line).as_bytes(),
        })
        .collect()
}

/// The columns of `row` that survive in place: visible and unpainted.
fn surviving_columns(row: Row, labels: &[Option<TextLabel>]) -> Vec<usize> {
    (0..row.text.len())
        .filter(|&column| !is_spacing(row.text[column]) && labels[row.start + column].is_none())
        .collect()
}

/// Changed rows paired across the two sides by what survives on them: within each stretch the line
/// diff leaves unmatched, a before row pairs with the next after row whose surviving characters
/// read the same. A row where nothing visible survives (a line rewritten whole, invariant 4's
/// business) pairs with nothing, and neither does one whose survivors differ: the rule needs the
/// two rows lined up character by character.
fn rows_lined_up_by_survivors<'a>(
    rows: &[Vec<Row<'a>>; 2],
    labels: &PaintedLabels,
    matched: &[(usize, usize)],
) -> Vec<([Row<'a>; 2], [Vec<usize>; 2])> {
    rows_lined_up_by(rows, labels, matched, |_| true)
}

/// [`rows_lined_up_by_survivors`] comparing only the surviving bytes `counts` keeps.
fn rows_lined_up_by<'a>(
    rows: &[Vec<Row<'a>>; 2],
    labels: &PaintedLabels,
    matched: &[(usize, usize)],
    counts: impl Fn(u8) -> bool,
) -> Vec<([Row<'a>; 2], [Vec<usize>; 2])> {
    let mut paired = Vec::new();
    let mut previous = (0usize, 0usize);
    let ends = matched
        .iter()
        .copied()
        .chain(std::iter::once((rows[0].len(), rows[1].len())));
    for (before_end, after_end) in ends {
        let mut next_after = previous.1;
        for before_row in &rows[0][previous.0..before_end] {
            let survivors = surviving_columns(*before_row, &labels[0]);
            if survivors.is_empty() {
                continue;
            }
            let text: Vec<u8> = survivors
                .iter()
                .map(|&c| before_row.text[c])
                .filter(|&byte| counts(byte))
                .collect();
            for (offset, after_row) in rows[1][next_after..after_end].iter().enumerate() {
                let theirs = surviving_columns(*after_row, &labels[1]);
                // A row with nothing surviving is new, not the counterpart of one whose survivors
                // hold no counted byte: `{1, 1},` inserted whole is not `{width, height},`, whose
                // `{`, `, ` and `},` survive (settings-example-c, after row 34).
                if theirs.is_empty() {
                    continue;
                }
                if theirs
                    .iter()
                    .map(|&c| after_row.text[c])
                    .filter(|&byte| counts(byte))
                    .eq(text.iter().copied())
                {
                    paired.push(([*before_row, *after_row], [survivors, theirs]));
                    next_after += offset + 1;
                    break;
                }
            }
        }
        previous = (before_end + 1, after_end + 1);
    }
    paired
}

/// **Invariant 30.** In a painting named for `Extended`, the spacing right before an edit inside a
/// line goes with the edit exactly when the edit changed how much spacing is there.
///
/// The rows are lined up by what survives on them (see [`rows_lined_up_by_survivors`]), and each
/// stretch between two surviving characters is compared with the same stretch on the other side.
/// Where one side's stretch holds an edit (something painted and visible):
///
/// * **Nothing visible on the other side** - an insertion, a deletion, or where a moved token
///   lands: the edit changed the spacing if the two stretches hold different amounts of it.
///   `pub fn` -> `pub async fn` goes from one space to two, so ` async` is painted, its space
///   included; `foo(a)` -> `foo(a, b)` has no space before `,` to paint.
/// * **An edit on both sides** - a replacement or an update: only the spacing right before each
///   edit is compared. `= foo` -> `= bar` keeps its one space, which stays unpainted. Where the
///   stretches' spacing differs as a whole - a word added or removed beside the edit - the space
///   right before the edit may also be painted with it, as the space belongs to what follows it
///   (`let largest` -> `let mut biggest`: ` largest`/` biggest` updated, ` mut` added).
/// * **At the start of the row**: the indentation is compared, and a change is painted from column
///   0 (`Delete` before, `Insert` after) rather than next to the token. Unchanged indentation stays
///   unpainted, however the row's first token changed - unless that first token is a move or an
///   update, whose indentation it may carry along painted `Move`/`Update` (a re-indented line
///   whose first token was edited, java-defects4j-jacksondatabind-17-objectmapper: `||` -> `&&`
///   with the 24 shared indent spaces matched across).
///
/// A change of `n` spaces paints the `n` next to the edit, with the edit's own label - or with the
/// addition/removal the space itself is on that side (`Insert` after, `Delete` before), when the
/// edit is a move and the space did not travel with it (css-wordpress-reformat: the space before a
/// moved `{` goes 0 -> 1 and is painted `Insert`). The rest of the spacing stays unpainted. A
/// moved token may take its space along whether or not the spacing
/// changed: the space can travel with it, painted `Move` when it is byte-identical and `Update`
/// when only its kind changed (tabs to spaces - a `Match` between unlike whitespace is always an
/// `Update`, never a `Move`, so both labels mean "the move carries its space"). At the start of
/// a row an updated first token carries its indentation the same way: `Update` and `Move` are
/// compatible there, the indentation is the line's, not the token's. The space also
/// follows the token on the *other* side of a move: where the paired row's edit is a `Move`, the
/// spacing here painted with this side's own label - the move's `Delete` shadow on the before side,
/// its `Insert` shadow on the after side - is right however the two counts compare, because the
/// move paints the space over there (`if !is_conn_not_default` deleted on the before row where
/// `self.handler` moved in on the after row). At the start of a row whose first edit is a move, the
/// indentation painted with the side's own addition/removal label is the move's shadow too: the
/// moved token took one space of the indentation inside its span, the rest of the change is the
/// addition/removal itself (cpp-mongodb-mongo-use-auto row 171). On a tab-indented row the kept
/// tabs may also go with the first edit painted with its label: the painting differentiates the
/// added spaces from the kept tabs, the byte count does not (c-linux-small-bugfix).
///
/// Spacing on the other side that a `Match` ties to another place on this row is not counted
/// there: it is that place's spacing, not this point's. `{ |d| f(d) }` -> `{ f(it) }`, with ` f(`
/// matched to the space after `|d|`, leaves nothing after `{` for the space before `|d|`, which
/// goes with the deletion. A space a match takes to another row still counts: the row's own
/// spacing is what is compared, and a token moved off it leaves its place behind.
///
/// Only paintings named for `Extended`: a lone painting asserts its rendering is unambiguous, not
/// that it follows `Extended`'s conventions (as for invariant 5).
fn spaces_before_edits_follow_their_count(
    mapping: &super::HumanMapping,
    before: &Code,
    after: &Code,
) -> Result<Vec<GroundTruthViolation>> {
    if mapping.text_mappings.len() < 2 {
        return Ok(Vec::new());
    }
    let paintings = paintings_with_labels(mapping, before, after, RenderOptions::EXTENDED)?;
    let partners: Vec<SpacingPartners> = paintings
        .iter()
        .map(|(name, _)| {
            mapping
                .text_mappings
                .iter()
                .find(|named| named.name == *name)
                .map(|named| matched_spacing(named, before, after))
                .unwrap_or_default()
        })
        .collect();
    Ok(spaces_before_edits_follow_their_count_in(
        &paintings, &partners, before, after,
    ))
}

/// For each side, the spacing bytes a `Match` pairs one to one with a byte of the other side:
/// file offset to the partner's file offset.
pub(crate) type SpacingPartners = [HashMap<usize, usize>; 2];

/// [`SpacingPartners`] of one painting. Only a `Match` of one span a side with the same text pairs
/// byte for byte; an N:M or an updating match leaves which byte is which open, and pairs nothing.
fn matched_spacing(named: &NamedTextMapping, before: &Code, after: &Code) -> SpacingPartners {
    let mut partners = SpacingPartners::default();
    for entry in &named.mapping.entries {
        let ([before_span], [after_span]) = (&entry.before[..], &entry.after[..]) else {
            continue;
        };
        let offsets = |contents: &str, span: HumanTextSpan| {
            Some(
                super::byte_offset(contents, span.start_row, span.start_column)?
                    ..super::byte_offset(contents, span.end_row, span.end_column)?,
            )
        };
        let (Some(ours), Some(theirs)) = (
            offsets(&before.contents, *before_span),
            offsets(&after.contents, *after_span),
        ) else {
            continue;
        };
        let texts = [
            before.contents.as_bytes().get(ours.clone()),
            after.contents.as_bytes().get(theirs.clone()),
        ];
        let (Some(text), true) = (texts[0], texts[0] == texts[1]) else {
            continue;
        };
        for k in (0..text.len()).filter(|&k| is_spacing(text[k])) {
            partners[0].insert(ours.start + k, theirs.start + k);
            partners[1].insert(theirs.start + k, ours.start + k);
        }
    }
    partners
}

/// [`spaces_before_edits_follow_their_count`] over paintings already projected to labels, so a
/// census can hold omnidiff's own rendering to the rule. `partners` runs alongside `paintings`;
/// a painting without an entry there (a rendering has no matches to read) pairs no spacing.
pub(crate) fn spaces_before_edits_follow_their_count_in(
    paintings: &[(&str, PaintedLabels)],
    partners: &[SpacingPartners],
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    if paintings.is_empty() {
        return Vec::new();
    }
    let no_partners = SpacingPartners::default();
    let Some(core) =
        crate::diff::text::line_diff_core(&before.contents, &after.contents, ROW_LINE_UP_MAX_EDIT)
    else {
        return Vec::new();
    };
    let rows = [
        rows_without_cr(&before.contents),
        rows_without_cr(&after.contents),
    ];
    let label_name = |label: TextLabel| label_word(Some(label));

    let mut violations = Vec::new();
    for (painting, (name, labels)) in paintings.iter().enumerate() {
        let partners = partners.get(painting).unwrap_or(&no_partners);
        for (pair, survivors) in rows_lined_up_by_survivors(&rows, labels, &core.pairs) {
            // Each side's stretches: before the first survivor, between survivors, after the last.
            let stretches = |side: usize| -> Vec<(usize, usize)> {
                let columns = &survivors[side];
                std::iter::once(0)
                    .chain(columns.iter().map(|&c| c + 1))
                    .zip(
                        columns
                            .iter()
                            .copied()
                            .chain(std::iter::once(pair[side].text.len())),
                    )
                    .collect()
            };
            let stretches = [stretches(0), stretches(1)];
            for (index, (ours_before, ours_after)) in
                stretches[0].iter().zip(&stretches[1]).enumerate()
            {
                let both = [*ours_before, *ours_after];
                for side in 0..2 {
                    let row = pair[side];
                    let other = pair[1 - side];
                    let (start, end) = both[side];
                    let (other_start, other_end) = both[1 - side];
                    let Some(edit) = (start..end).find(|&c| !is_spacing(row.text[c])) else {
                        continue;
                    };
                    let Some(label) = labels[side][row.start + edit] else {
                        continue;
                    };
                    let leading =
                        |row: Row| row.text.iter().take_while(|&&b| is_spacing(b)).count();
                    let at_row_start = index == 0;
                    let other_edit = (other_start..other_end).find(|&c| !is_spacing(other.text[c]));
                    let other_label = other_edit.and_then(|c| labels[1 - side][other.start + c]);
                    // A spacing byte a match ties to another place on its own pair of rows: that
                    // place's spacing, not this point's (see the doc comment).
                    let elsewhere = |side_of: usize, at: usize, here: std::ops::Range<usize>| {
                        let (this, that) = if side_of == side {
                            (row, other)
                        } else {
                            (other, row)
                        };
                        let that_row = that.start..that.start + that.text.len();
                        partners[side_of]
                            .get(&(this.start + at))
                            .is_some_and(|p| that_row.contains(p) && !here.contains(p))
                    };
                    let other_here =
                        other.start + other_start..other.start + other_edit.unwrap_or(other_end);
                    let ours_here = row.start + start..row.start + edit;
                    // What a spacing byte added on this side reads as: removed before, added
                    // after. The count-changed spacing next to an edit may carry the edit's own
                    // label (a moved token takes its space along) or this one - the space itself
                    // is the addition or removal (css-wordpress-reformat: the space before a
                    // moved `{` goes 0 -> 1 and is painted `Insert`).
                    let own_added = if side == 0 {
                        TextLabel::Delete
                    } else {
                        TextLabel::Insert
                    };
                    // `matched`: whether spacing a match takes elsewhere is set aside, on both
                    // sides. The rule holds if it holds either way, so reading the matches only
                    // ever excuses a painting.
                    let spacing_in = |row: Row, (from, to): (usize, usize)| {
                        (from..to).filter(|&c| is_spacing(row.text[c])).count()
                    };
                    let word_added_beside = !at_row_start
                        && other_edit.is_some()
                        && spacing_in(row, (start, end))
                            != spacing_in(other, (other_start, other_end));
                    let judge = |matched: bool| {
                        let ours_counts =
                            |c: usize| !(matched && elsewhere(side, c, other_here.clone()));
                        let theirs_counts =
                            |c: usize| !(matched && elsewhere(1 - side, c, ours_here.clone()));
                        let (ours, theirs, wanted, wanted_label) = if at_row_start {
                            let (ours, theirs) = (leading(row), leading(other));
                            let changed = ours.saturating_sub(theirs);
                            (ours, theirs, 0..changed, own_added)
                        } else {
                            let (ours, theirs) = match other_edit {
                                Some(other_edit) => (
                                    (start..edit).filter(|&c| ours_counts(c)).count(),
                                    (other_start..other_edit)
                                        .filter(|&c| theirs_counts(c))
                                        .count(),
                                ),
                                None => (
                                    (start..end)
                                        .filter(|&c| is_spacing(row.text[c]) && ours_counts(c))
                                        .count(),
                                    (other_start..other_end)
                                        .filter(|&c| theirs_counts(c))
                                        .count(),
                                ),
                            };
                            let changed = ours.saturating_sub(theirs).min(edit - start);
                            (ours, theirs, edit - changed..edit, label)
                        };
                        let wrong: Vec<usize> = (start..edit)
                            .filter(|&c| ours_counts(c))
                            .filter(|&c| {
                                let painted = labels[side][row.start + c];
                                // A moved token takes its space along however that space is
                                // painted: `Move` when it is byte-identical, `Update` when only
                                // its kind changed (tabs to spaces) - a `Match` between unlike
                                // whitespace can never resolve to `Move`, so without this the
                                // exception is unsatisfiable exactly when the indent changed
                                // kind (gohugoio-hugo-enclose-table-with-div-and-add-thead-tbody).
                                // At the start of a row an update carries its indentation the
                                // same way: the line was re-indented and its first token edited,
                                // and the shared spacing painted `Move`/`Update` with it goes
                                // along (java-defects4j-jacksondatabind-17-objectmapper row 180:
                                // `||` -> `&&` update, the 24 shared indent spaces matched across).
                                let carries_its_space = label == TextLabel::Move
                                    || (at_row_start && label == TextLabel::Update);
                                if carries_its_space
                                    && matches!(
                                        painted,
                                        Some(TextLabel::Move) | Some(TextLabel::Update)
                                    )
                                {
                                    return false;
                                }
                                // The edit across from this one is a move, and the space follows
                                // the token after it: painted with this side's own label - the
                                // move's `Delete` shadow before, its `Insert` shadow after - it
                                // goes with that token however the counts compare
                                // (rust-rustdesk-rustdesk-actual-logic-change-in-io-loop-medium-sized-file:
                                // ` !is_conn_not_default` deleted where `self.handler` moved in).
                                if other_label == Some(TextLabel::Move) && painted == Some(label) {
                                    return false;
                                }
                                // A word added or removed beside the edit changed the stretch's
                                // spacing, and the edit may own the space before it: the space
                                // goes with what follows it (settings-example-rust: `let
                                // largest` -> `let mut biggest` paints ` mut` added and
                                // ` largest`/` biggest` updated, each with its space).
                                if word_added_beside && painted == Some(label) {
                                    return false;
                                }
                                // At the start of a row, the indentation painted with this side's
                                // own addition/removal label is the shadow of a move whose span
                                // took one space of it along: the rest of the changed indentation
                                // is the addition/removal itself (cpp-mongodb-mongo-use-auto row
                                // 171: 12 -> 64 spaces, 11 painted `Delete` before, 63 `Insert`
                                // after, the twelfth space riding the `Move`). On a tab-indented
                                // row the kept tabs may also go with the first edit painted with
                                // its label: the painting differentiates the added spaces from
                                // the kept tabs, the byte count does not (c-linux-small-bugfix:
                                // `\t\telse ` painted `Insert` beside an unchanged 2-tab indent).
                                if at_row_start
                                    && painted == Some(own_added)
                                    && (label == TextLabel::Move
                                        || row.text[start..edit].contains(&b'\t'))
                                {
                                    return false;
                                }
                                if wanted.contains(&c) {
                                    painted != Some(wanted_label) && painted != Some(own_added)
                                } else {
                                    painted.is_some()
                                }
                            })
                            .collect();
                        (ours, theirs, wanted, wanted_label, wrong)
                    };
                    let (ours, theirs, wanted, wanted_label, wrong) = judge(false);
                    if wrong.is_empty() || (!at_row_start && judge(true).4.is_empty()) {
                        continue;
                    }
                    let (Some(&first), Some(&last)) = (wrong.first(), wrong.last()) else {
                        continue;
                    };
                    let text: String = String::from_utf8_lossy(&row.text[edit..end])
                        .trim_end()
                        .chars()
                        .take(40)
                        .collect();
                    let expected = if wanted.is_empty() {
                        "its spacing stays unpainted".to_string()
                    } else if at_row_start {
                        format!(
                            "the first {} byte(s) of the row are painted {}",
                            wanted.len(),
                            label_name(wanted_label)
                        )
                    } else if wanted_label == own_added {
                        format!(
                            "the {} byte(s) of spacing next to it are painted {}",
                            wanted.len(),
                            label_name(wanted_label)
                        )
                    } else {
                        format!(
                            "the {} byte(s) of spacing next to it are painted {} or {}",
                            wanted.len(),
                            label_name(wanted_label),
                            label_name(own_added)
                        )
                    };
                    let place = if at_row_start { "starts with" } else { "holds" };
                    let what = if at_row_start {
                        "indentation"
                    } else {
                        "spacing at that point"
                    };
                    // Counted before -> after, whichever side the edit is on.
                    let (from, to) = if side == 0 {
                        (ours, theirs)
                    } else {
                        (theirs, ours)
                    };
                    violations.push(GroundTruthViolation::new(
                        30,
                        Some(name),
                        format!(
                            "painting '{name}' {} row {} {place} the {} `{text}`, and the {what} \
                             went from {from} to {to}, so {expected} - {} byte(s) of it are \
                             not",
                            side_name(side),
                            row.index + 1,
                            label_name(label),
                            wrong.len(),
                        ),
                        vec![site_on_row(side, row.index, first, last + 1)],
                    ));
                }
            }
        }
    }
    violations
}

// ─────────────────────────────────────────────────────────────────────────────────────────────
// Invariant 31: a changed part is painted whole, and no further than its separator
// ─────────────────────────────────────────────────────────────────────────────────────────────

/// What a row is made of, for invariant 31: parts (letters, digits, `_`, any non-ASCII byte, and
/// escape sequences, which belong to the word they sit in), runs of spacing, and every other byte
/// on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PieceKind {
    Part,
    Spacing,
    Other,
}

#[derive(Debug, Clone, Copy)]
struct Piece {
    start: usize,
    end: usize,
    kind: PieceKind,
}

fn pieces_of(text: &[u8]) -> Vec<Piece> {
    let is_part = is_part_byte;
    let mut pieces = Vec::new();
    let mut at = 0usize;
    while at < text.len() {
        let start = at;
        let kind = if is_part(text[at]) || (text[at] == b'\\' && at + 1 < text.len()) {
            while at < text.len() {
                if text[at] == b'\\' && at + 1 < text.len() {
                    at += 2;
                } else if is_part(text[at]) {
                    at += 1;
                } else {
                    break;
                }
            }
            PieceKind::Part
        } else if is_spacing(text[at]) {
            while at < text.len() && is_spacing(text[at]) {
                at += 1;
            }
            PieceKind::Spacing
        } else {
            at += 1;
            PieceKind::Other
        };
        pieces.push(Piece {
            start,
            end: at,
            kind,
        });
    }
    pieces
}

fn is_part_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80
}

/// The longest common subsequence of two rows' surviving characters, as the columns that pair up:
/// what survives on both sides. `None` for rows too long to compare that way.
fn survivors_in_common(pair: [Row; 2], survivors: &[Vec<usize>; 2]) -> Option<[Vec<usize>; 2]> {
    let (ours, theirs) = (&survivors[0], &survivors[1]);
    let bytes = |side: usize, columns: &[usize], i: usize| pair[side].text[columns[i]];
    if ours.len() == theirs.len()
        && (0..ours.len()).all(|i| bytes(0, ours, i) == bytes(1, theirs, i))
    {
        return Some(survivors.clone());
    }
    if ours.len().saturating_mul(theirs.len()) > 4_000_000 {
        return None;
    }
    let width = theirs.len() + 1;
    let mut longest = vec![0u32; (ours.len() + 1) * width];
    for i in (0..ours.len()).rev() {
        for j in (0..theirs.len()).rev() {
            longest[i * width + j] = if bytes(0, ours, i) == bytes(1, theirs, j) {
                longest[(i + 1) * width + j + 1] + 1
            } else {
                longest[(i + 1) * width + j].max(longest[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0usize, 0usize);
    let mut common = [Vec::new(), Vec::new()];
    while i < ours.len() && j < theirs.len() {
        if bytes(0, ours, i) == bytes(1, theirs, j) {
            common[0].push(ours[i]);
            common[1].push(theirs[j]);
            (i, j) = (i + 1, j + 1);
        } else if longest[(i + 1) * width + j] >= longest[i * width + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    Some(common)
}

/// A quote or bracket: the end of a sequence, never a separator inside one.
fn ends_a_sequence(byte: u8) -> bool {
    b"\"'`()[]{}<>".contains(&byte)
}

/// Whether the byte at `index` ends a sequence - a quote or bracket, but not the braces of a
/// `${...}` parameter expansion. Those braces belong to the word (`${provider}` is one unit), so
/// the `,` after its `}` is an ordinary separator inside the string around it, not the start of a
/// new sequence (shellscript-ansible-ansible-add-variable-and-string-expansion, after row 88).
fn ends_a_sequence_at(text: &[u8], index: usize) -> bool {
    match text[index] {
        b'{' => index == 0 || text[index - 1] != b'$',
        b'}' => {
            let mut depth = 0usize;
            let mut i = index;
            while i > 0 {
                i -= 1;
                match text[i] {
                    b'}' => depth += 1,
                    b'{' => {
                        if depth == 0 {
                            return i == 0 || text[i - 1] != b'$';
                        }
                        depth -= 1;
                    }
                    _ => {}
                }
            }
            true
        }
        byte => ends_a_sequence(byte),
    }
}

/// Whether the separator piece at `index` is a date's `/` or a time's `:`, between two numbers
/// (`2022/04/06`, `10:07:32`). It belongs to the number after it.
fn joins_a_date_or_time(text: &[u8], pieces: &[Piece], index: usize) -> bool {
    let number = |i: Option<usize>| {
        i.and_then(|i| pieces.get(i)).is_some_and(|piece| {
            piece.kind == PieceKind::Part
                && text[piece.start..piece.end].iter().all(u8::is_ascii_digit)
        })
    };
    let piece = pieces[index];
    piece.kind == PieceKind::Other
        && b"/:".contains(&text[piece.start])
        && number(index.checked_sub(1))
        && number(Some(index + 1))
}

/// The piece index of the part nearest `index` on its left (`right = false`) or right, when only
/// spacing lies between - a date's parts are adjacent up to spaces.
fn adjacent_part(pieces: &[Piece], index: usize, right: bool) -> Option<usize> {
    if right {
        let mut j = index + 1;
        while let Some(piece) = pieces.get(j) {
            match piece.kind {
                PieceKind::Part => return Some(j),
                PieceKind::Spacing => j += 1,
                PieceKind::Other => return None,
            }
        }
        None
    } else {
        let mut j = index;
        while j > 0 {
            j -= 1;
            match pieces[j].kind {
                PieceKind::Part => return Some(j),
                PieceKind::Spacing => {}
                PieceKind::Other => return None,
            }
        }
        None
    }
}

/// English month names, abbreviated and full, lowercased - `May 20, 2024` spells the month.
const MONTH_NAMES: &[&str] = &[
    "jan",
    "january",
    "feb",
    "february",
    "mar",
    "march",
    "apr",
    "april",
    "may",
    "jun",
    "june",
    "jul",
    "july",
    "aug",
    "august",
    "sep",
    "september",
    "oct",
    "october",
    "nov",
    "november",
    "dec",
    "december",
];

/// Whether the separator piece at `index` is a month-name date's `,` (`May 20, 2024`,
/// `Jan 06, 2025`): a 1-2 digit day before it, a month name before that, a 4-digit year after it.
/// The comma belongs to the date, not to the sentence around it.
fn joins_a_month_name_date(text: &[u8], pieces: &[Piece], index: usize) -> bool {
    let Some(piece) = pieces.get(index) else {
        return false;
    };
    if piece.kind != PieceKind::Other || text.get(piece.start) != Some(&b',') {
        return false;
    }
    let Some(day) = adjacent_part(pieces, index, false) else {
        return false;
    };
    let Some(month) = adjacent_part(pieces, day, false) else {
        return false;
    };
    let Some(year) = adjacent_part(pieces, index, true) else {
        return false;
    };
    let digits = |i: usize, lengths: std::ops::RangeInclusive<usize>| {
        let piece = &pieces[i];
        let text = &text[piece.start..piece.end];
        lengths.contains(&text.len()) && text.iter().all(u8::is_ascii_digit)
    };
    let month = {
        let piece = &pieces[month];
        String::from_utf8_lossy(&text[piece.start..piece.end]).to_lowercase()
    };
    digits(day, 1..=2) && MONTH_NAMES.contains(&month.as_str()) && digits(year, 4..=4)
}

/// Whether the part at `offset` is one invariant 31 judges: inside a comment or a string, or a
/// number. Code identifiers are invariant 16's. Without a grammar everything is text, so it is.
fn part_in_scope(code: &Code, offset: usize, text: &[u8]) -> bool {
    let Some(tree) = code.ast.as_ref() else {
        return true;
    };
    if text.iter().all(u8::is_ascii_digit) {
        return true;
    }
    let mut node = tree
        .root_node()
        .descendant_for_byte_range(offset, offset + 1);
    while let Some(current) = node {
        let kind = current.kind();
        if [
            "comment", "string", "heredoc", "number", "integer", "float", "decimal",
        ]
        .iter()
        .any(|word| kind.contains(word))
        {
            return true;
        }
        node = current.parent();
    }
    false
}

/// **Invariant 31.** In a painting named for `Extended`, a number, a version part, or a word of a
/// comment or string that changed is painted whole, and no further than the separator beside it:
/// `7.0-alpha-61516` -> `…61517` paints `61516`, not `6`, and not `-61516`.
///
/// * **A part replaced in place** has every byte painted.
/// * **An unchanged separator beside it** (any byte that is not a part, spacing, a quote or a
///   bracket) stays unpainted - unless it sits between two changed parts, where it goes with the
///   one on its right: `1.0.2` -> `1.1.3` paints `0` and `.2`. A separator painted `Move` beside a
///   single change is the move's, not the edit's, and passes.
/// * **A date's `/` or a time's `:`** between two numbers always goes with the number on its
///   right: `2022/04/06 10:07:32` -> `2022/09/15 08:43:20` paints `/04`, `/06`, `10`, `:07` and
///   `:32`, and `10:07` -> `10:08` paints `:07`. **A month-name date's `,`** (`May 20, 2024` ->
///   `Jan 06, 2025`) goes with the year on its right the same way, when day and year both changed.
/// * **A part inserted or deleted inside a sequence** (a stretch without spacing) takes the
///   separator on its left - `1.2` -> `1.2.3` inserts `.3` - or, at the very start of the
///   sequence, the one on its right: `2.3` -> `1.2.3` inserts `1.`. It may instead be painted as
///   a change of its whole sequence: one `Update` over the sequence it sits in and over what that
///   stands against on the other side, `<json.h>` -> `<json/json.h>` painted as a changed path.
///   The braces of a `${...}` parameter expansion do not end a sequence: `"${provider}"` is one
///   word inside the string around it, so the `,` after its `}` is an ordinary separator there
///   (`"...${provider}"` gaining `,powershell=${powershell}` inserts that whole run). The run's
///   place is not slid across a quote or bracket either - quotes pair up, so the `"` beside the
///   run belongs to the sequence on the other side of it (`"...get"` gaining
///   `,"signatureNext":"Parser::parseListItem"` inserts the run exactly as it stands).
///
/// The parts are lined up across the two rows by what the painting leaves in place, as for
/// invariant 30 ([`rows_lined_up_by_survivors`]); a painted stretch is widened to whole parts, and
/// within it the two sides are compared piece by piece once their common start and end are set
/// aside. Stretches that do not compare that simply (a rewrite) are not judged. Every painting
/// `Extended` answers to, a lone one included: a single painting is graded
/// against `Extended` too, and `RenderOptions::whole_word_updates` paints the whole part there.
/// A lone painting named `Minimal` answers only to `Minimal` and is not judged.
fn changed_parts_are_painted_whole(
    mapping: &super::HumanMapping,
    before: &Code,
    after: &Code,
) -> Result<Vec<GroundTruthViolation>> {
    let paintings = paintings_with_labels(mapping, before, after, RenderOptions::EXTENDED)?;
    if paintings.is_empty() {
        return Ok(Vec::new());
    }
    let Some(core) =
        crate::diff::text::line_diff_core(&before.contents, &after.contents, ROW_LINE_UP_MAX_EDIT)
    else {
        return Ok(Vec::new());
    };
    let rows = [
        rows_without_cr(&before.contents),
        rows_without_cr(&after.contents),
    ];
    let codes = [before, after];
    let mut violations = Vec::new();
    for (name, labels) in &paintings {
        // Rows pair by their surviving parts: a separator the painting leaves unpainted where it
        // was inserted or deleted survives on one side only, which is what this rule judges.
        let lined_up = rows_lined_up_by(&rows, labels, &core.pairs, is_part_byte);
        for (pair, all_survivors) in lined_up {
            let Some(survivors) = survivors_in_common(pair, &all_survivors) else {
                continue;
            };
            let pieces = [pieces_of(pair[0].text), pieces_of(pair[1].text)];
            let label_at = |side: usize, column: usize| labels[side][pair[side].start + column];
            let count = survivors[0].len();
            // The bytes of gaps `low..=high` and the survivors between them, on one side.
            let extent = |side: usize, low: usize, high: usize| -> (usize, usize) {
                let start = if low == 0 {
                    0
                } else {
                    survivors[side][low - 1] + 1
                };
                let end = if high == count {
                    pair[side].text.len()
                } else {
                    survivors[side][high]
                };
                (start, end)
            };
            // The gap a column falls in, or the survivor it is (`Err`).
            let gap_of = |side: usize, column: usize| -> Result<usize, usize> {
                survivors[side].binary_search(&column)
            };
            let painted_gap = |gap: usize| {
                (0..2).any(|side| {
                    let (start, end) = extent(side, gap, gap);
                    (start..end)
                        .any(|c| !is_spacing(pair[side].text[c]) && label_at(side, c).is_some())
                })
            };

            // Units: runs of gaps widened until each side's stretch holds whole parts.
            let mut units: Vec<(usize, usize)> = Vec::new();
            let mut gap = 0usize;
            while gap <= count {
                if !painted_gap(gap) {
                    gap += 1;
                    continue;
                }
                let (mut low, mut high) = (gap, gap);
                loop {
                    let (mut new_low, mut new_high) = (low, high);
                    for (side, side_pieces) in pieces.iter().enumerate() {
                        let (start, end) = extent(side, low, high);
                        for piece in side_pieces.iter().filter(|piece| {
                            piece.kind == PieceKind::Part
                                && piece.start <= end
                                && start <= piece.end
                                && (piece.start < end || start < piece.end || start == end)
                        }) {
                            for column in [piece.start, piece.end - 1] {
                                let gap = match gap_of(side, column) {
                                    Ok(survivor) if column == piece.start => survivor,
                                    Ok(survivor) => survivor + 1,
                                    Err(gap) => gap,
                                };
                                new_low = new_low.min(gap);
                                new_high = new_high.max(gap);
                            }
                        }
                    }
                    if (new_low, new_high) == (low, high) {
                        break;
                    }
                    (low, high) = (new_low, new_high);
                }
                match units.last_mut() {
                    Some(last) if last.1 >= low => last.1 = last.1.max(high),
                    _ => units.push((low, high)),
                }
                gap = high + 1;
            }

            // What changed, as piece indices per side.
            let mut replaced: [Vec<usize>; 2] = [Vec::new(), Vec::new()];
            // An inserted or deleted run as piece indices, with the unit (gaps `low..=high`) it
            // was found in.
            type Run = (usize, usize, (usize, usize));
            let mut removed: [Vec<Run>; 2] = [Vec::new(), Vec::new()];
            for &(low, high) in &units {
                let within: [Vec<usize>; 2] = std::array::from_fn(|side| {
                    let (start, end) = extent(side, low, high);
                    (0..pieces[side].len())
                        .filter(|&i| pieces[side][i].start >= start && pieces[side][i].end <= end)
                        .collect()
                });
                let text = |side: usize, i: usize| {
                    &pair[side].text[pieces[side][i].start..pieces[side][i].end]
                };
                let (mut head, mut tail) = (0usize, 0usize);
                while head < within[0].len().min(within[1].len())
                    && text(0, within[0][head]) == text(1, within[1][head])
                {
                    head += 1;
                }
                while tail < within[0].len().min(within[1].len()) - head
                    && text(0, within[0][within[0].len() - 1 - tail])
                        == text(1, within[1][within[1].len() - 1 - tail])
                {
                    tail += 1;
                }
                let middle: [&[usize]; 2] =
                    std::array::from_fn(|side| &within[side][head..within[side].len() - tail]);
                let same_shape = middle[0].len() == middle[1].len()
                    && middle[0].iter().zip(middle[1]).all(|(&ours, &theirs)| {
                        let (a, b) = (pieces[0][ours], pieces[1][theirs]);
                        a.kind == b.kind
                            && (a.kind == PieceKind::Part || text(0, ours) == text(1, theirs))
                    });
                if same_shape {
                    for (&ours, &theirs) in middle[0].iter().zip(middle[1]) {
                        if pieces[0][ours].kind == PieceKind::Part
                            && text(0, ours) != text(1, theirs)
                        {
                            replaced[0].push(ours);
                            replaced[1].push(theirs);
                        }
                    }
                } else {
                    for side in 0..2 {
                        let run = middle[side];
                        let whole_run = !run.is_empty()
                            && middle[1 - side].is_empty()
                            && run.windows(2).all(|w| w[1] == w[0] + 1)
                            && run
                                .iter()
                                .all(|&i| pieces[side][i].kind != PieceKind::Spacing)
                            && run.iter().any(|&i| pieces[side][i].kind == PieceKind::Part);
                        if whole_run {
                            removed[side].push((run[0], run[run.len() - 1] + 1, (low, high)));
                        }
                    }
                }
            }

            let piece_text = |side: usize, i: usize| {
                String::from_utf8_lossy(
                    &pair[side].text[pieces[side][i].start..pieces[side][i].end],
                )
                .chars()
                .take(40)
                .collect::<String>()
            };
            let mut report = |side: usize, start: usize, end: usize, message: String| {
                violations.push(GroundTruthViolation::new(
                    31,
                    Some(name),
                    format!(
                        "painting '{name}' {} row {} {message}",
                        side_name(side),
                        pair[side].index + 1
                    ),
                    vec![site_on_row(side, pair[side].index, start, end)],
                ));
            };
            for side in 0..2 {
                let in_scope = |i: usize| {
                    let piece = pieces[side][i];
                    part_in_scope(
                        codes[side],
                        pair[side].start + piece.start,
                        &pair[side].text[piece.start..piece.end],
                    )
                };
                for (index, &i) in replaced[side].iter().enumerate() {
                    if !in_scope(i) {
                        continue;
                    }
                    let piece = pieces[side][i];
                    let unpainted = (piece.start..piece.end)
                        .filter(|&c| label_at(side, c).is_none())
                        .count();
                    if unpainted > 0 {
                        report(
                            side,
                            piece.start,
                            piece.end,
                            format!(
                                "leaves {unpainted} of the {} byte(s) of `{}` unpainted, which \
                                 becomes `{}` - Extended paints a changed part whole",
                                piece.end - piece.start,
                                piece_text(side, i),
                                piece_text(1 - side, replaced[1 - side][index]),
                            ),
                        );
                    }
                    let changed = |j: usize| replaced[side].contains(&j);
                    for neighbour in [i.checked_sub(1), Some(i + 1)].into_iter().flatten() {
                        let Some(separator) = pieces[side].get(neighbour) else {
                            continue;
                        };
                        if separator.kind != PieceKind::Other
                            || ends_a_sequence(pair[side].text[separator.start])
                        {
                            continue;
                        }
                        let date_or_time =
                            joins_a_date_or_time(pair[side].text, &pieces[side], neighbour);
                        // A month-name date's `,` (`May 20, 2024`) is part of the date, not a
                        // sentence separator: painted with the whole date or left bare, neither
                        // is a violation (vimscript-neovim-neovim-small-change paints `Sep 21` and
                        // `2021` apart, the add-two-functions fixture paints `May 20, 2024` whole).
                        if joins_a_month_name_date(pair[side].text, &pieces[side], neighbour) {
                            continue;
                        }
                        let between =
                            neighbour > 0 && changed(neighbour - 1) && changed(neighbour + 1);
                        // Between two changed parts, judged once, from the right-hand one.
                        if between && neighbour == i + 1 {
                            continue;
                        }
                        let got = label_at(side, separator.start);
                        let goes_with_part = between || (date_or_time && neighbour + 1 == i);
                        let wanted = if goes_with_part {
                            label_at(side, pieces[side][neighbour + 1].start)
                        } else {
                            None
                        };
                        if got == wanted || (!goes_with_part && got == Some(TextLabel::Move)) {
                            continue;
                        }
                        let shown = char::from(pair[side].text[separator.start]);
                        let message = if date_or_time && neighbour + 1 == i {
                            format!(
                                "paints the `{shown}` before the changed `{}` {}, but a date's \
                                 `/` or a time's `:` goes with the number on its right ({})",
                                piece_text(side, i),
                                label_word(got),
                                label_word(wanted),
                            )
                        } else if between {
                            format!(
                                "paints the `{shown}` between the changed `{}` and `{}` {}, but a \
                                 separator between two changed parts goes with the one on its \
                                 right ({})",
                                piece_text(side, neighbour - 1),
                                piece_text(side, neighbour + 1),
                                label_word(got),
                                label_word(wanted),
                            )
                        } else {
                            format!(
                                "paints the unchanged `{shown}` beside the changed `{}` {} - \
                                 Extended stops at the separator",
                                piece_text(side, i),
                                label_word(got),
                            )
                        };
                        report(side, separator.start, separator.end, message);
                    }
                }
                for &(first, end, (low, high)) in &removed[side] {
                    let Some(part) =
                        (first..end).find(|&i| pieces[side][i].kind == PieceKind::Part)
                    else {
                        continue;
                    };
                    if !in_scope(part) {
                        continue;
                    }
                    let text = pair[side].text;
                    let separator = |byte: u8| {
                        !is_part_byte(byte) && !is_spacing(byte) && !ends_a_sequence(byte)
                    };
                    let at_start = |start: usize| {
                        start == 0
                            || is_spacing(text[start - 1])
                            || ends_a_sequence_at(text, start - 1)
                    };
                    let found = (pieces[side][first].start, pieces[side][end - 1].end);
                    // Or the whole sequence is read as replaced: one `Update` over every byte of
                    // the sequence the run sits in, and over the stretch it stands against on the
                    // other side - `<json.h>` -> `<json/json.h>` painted as a path that changed
                    // (c-microsoft-terminal-change-import-path).
                    let in_sequence = |byte: u8| !is_spacing(byte) && !ends_a_sequence(byte);
                    let mut sequence = found;
                    while sequence.0 > 0 && in_sequence(text[sequence.0 - 1]) {
                        sequence.0 -= 1;
                    }
                    while sequence.1 < text.len() && in_sequence(text[sequence.1]) {
                        sequence.1 += 1;
                    }
                    let (other_start, other_end) = extent(1 - side, low, high);
                    let other_bytes: Vec<usize> = (other_start..other_end)
                        .filter(|&c| !is_spacing(pair[1 - side].text[c]))
                        .collect();
                    if (sequence.0..sequence.1)
                        .all(|c| label_at(side, c) == Some(TextLabel::Update))
                        && !other_bytes.is_empty()
                        && other_bytes
                            .iter()
                            .all(|&c| label_at(1 - side, c) == Some(TextLabel::Update))
                    {
                        continue;
                    }
                    // Every place the same run could sit: the line diff picked one, but `json.h`
                    // -> `json/json.h` is `json/` at the start as much as `/json` after `json`.
                    // A quote or bracket is never crossed: quotes pair up, so the `"` beside the
                    // run belongs to the sequence on the other side of it and the run cannot slide
                    // over it (swift-swiftlang-swift-comment-change's inserted
                    // `,"signatureNext":"Parser::parseListItem"`).
                    let mut placements = vec![found];
                    let (mut low, mut high) = found;
                    while low > 0
                        && text[low - 1] == text[high - 1]
                        && !ends_a_sequence_at(text, low - 1)
                    {
                        (low, high) = (low - 1, high - 1);
                        placements.push((low, high));
                    }
                    let (mut low, mut high) = found;
                    while high < text.len()
                        && text[high] == text[low]
                        && !ends_a_sequence_at(text, high)
                    {
                        (low, high) = (low + 1, high + 1);
                        placements.push((low, high));
                    }
                    // The rule's placements: the separator on the left, or on the right at the
                    // very start of a sequence. It only chooses between places the run can sit:
                    // `,progress:` and `"-DEV"` have one, whatever separators they carry.
                    let preferred: Vec<(usize, usize)> = placements
                        .iter()
                        .copied()
                        .filter(|&(start, stop)| {
                            if at_start(start) {
                                !separator(text[start])
                            } else {
                                !separator(text[stop - 1])
                            }
                        })
                        .collect();
                    let allowed = if preferred.is_empty() {
                        placements
                    } else {
                        preferred
                    };
                    let wanted = if side == 0 {
                        TextLabel::Delete
                    } else {
                        TextLabel::Insert
                    };
                    let painted_as = |(start, stop): (usize, usize)| {
                        (start..stop).all(|c| label_at(side, c) == Some(wanted))
                            && ![start.checked_sub(1), Some(stop)]
                                .into_iter()
                                .flatten()
                                .filter(|&c| c < text.len() && separator(text[c]))
                                .any(|c| label_at(side, c) == Some(wanted))
                    };
                    if allowed.iter().any(|&placement| painted_as(placement)) {
                        continue;
                    }
                    let (start, stop) = allowed.first().copied().unwrap_or(found);
                    let side_of = if at_start(start) { "right" } else { "left" };
                    let shown = String::from_utf8_lossy(&text[start..stop])
                        .chars()
                        .take(40)
                        .collect::<String>();
                    report(
                        side,
                        start,
                        stop,
                        format!(
                            "{} `{shown}` inside a sequence, painted otherwise - an {} part takes \
                             the separator on its {side_of}",
                            if side == 0 { "deletes" } else { "inserts" },
                            if side == 0 { "deleted" } else { "inserted" },
                        ),
                    );
                }
            }
        }
    }
    Ok(violations)
}

fn first_leaf(node: Node) -> Option<Node> {
    let mut node = node;
    while node.child_count() > 0 {
        node = node.child(0)?;
    }
    Some(node)
}

fn label_word(label: Option<TextLabel>) -> &'static str {
    match label {
        None => "unpainted",
        Some(TextLabel::Move) => "move",
        Some(TextLabel::Update) => "update",
        Some(TextLabel::Delete) => "delete",
        Some(TextLabel::Insert) => "insert",
    }
}

// ─────────────────────────────────────────────────────────────────────────────────────────────
// Invariant 32: a kept line whose indentation changed paints the change
// ─────────────────────────────────────────────────────────────────────────────────────────────

/// The leading spacing of `text`, in bytes.
fn indentation_of(text: &[u8]) -> usize {
    text.iter().take_while(|&&byte| is_spacing(byte)).count()
}

/// One side's part of a re-indented line's change: how many bytes from column 0, and the label
/// they take. `None` where that side has nothing to paint.
type IndentationChange = [Option<(usize, TextLabel)>; 2];

/// What a re-indented line must paint, per side, from column 0.
///
/// Indentation that grew keeps the old indentation as its tail, so the new bytes are the ones in
/// front (`java-add-exception-handling`'s lines gain 4 spaces at columns 0..4 and keep the old 8
/// at 4..12, moved with the code); indentation that shrank lost the bytes in front of what it
/// kept. Indentation that is neither (tabs turned into spaces) shares nothing, so each side's
/// whole indentation is the change.
fn indentation_change(before: &[u8], after: &[u8]) -> IndentationChange {
    if after.ends_with(before) {
        [None, Some((after.len() - before.len(), TextLabel::Insert))]
    } else if before.ends_with(after) {
        [Some((before.len() - after.len(), TextLabel::Delete)), None]
    } else {
        [
            Some((before.len(), TextLabel::Delete)),
            Some((after.len(), TextLabel::Insert)),
        ]
    }
}

/// How a block's first line changed its indentation, for the message.
fn describe_indentation_change(change: IndentationChange) -> String {
    match change {
        [None, Some((width, _))] => {
            format!("gains {width} byte(s) of indentation, to be painted insert")
        }
        [Some((width, _)), None] => {
            format!("loses {width} byte(s) of indentation, to be painted delete")
        }
        _ => "changes the characters of its indentation, the old to be painted delete and the new \
              insert"
            .to_string(),
    }
}

/// Rows lined up for [`reindented_lines_paint_their_indentation_change`]: first the rows that read
/// the same with their indentation, as anchors, then, between two anchors, the rows that read the
/// same without their leading and trailing whitespace. Trimmed text alone would pair any `}` with
/// any other (`java-add-exception-handling` would pair the class's `}` with the method's). `None`
/// when a line diff gives up.
fn rows_lined_up_by_trimmed_text(rows: &[Vec<Row<'_>>; 2]) -> Option<Vec<(usize, usize)>> {
    use std::hash::{Hash, Hasher};
    let hash = |text: &[u8]| {
        let mut hasher = rustc_hash::FxHasher::default();
        text.hash(&mut hasher);
        hasher.finish()
    };
    let exact = |side: usize| -> Vec<u64> { rows[side].iter().map(|row| hash(row.text)).collect() };
    let anchors = crate::diff::apted::myers_lcs(&exact(0), &exact(1), ROW_LINE_UP_MAX_EDIT)?;

    let mut pairs = Vec::new();
    let mut from = (0usize, 0usize);
    let ends = anchors
        .iter()
        .copied()
        .chain(std::iter::once((rows[0].len(), rows[1].len())));
    for (before_end, after_end) in ends {
        let trimmed = |side: usize, range: std::ops::Range<usize>| -> Vec<u64> {
            rows[side][range]
                .iter()
                .map(|row| hash(row.text.trim_ascii()))
                .collect()
        };
        let gap = crate::diff::apted::myers_lcs(
            &trimmed(0, from.0..before_end),
            &trimmed(1, from.1..after_end),
            ROW_LINE_UP_MAX_EDIT,
        )?;
        pairs.extend(gap.into_iter().map(|(b, a)| (from.0 + b, from.1 + a)));
        if before_end < rows[0].len() {
            pairs.push((before_end, after_end));
        }
        from = (before_end + 1, after_end + 1);
    }
    Some(pairs)
}

/// **Invariant 32.** In a painting named for `Extended` - and, where indentation is syntax
/// ([`crate::code::language::indentation_is_syntax`], Python and YAML), in one named for
/// `Minimal` too - a line kept on both sides whose indentation changed paints that change from
/// column 0: the bytes it gained `Insert` on the after side, the bytes it lost `Delete` on the
/// before side (see [`indentation_change`] for which bytes). The rest of the indentation and the
/// line's code are free: the paintings paint them with the code's `Match` or leave them alone
/// (`c-openssl-openssl-whitespace-only-2`). `Minimal` judges only a line whose indentation is
/// syntax and changed its block ([`block_nesting`]): not a line re-indented with its whole block,
/// which is whitespace, and not a continuation line inside brackets opened on an earlier row
/// ([`continues_inside_brackets`]), which Python and YAML read whatever its indentation.
///
/// A line is *kept* when its text, without its leading and trailing whitespace, lines up with a
/// row of the same text on the other side ([`rows_lined_up_by_trimmed_text`]) and the painting
/// inserts or deletes none of its visible bytes on either side. Blank rows are not judged.
///
/// Invariant 30 judges the indentation of a row whose first token is an edit, and needs something
/// unpainted on the row to line it up; a re-indented row is often painted moved whole, so it
/// falls to this rule. One violation per block of consecutive kept lines, the unit a painter
/// repaints. Lone paintings are exempt, as for 30 and 31.
fn reindented_lines_paint_their_indentation_change(
    mapping: &super::HumanMapping,
    before: &Code,
    after: &Code,
) -> Result<Vec<GroundTruthViolation>> {
    if mapping.text_mappings.len() < 2 {
        return Ok(Vec::new());
    }
    let mut paintings = paintings_with_labels(mapping, before, after, RenderOptions::EXTENDED)?;
    let extended_count = paintings.len();
    // Under `Minimal` only the lines whose indentation is syntax: not a continuation line.
    let syntax_rows = syntax_indentation(Some(mapping), before, after);
    if crate::code::language::indentation_is_syntax(before.metadata.language.unwrap_or_default()) {
        paintings.extend(paintings_with_labels(
            mapping,
            before,
            after,
            RenderOptions::MINIMAL,
        )?);
    }
    if paintings.is_empty() {
        return Ok(Vec::new());
    }
    let rows = [
        rows_without_cr(&before.contents),
        rows_without_cr(&after.contents),
    ];
    let Some(pairs) = rows_lined_up_by_trimmed_text(&rows) else {
        return Ok(Vec::new());
    };

    let mut violations = Vec::new();
    for (index, (name, labels)) in paintings.iter().enumerate() {
        let minimal = index >= extended_count;
        // The kept, re-indented pairs whose change is not painted, in order.
        let mut wrong: Vec<(usize, usize, IndentationChange)> = Vec::new();
        for &(b, a) in &pairs {
            let pair = [rows[0][b], rows[1][a]];
            if pair[0].text.trim_ascii().is_empty() {
                continue;
            }
            if minimal
                && !syntax_rows.as_ref().is_some_and(|rows| {
                    rows.reindented[0].contains_key(&b) || rows.reindented[1].contains_key(&a)
                })
            {
                continue;
            }
            let indentation = pair.map(|row| indentation_of(row.text));
            if pair[0].text[..indentation[0]] == pair[1].text[..indentation[1]] {
                continue;
            }
            let kept = (0..2).all(|side| {
                let row = pair[side];
                let end = row.text.trim_ascii_end().len();
                (indentation[side]..end).all(|column| {
                    !matches!(
                        labels[side][row.start + column],
                        Some(TextLabel::Insert | TextLabel::Delete)
                    )
                })
            });
            if !kept {
                continue;
            }
            let change = indentation_change(
                &pair[0].text[..indentation[0]],
                &pair[1].text[..indentation[1]],
            );
            let painted = (0..2).all(|side| {
                change[side].is_none_or(|(width, label)| {
                    (0..width).all(|column| labels[side][pair[side].start + column] == Some(label))
                })
            });
            if !painted {
                wrong.push((b, a, change));
            }
        }

        // Consecutive on both sides: one block.
        let mut blocks: Vec<Vec<(usize, usize, IndentationChange)>> = Vec::new();
        for item in wrong {
            let continues = blocks
                .last()
                .and_then(|block| block.last())
                .is_some_and(|last| last.0 + 1 == item.0 && last.1 + 1 == item.1);
            if continues {
                blocks.last_mut().expect("checked above").push(item);
            } else {
                blocks.push(vec![item]);
            }
        }
        for block in blocks {
            let (first, last) = (block[0], block[block.len() - 1]);
            let sites = block
                .iter()
                .flat_map(|&(b, a, change)| {
                    [(0usize, b), (1usize, a)]
                        .into_iter()
                        .filter_map(move |(side, row)| {
                            change[side].map(|(width, _)| site_on_row(side, row, 0, width))
                        })
                })
                .collect();
            violations.push(GroundTruthViolation::new(
                32,
                Some(name),
                format!(
                    "painting '{name}' keeps {} line(s) whose indentation changed (before rows \
                     {}-{}, after rows {}-{}) without painting the change: before row {} -> after \
                     row {} {} from column 0",
                    block.len(),
                    first.0 + 1,
                    last.0 + 1,
                    first.1 + 1,
                    last.1 + 1,
                    first.0 + 1,
                    first.1 + 1,
                    describe_indentation_change(first.2),
                ),
                sites,
            ));
        }
    }
    Ok(violations)
}

/// The rows whose indentation a `Minimal` painting claims where indentation is syntax, per side:
/// each kept row whose indentation changed, with how many bytes from column 0 its change covers
/// (invariant 32), and each block opener, the new row right above a block re-indented under it
/// (or the removed one a block came out from under) with its whole indentation (invariant 36).
/// Rows lined up by their trimmed text, as invariant 32 does, and, given the mapping, a changed
/// row by its first token's partner; `None` when they cannot be lined up.
struct SyntaxIndentation {
    /// Row -> the bytes from column 0 its indentation change covers, per side.
    reindented: [HashMap<usize, usize>; 2],
    /// `(side, row)` of every block opener.
    openers: Vec<(usize, usize)>,
}

/// Whether row `row` of `code` starts inside brackets opened on an earlier row: a continuation
/// line, whose indentation Python and YAML ignore (`[` on its own row and the strings listed under
/// it, `python-scrapy-scrapy-assert-to-assert`).
fn continues_inside_brackets(code: &Code, row: usize, column: usize) -> bool {
    let Some(tree) = code.ast.as_ref() else {
        return false;
    };
    let point = tree_sitter::Point { row, column };
    let mut node = tree.root_node().descendant_for_point_range(point, point);
    while let Some(current) = node {
        if current.start_position().row < row
            && current
                .child(0)
                .is_some_and(|first| !first.is_named() && ["(", "[", "{"].contains(&first.kind()))
        {
            return true;
        }
        node = current.parent();
    }
    false
}

/// How many indentation blocks (Python `block`, YAML `block_mapping`/`block_sequence`) enclose
/// what opens row `row` of `code` at `column`; `None` without a tree.
fn block_nesting(code: &Code, row: usize, column: usize) -> Option<usize> {
    let is_block = |kind: &str| matches!(kind, "block" | "block_mapping" | "block_sequence");
    let point = tree_sitter::Point { row, column };
    let leaf = code
        .ast
        .as_ref()?
        .root_node()
        .descendant_for_point_range(point, point)?;
    let mut line = leaf;
    while let Some(parent) = line.parent() {
        if parent.start_byte() != leaf.start_byte()
            || is_block(parent.kind())
            || parent.parent().is_none()
        {
            break;
        }
        line = parent;
    }
    let mut depth = 0;
    let mut current = line.parent();
    while let Some(parent) = current {
        if is_block(parent.kind()) {
            depth += 1;
        }
        current = parent.parent();
    }
    Some(depth)
}

fn syntax_indentation(
    mapping: Option<&super::HumanMapping>,
    before: &Code,
    after: &Code,
) -> Option<SyntaxIndentation> {
    let rows = &[
        rows_without_cr(&before.contents),
        rows_without_cr(&after.contents),
    ];
    let mut pairs = rows_lined_up_by_trimmed_text(rows)?;
    let kept: [std::collections::HashSet<usize>; 2] = [
        pairs.iter().map(|&(b, _)| b).collect(),
        pairs.iter().map(|&(_, a)| a).collect(),
    ];
    // A line that changed as well as moved deeper is re-indented too when the mapping pairs its
    // first token with the first token of a line indented differently: YAML's `node: [` ->
    // `node-version: [18, 20]`, moved under a new `matrix:` (`settings-example-yaml` after row 17).
    if let (Some(mapping), Some(before_tree), Some(after_tree)) =
        (mapping, before.ast.as_ref(), after.ast.as_ref())
    {
        let context = TreeContext::build(mapping, before_tree.root_node(), after_tree.root_node());
        for (a, row) in rows[1].iter().enumerate() {
            if kept[1].contains(&a) || row.text.trim_ascii().is_empty() {
                continue;
            }
            let column = indentation_of(row.text);
            let Some(leaf) = context.leaves[1].iter().copied().find(|leaf| {
                leaf.start_position().row == a && leaf.start_position().column == column
            }) else {
                continue;
            };
            // The leaf, or the nearest node starting with it that the mapping pairs.
            let mut node = Some(leaf);
            let mut partner = None;
            while let Some(current) = node {
                if current.start_byte() != leaf.start_byte() {
                    break;
                }
                partner = context.partner(current, 1);
                if partner.is_some() {
                    break;
                }
                node = current.parent();
            }
            let Some(partner) = partner else {
                continue;
            };
            let b = partner.start_position().row;
            if kept[0].contains(&b)
                || partner.start_position().column != indentation_of(rows[0][b].text)
            {
                continue;
            }
            pairs.push((b, a));
        }
    }
    let mut reindented = [HashMap::new(), HashMap::new()];
    let mut openers = Vec::new();
    let codes = [before, after];
    for &(b, a) in &pairs {
        let pair = [rows[0][b], rows[1][a]];
        if pair[0].text.trim_ascii().is_empty() {
            continue;
        }
        let indentation = pair.map(|row| indentation_of(row.text));
        if (0..2)
            .any(|side| continues_inside_brackets(codes[side], [b, a][side], indentation[side]))
        {
            continue;
        }
        // Only a change of block: the same nesting re-indented (a whole file from two spaces to
        // four) is whitespace, which `Minimal` leaves alone (invariant 29), as the renderer does
        // (`crate::diff::text::syntax_indentation`).
        let nesting = |side: usize| block_nesting(codes[side], [b, a][side], indentation[side]);
        if nesting(0).is_some() && nesting(0) == nesting(1) {
            continue;
        }
        if pair[0].text[..indentation[0]] == pair[1].text[..indentation[1]] {
            continue;
        }
        let change = indentation_change(
            &pair[0].text[..indentation[0]],
            &pair[1].text[..indentation[1]],
        );
        for (side, row) in [(0usize, b), (1usize, a)] {
            if let Some((width, _)) = change[side] {
                reindented[side].insert(row, width);
            }
        }
        // The deeper side's block opener: the nearest non-blank row above, new on that side and
        // indented less than the block there.
        let side = if indentation[1] > indentation[0] {
            1
        } else if indentation[0] > indentation[1] {
            0
        } else {
            continue;
        };
        let row = [b, a][side];
        let above = (0..row)
            .rev()
            .find(|&r| !rows[side][r].text.trim_ascii().is_empty());
        if let Some(above) = above
            && !kept[side].contains(&above)
            && indentation_of(rows[side][above].text) < indentation[side]
            && !openers.contains(&(side, above))
        {
            openers.push((side, above));
        }
    }
    Some(SyntaxIndentation {
        reindented,
        openers,
    })
}

/// **Invariant 36.** Where indentation is syntax
/// ([`crate::code::language::indentation_is_syntax`], Python and YAML), a `Minimal` painting
/// paints a block opener from column 0: the new row right above lines kept but re-indented under
/// it - `if __debug__:` over a kept `for` loop that gained four spaces, YAML's `matrix:` over the
/// keys moved into it - is the line that added the indentation, so its own indentation is painted
/// `Insert` with it (`settings-example-python` after row 37, `settings-example-yaml` after row 16).
/// Mirrored on the before side: a removed opener that kept lines came out from
/// under paints its indentation `Delete`. Every other new or removed row leaves its indentation
/// unpainted under `Minimal`, which invariant 6 holds. Under `Extended` invariant 4 already paints
/// a new row whole.
fn block_openers_paint_their_indentation(
    mapping: &super::HumanMapping,
    before: &Code,
    after: &Code,
) -> Result<Vec<GroundTruthViolation>> {
    if mapping.text_mappings.len() < 2
        || !crate::code::language::indentation_is_syntax(
            before.metadata.language.unwrap_or_default(),
        )
    {
        return Ok(Vec::new());
    }
    let paintings = paintings_with_labels(mapping, before, after, RenderOptions::MINIMAL)?;
    let rows = [
        rows_without_cr(&before.contents),
        rows_without_cr(&after.contents),
    ];
    let Some(indentation) = syntax_indentation(Some(mapping), before, after) else {
        return Ok(Vec::new());
    };
    let mut violations = Vec::new();
    for (name, labels) in &paintings {
        for &(side, row) in &indentation.openers {
            let row = rows[side][row];
            let width = indentation_of(row.text);
            let label = [TextLabel::Delete, TextLabel::Insert][side];
            let unpainted = (0..width)
                .filter(|&column| labels[side][row.start + column] != Some(label))
                .count();
            if unpainted == 0 {
                continue;
            }
            violations.push(GroundTruthViolation::new(
                36,
                Some(name),
                format!(
                    "painting '{name}' {} row {} opens the block re-indented below it but leaves \
                     {unpainted} of its {width} byte(s) of indentation not painted {} - a block \
                     opener is painted from column 0: {:?}",
                    side_name(side),
                    row.index + 1,
                    label_word(Some(label)),
                    String::from_utf8_lossy(row.text),
                ),
                vec![site_on_row(side, row.index, 0, width)],
            ));
        }
    }
    Ok(violations)
}

// ─────────────────────────────────────────────────────────────────────────────────────────────
// Invariant 33: a strict reordering is mapped as moves
// ─────────────────────────────────────────────────────────────────────────────────────────────

/// A node's whole text; [`leaf_text`] is cut short for messages.
fn full_text<'a>(node: Node, contents: &'a str) -> &'a str {
    contents.get(node.byte_range()).unwrap_or("")
}

/// A node's elements - its named children - and the text of everything else in it, in order.
/// The second is what must stay put for a reordering to be strict: `[a, b]` -> `[b, a]` keeps its
/// brackets and commas, `[a, b]` -> `{b, a}` does not.
fn elements_and_punctuation<'tree>(
    node: Node<'tree>,
    contents: &'tree str,
) -> (Vec<Node<'tree>>, Vec<&'tree str>) {
    let mut cursor = node.walk();
    let (mut elements, mut punctuation) = (Vec::new(), Vec::new());
    for child in node.children(&mut cursor) {
        if child.is_named() {
            elements.push(child);
        } else {
            punctuation.push(contents.get(child.byte_range()).unwrap_or(""));
        }
    }
    (elements, punctuation)
}

/// The two element lists, when `node` and `partner` are a strict reordering of each other: at
/// least two elements, the same texts as a multiset, in a different order, and the same
/// punctuation in the same order.
fn strict_reordering<'tree>(
    node: Node<'tree>,
    partner: Node<'tree>,
    codes: [&'tree Code; 2],
) -> Option<[Vec<Node<'tree>>; 2]> {
    let (before_elements, before_punctuation) = elements_and_punctuation(node, &codes[0].contents);
    let (after_elements, after_punctuation) = elements_and_punctuation(partner, &codes[1].contents);
    if before_elements.len() < 2
        || before_elements.len() != after_elements.len()
        || before_punctuation != after_punctuation
    {
        return None;
    }
    let texts = |elements: &[Node], contents: &'tree str| -> Vec<&'tree str> {
        elements
            .iter()
            .map(|element| full_text(*element, contents))
            .collect()
    };
    let (before_texts, after_texts) = (
        texts(&before_elements, &codes[0].contents),
        texts(&after_elements, &codes[1].contents),
    );
    if before_texts == after_texts {
        return None;
    }
    let (mut before_sorted, mut after_sorted) = (before_texts, after_texts);
    before_sorted.sort();
    after_sorted.sort();
    (before_sorted == after_sorted).then_some([before_elements, after_elements])
}

/// **Invariant 33.** When the tree mapping pairs two nodes that hold the same elements, every one
/// unchanged, only in another order, it pairs every element with an element of the partner that
/// reads the same. Six URLs in a list put in a new order are six URLs that moved (some of them
/// perhaps staying in place), not six URLs whose text changed into each other's
/// (`yaml-draios-sysdig-string-url-change`).
///
/// Strict on purpose: the elements are a node's named children, compared byte for byte as a
/// multiset, and the unnamed tokens between them (brackets, separators) must read the same in the
/// same order. One element edited, one added or removed, or a separator changed, and the change
/// is no longer only an order: the rule says nothing about it. Two elements that read the same
/// are interchangeable, so an element paired with either is a move. An element left unpaired,
/// paired with one that reads differently, paired outside the partner, or in a multi-map group
/// breaks the rule. One violation per reordered node, from the before side.
pub(crate) fn reordered_sequences_are_moves(
    context: &TreeContext,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    strict_reorderings(context, before, after)
        .into_iter()
        .filter(|reordering| reordering.unmoved != [0, 0])
        .map(|reordering| {
            let [node, partner] = reordering.nodes;
            let message = format!(
                "the `{}` on before row {} and the `{}` on after row {} hold the same {} \
                 elements, unchanged, in another order, but {} before and {} after element(s) \
                 are not paired with an element that reads the same - a strict reordering is \
                 moves, not updates",
                node.kind(),
                row_of(&before.contents, node.start_byte()),
                partner.kind(),
                row_of(&after.contents, partner.start_byte()),
                reordering.elements,
                reordering.unmoved[0],
                reordering.unmoved[1],
            );
            GroundTruthViolation::new(
                33,
                None,
                message,
                vec![
                    ViolationSite {
                        side: 0,
                        span: span_of_node(node),
                    },
                    ViolationSite {
                        side: 1,
                        span: span_of_node(partner),
                    },
                ],
            )
        })
        .collect()
}

/// One pair of nodes [`strict_reordering`] accepts, and how many of its elements per side the
/// mapping does not pair with an element of the partner that reads the same.
pub(crate) struct StrictReordering<'tree> {
    pub(crate) nodes: [Node<'tree>; 2],
    pub(crate) elements: usize,
    pub(crate) unmoved: [usize; 2],
}

/// Every strict reordering the mapping pairs, whether or not it maps it as moves: what
/// [`reordered_sequences_are_moves`] judges, and what its census counts.
pub(crate) fn strict_reorderings<'tree>(
    context: &TreeContext<'tree>,
    before: &'tree Code,
    after: &'tree Code,
) -> Vec<StrictReordering<'tree>> {
    let codes = [before, after];
    let Some(tree) = before.ast.as_ref() else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let mut stack = vec![tree.root_node()];
    while let Some(node) = stack.pop() {
        let mut cursor = node.walk();
        stack.extend(node.children(&mut cursor));
        let Some(partner) = context.partner(node, 0) else {
            continue;
        };
        let Some(elements) = strict_reordering(node, partner, codes) else {
            continue;
        };
        let parents = [node, partner];
        let mut unmoved = [0usize; 2];
        for side in 0..2 {
            for element in &elements[side] {
                let text = full_text(*element, &codes[side].contents);
                let moved = !context.in_group(*element, side)
                    && context.partner(*element, side).is_some_and(|theirs| {
                        theirs
                            .parent()
                            .is_some_and(|parent| parent.id() == parents[1 - side].id())
                            && full_text(theirs, &codes[1 - side].contents) == text
                    });
                if !moved {
                    unmoved[side] += 1;
                }
            }
        }
        found.push(StrictReordering {
            nodes: parents,
            elements: elements[0].len(),
            unmoved,
        });
    }
    found
}

// ─────────────────────────────────────────────────────────────────────────────────────────────
// Invariant 34: a strict reordering's separators follow their elements
// ─────────────────────────────────────────────────────────────────────────────────────────────

/// A node's punctuation split for invariant 34: its brackets - the first and the last child, when
/// both are unnamed - and its separators, every other unnamed child.
fn brackets_and_separators(node: Node) -> (Vec<Node>, Vec<Node>) {
    let mut cursor = node.walk();
    let children: Vec<Node> = node.children(&mut cursor).collect();
    let bracketed =
        children.len() >= 2 && !children[0].is_named() && !children[children.len() - 1].is_named();
    let (mut brackets, mut separators) = (Vec::new(), Vec::new());
    for (index, child) in children.iter().enumerate() {
        if child.is_named() {
            continue;
        }
        if bracketed && (index == 0 || index == children.len() - 1) {
            brackets.push(*child);
        } else {
            separators.push(*child);
        }
    }
    (brackets, separators)
}

/// The separator right after `element`, if its next sibling is one of `separators`.
fn separator_after<'tree>(element: Node<'tree>, separators: &[Node<'tree>]) -> Option<Node<'tree>> {
    let next = element.next_sibling()?;
    separators
        .iter()
        .any(|separator| separator.id() == next.id())
        .then_some(next)
}

/// Every punctuation pairing rule (c) asks for in one strict reordering, `(before, after)`: the
/// brackets by position; a separator that follows an element on both sides with that element; the
/// separators left over in order. `None` when an element is not paired with a twin, which is
/// invariant 33's to report.
fn expected_punctuation_pairs<'tree>(
    nodes: [Node<'tree>; 2],
    context: &TreeContext<'tree>,
) -> Option<Vec<(Node<'tree>, Node<'tree>)>> {
    let (before_brackets, before_separators) = brackets_and_separators(nodes[0]);
    let (after_brackets, after_separators) = brackets_and_separators(nodes[1]);
    let mut pairs: Vec<(Node, Node)> = before_brackets
        .iter()
        .copied()
        .zip(after_brackets.iter().copied())
        .collect();
    let mut cursor = nodes[0].walk();
    let elements: Vec<Node> = nodes[0].named_children(&mut cursor).collect();
    let (mut claimed_before, mut claimed_after) = (Vec::new(), Vec::new());
    for element in elements {
        let partner = context.partner(element, 0)?;
        if let (Some(mine), Some(theirs)) = (
            separator_after(element, &before_separators),
            separator_after(partner, &after_separators),
        ) {
            pairs.push((mine, theirs));
            claimed_before.push(mine.id());
            claimed_after.push(theirs.id());
        }
    }
    let rest_before = before_separators
        .iter()
        .filter(|separator| !claimed_before.contains(&separator.id()));
    let rest_after = after_separators
        .iter()
        .filter(|separator| !claimed_after.contains(&separator.id()));
    pairs.extend(rest_before.copied().zip(rest_after.copied()));
    Some(pairs)
}

/// **Invariant 34.** In a strict reordering ([`reordered_sequences_are_moves`]) mapped as moves,
/// the separators go by rule (c): an element with a separator right after it on both sides takes
/// that separator along; the separators left over - the last element's missing one is what
/// leaves them - pair with each other in order; the brackets pair by position. A strict
/// reordering keeps its punctuation, so the leftovers always come out even, and nothing in it is
/// inserted or deleted: no painting marks a byte of its separators or brackets `Insert` or
/// `Delete`. `[A, B, C]` -> `[C, A, B]`: `A,` keeps its comma; `B`'s old comma pairs with `C`'s
/// new one.
///
/// Rule (c) sits between the two readings a reordered list allows. A separator is a child of the
/// list, not of the element, so pairing every separator by position (as
/// `rust-next-font-imports-generator`'s mapping does) has the tree on its side; a separator
/// travelling with the element before it reads better on a list of lines, where `foo,` moves as
/// one. But taken whole, the second makes the element that becomes last lose a comma and the one
/// that was last gain one: an insert and a delete nobody made. (c) takes the second wherever it
/// costs nothing and the first everywhere else.
///
/// The mapping part is one violation per reordering; the painting part one per painting and
/// reordering. A reordering whose elements are not all paired as moves is invariant 33's alone.
pub(crate) fn reordered_separators_follow_their_elements(
    paintings: &[(&str, PaintedLabels)],
    context: &TreeContext,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let mut violations = Vec::new();
    for reordering in strict_reorderings(context, before, after) {
        if reordering.unmoved != [0, 0] {
            continue;
        }
        let [node, partner] = reordering.nodes;
        let Some(expected) = expected_punctuation_pairs(reordering.nodes, context) else {
            continue;
        };
        let place = format!(
            "the `{}` on before row {} / after row {}",
            node.kind(),
            row_of(&before.contents, node.start_byte()),
            row_of(&after.contents, partner.start_byte()),
        );
        let sites = |nodes: &[(Node, Node)]| -> Vec<ViolationSite> {
            nodes
                .iter()
                .flat_map(|(b, a)| {
                    [
                        ViolationSite {
                            side: 0,
                            span: span_of_node(*b),
                        },
                        ViolationSite {
                            side: 1,
                            span: span_of_node(*a),
                        },
                    ]
                })
                .collect()
        };
        let mispaired: Vec<(Node, Node)> = expected
            .iter()
            .copied()
            .filter(|&(b, a)| context.partner(b, 0).map(|p| p.id()) != Some(a.id()))
            .collect();
        if !mispaired.is_empty() {
            violations.push(GroundTruthViolation::new(
                34,
                None,
                format!(
                    "{place} is a strict reordering, but {} of its {} separators and brackets are \
                     not paired as they go: an element with a separator after it on both sides \
                     takes it along, the rest pair in order",
                    mispaired.len(),
                    expected.len(),
                ),
                sites(&mispaired),
            ));
        }
        for (name, labels) in paintings {
            let removed: Vec<(Node, Node)> = expected
                .iter()
                .copied()
                .filter(|&(b, a)| {
                    [(0, b), (1, a)].iter().any(|&(side, punctuation)| {
                        labels[side][punctuation.byte_range()].iter().any(|label| {
                            matches!(label, Some(TextLabel::Insert) | Some(TextLabel::Delete))
                        })
                    })
                })
                .collect();
            if !removed.is_empty() {
                violations.push(GroundTruthViolation::new(
                    34,
                    Some(name),
                    format!(
                        "painting '{name}' marks {} separator(s) or bracket(s) of {place} inserted \
                         or deleted, but a strict reordering adds and removes none",
                        removed.len(),
                    ),
                    sites(&removed),
                ));
            }
        }
    }
    violations
}

// ─────────────────────────────────────────────────────────────────────────────────────────────
// Invariants 37-39: the settings examples' painting standard
// ─────────────────────────────────────────────────────────────────────────────────────────────

/// The widest row invariant 37 judges: the renderer's own bound for painting kept text between two
/// edits moved (`MAX_ROW_FOR_MOVES_BETWEEN` in `diff::text::render_options`). On a longer row,
/// often a minified or generated one, a string taken along would paint all of it.
const MAX_ROW_FOR_KEPT_TEXT_BETWEEN_EDITS: usize = 120;

/// **Invariant 37.** In a painting named for `Extended`, no visible text is left unpainted between
/// two painted pieces of one row: kept text there no longer sits beside what it sat beside, so it
/// is painted `Move`. `largest = std::max(largest, ..)` -> `biggest = std::max<long>(biggest, ..)`
/// moves ` = std::max(` (`settings-example-cpp`); `"{label}: {total} square units"` ->
/// `"{label}: {total_area} square metres"` moves `} square ` (`settings-example-rust`). Invariant
/// 5 holds the same for a gap that is only whitespace.
///
/// Rows wider than [`MAX_ROW_FOR_KEPT_TEXT_BETWEEN_EDITS`] are not judged, and lone paintings are
/// exempt, as for 30 to 32. Older fixtures leave such text unpainted where two renames share a
/// row (`go-caddy-rename-type`); they record it as known violations.
fn kept_text_between_edits_is_moved(
    painting: &str,
    labels: &PaintedLabels,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let mut violations = Vec::new();
    for (side, contents) in [(0usize, &before.contents), (1usize, &after.contents)] {
        for (row, start, line) in rows_of(contents) {
            if line.len() > MAX_ROW_FOR_KEPT_TEXT_BETWEEN_EDITS {
                continue;
            }
            let painted = |i: usize| labels[side][start + i].is_some();
            let (Some(first), Some(last)) = (
                (0..line.len()).find(|&i| painted(i)),
                (0..line.len()).rfind(|&i| painted(i)),
            ) else {
                continue;
            };
            let mut run: Option<usize> = None;
            for i in first..=last {
                if !painted(i) {
                    run.get_or_insert(i);
                    continue;
                }
                let Some(run_start) = run.take() else {
                    continue;
                };
                let gap = &line[run_start..i];
                if gap.trim().is_empty() {
                    continue;
                }
                violations.push(GroundTruthViolation::new(
                    37,
                    Some(painting),
                    format!(
                        "painting '{painting}' {} row {} leaves {gap:?} unpainted between two \
                         painted pieces; kept text there is moved: {line:?}",
                        side_name(side),
                        row + 1,
                    ),
                    vec![site_on_row(side, row, run_start, i)],
                ));
            }
        }
    }
    violations
}

/// The digit run of `contents` around `start..end`: the span widened over the digits on both
/// sides of it.
fn digit_run(contents: &str, start: usize, end: usize) -> (usize, usize) {
    let bytes = contents.as_bytes();
    let from = start
        - bytes[..start]
            .iter()
            .rev()
            .take_while(|b| b.is_ascii_digit())
            .count();
    let to = end
        + bytes[end..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
    (from, to)
}

/// **Invariant 38.** An updated number is painted by its digit runs. In every painting, a `Match`
/// of digits for digits whose run changed length paints the whole run on both sides: `1.25rem` ->
/// `1.5rem` replaces `25` with `5` rather than deleting the `2`, `6px` -> `12px` replaces `6`
/// (`settings-example-css`). In a painting named for `Minimal`, a run that kept its length keeps
/// the digits it shares at either end unpainted: `100` -> `120` paints the `0` -> `2`, and
/// `8080` -> `8443` paints `080` -> `443` (`settings-example-sql`, `settings-example-json`);
/// `Extended` paints such a part whole, which invariant 31 holds.
///
/// Only a `Match` of one span a side, each all digits: digits inserted or deleted alone (`0.01`
/// -> `0.1`) are an insertion or a deletion, not an update of the run.
fn digit_runs_are_painted_whole(
    mapping: &super::HumanMapping,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let contents = [before.contents.as_str(), after.contents.as_str()];
    let minimal: Vec<&str> = if mapping.text_mappings.len() > 1 {
        paintings_answering(mapping, RenderOptions::MINIMAL)
            .into_iter()
            .map(|named| named.name.as_str())
            .collect()
    } else {
        Vec::new()
    };
    let mut violations = Vec::new();
    for named in &mapping.text_mappings {
        let painting = named.name.as_str();
        for entry in &named.mapping.entries {
            let ([before_span], [after_span]) = (&entry.before[..], &entry.after[..]) else {
                continue;
            };
            if entry.operation != super::HumanTextOperation::Match {
                continue;
            }
            let offsets = |side: usize, span: &HumanTextSpan| {
                Some((
                    super::byte_offset(contents[side], span.start_row, span.start_column)?,
                    super::byte_offset(contents[side], span.end_row, span.end_column)?,
                ))
            };
            let (Some(b), Some(a)) = (offsets(0, before_span), offsets(1, after_span)) else {
                continue;
            };
            let (before_text, after_text) = (&contents[0][b.0..b.1], &contents[1][a.0..a.1]);
            let digits = |text: &str| !text.is_empty() && text.bytes().all(|c| c.is_ascii_digit());
            if !digits(before_text) || !digits(after_text) || before_text == after_text {
                continue;
            }
            let runs = [
                digit_run(contents[0], b.0, b.1),
                digit_run(contents[1], a.0, a.1),
            ];
            let run_text = |side: usize| &contents[side][runs[side].0..runs[side].1];
            let (before_run, after_run) = (run_text(0), run_text(1));
            let sites = || {
                vec![
                    ViolationSite {
                        side: 0,
                        span: *before_span,
                    },
                    ViolationSite {
                        side: 1,
                        span: *after_span,
                    },
                ]
            };
            if before_run.len() != after_run.len() {
                if runs != [b, a] {
                    violations.push(GroundTruthViolation::new(
                        38,
                        Some(painting),
                        format!(
                            "painting '{painting}' updates {before_text:?} -> {after_text:?} \
                             inside {before_run:?} -> {after_run:?}; a run that changed length \
                             is painted whole",
                        ),
                        sites(),
                    ));
                }
                continue;
            }
            if !minimal.contains(&painting) {
                continue;
            }
            // The digits the two runs share at their start and at their end, as offsets into the
            // run, and whether the update reaches into them.
            let (before_bytes, after_bytes) = (before_run.as_bytes(), after_run.as_bytes());
            let shared_start = before_bytes
                .iter()
                .zip(after_bytes)
                .take_while(|(x, y)| x == y)
                .count();
            let shared_end = before_bytes
                .iter()
                .rev()
                .zip(after_bytes.iter().rev())
                .take_while(|(x, y)| x == y)
                .count()
                .min(before_run.len() - shared_start);
            let reaches = |side: usize, (from, to): (usize, usize)| {
                from - runs[side].0 < shared_start || runs[side].1 - to < shared_end
            };
            if reaches(0, b) || reaches(1, a) {
                violations.push(GroundTruthViolation::new(
                    38,
                    Some(painting),
                    format!(
                        "painting '{painting}' updates {before_text:?} -> {after_text:?} inside \
                         {before_run:?} -> {after_run:?}; under `Minimal` the digits both runs \
                         share at either end stay unpainted",
                    ),
                    sites(),
                ));
            }
        }
    }
    violations
}

/// **Invariant 39.** In a painting named for `Extended`, a list's new head takes the blank after
/// its `,`: an insertion right after an opening bracket that ends at a `,` paints the blank that
/// follows with it, as the kept head after it had no blank in front. `branches: [main, dev]` ->
/// `branches: [release, main, dev]` inserts `release, ` (`settings-example-yaml`, and every
/// settings example that grows a list at its head). Mirrored for a head deleted on the before
/// side. Invariant 30 reads the same spacing but lines the rows up by what survives, which does not
/// always reach a list's head.
fn list_heads_take_their_blank(
    painting: &str,
    labels: &PaintedLabels,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let mut violations = Vec::new();
    for (side, contents) in [(0usize, &before.contents), (1usize, &after.contents)] {
        let edit = if side == 0 {
            TextLabel::Delete
        } else {
            TextLabel::Insert
        };
        for (row, start, line) in rows_of(contents) {
            let bytes = line.as_bytes();
            let label = |i: usize| labels[side][start + i];
            let mut i = 1;
            while i < bytes.len() {
                let opens_a_head = label(i) == Some(edit)
                    && label(i - 1).is_none()
                    && matches!(bytes[i - 1], b'(' | b'[' | b'{');
                if !opens_a_head {
                    i += 1;
                    continue;
                }
                let end = (i..bytes.len())
                    .find(|&j| label(j) != Some(edit))
                    .unwrap_or(bytes.len());
                let head = line[i..end].trim_end();
                let after_comma = i + head.len();
                if head.ends_with(',')
                    && bytes.get(after_comma) == Some(&b' ')
                    && label(after_comma) != Some(edit)
                {
                    violations.push(GroundTruthViolation::new(
                        39,
                        Some(painting),
                        format!(
                            "painting '{painting}' {} row {} paints the list head {head:?} \
                             without the blank after its `,`, which comes with it: {line:?}",
                            side_name(side),
                            row + 1,
                        ),
                        vec![site_on_row(side, row, after_comma, after_comma + 1)],
                    ));
                }
                i = end.max(i + 1);
            }
        }
    }
    violations
}

/// Which bytes of `code` lie inside a node whose kind, or an ancestor's, contains one of
/// `needles` - a string, a comment. A per-byte mask rather than [`string_ranges`]' sorted list,
/// so nested ranges need no care.
fn bytes_inside_kinds(code: &Code, needles: &[&str]) -> Vec<bool> {
    let mut inside = vec![false; code.contents.len()];
    let Some(tree) = code.ast.as_ref() else {
        return inside;
    };
    let mut stack = vec![tree.root_node()];
    while let Some(node) = stack.pop() {
        if needles.iter().any(|needle| node.kind().contains(needle)) {
            let range = node.byte_range();
            for byte in &mut inside
                [range.start.min(code.contents.len())..range.end.min(code.contents.len())]
            {
                *byte = true;
            }
            continue;
        }
        let mut cursor = node.walk();
        stack.extend(node.children(&mut cursor));
    }
    inside
}

/// Node kinds whose bytes are a literal's content, not code: strings and template strings,
/// heredocs, XML character data, HTML attribute values.
const LITERAL_KINDS: &[&str] = &[
    "string",
    "template",
    "heredoc",
    "char_data",
    "attribute_value",
];

fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// **Invariant 40.** In a painting named for `Extended`, a word added or removed in the middle of
/// a row, between a blank and kept text, leaves the blank after it unpainted: the blank before it
/// is the word's (`let largest` -> `let mut biggest` paints ` mut`), so the one after belongs to
/// what follows (`settings-example-rust`, `-bash`, `-swift`; rule 5.3 of
/// `research/data/quality/settings_example_painting_rules.md`). Invariant 30 judges the spacing
/// *before* an edit only. Literals and comments are left to invariant 31, where an added piece
/// with a blank of its own is a word of its own (rule 2.8).
fn blanks_after_added_words_stay(
    painting: &str,
    labels: &PaintedLabels,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let mut violations = Vec::new();
    for (side, code) in [(0usize, before), (1usize, after)] {
        let edit = if side == 0 {
            TextLabel::Delete
        } else {
            TextLabel::Insert
        };
        let skipped = bytes_inside_kinds(code, &[LITERAL_KINDS, &["comment"]].concat());
        for (row, start, line) in rows_of(&code.contents) {
            let bytes = line.as_bytes();
            let label = |i: usize| labels[side].get(start + i).copied().flatten();
            let mut i = 0;
            while i < bytes.len() {
                if label(i) != Some(edit) {
                    i += 1;
                    continue;
                }
                let end = (i..bytes.len())
                    .find(|&j| label(j) != Some(edit))
                    .unwrap_or(bytes.len());
                let first = (i..end).find(|&j| bytes[j] != b' ');
                let last = (i..end).rev().find(|&j| bytes[j] != b' ');
                if let (Some(first), Some(last)) = (first, last) {
                    let mid_row = first >= 1
                        && bytes[first - 1] == b' '
                        && bytes[..first - 1].iter().any(|b| !b.is_ascii_whitespace());
                    let blank = last + 1;
                    let kept_after = bytes.get(blank) == Some(&b' ')
                        && bytes
                            .get(blank + 1)
                            .is_some_and(|&b| !b.is_ascii_whitespace())
                        && label(blank + 1).is_none();
                    if mid_row
                        && kept_after
                        && is_word_byte(bytes[last])
                        && label(blank) == Some(edit)
                        && !skipped[start + first]
                    {
                        violations.push(GroundTruthViolation::new(
                            40,
                            Some(painting),
                            format!(
                                "painting '{painting}' {} row {} paints the blank after the {} \
                                 word {:?} with it; the blank before is the word's, the one after \
                                 belongs to the kept text that follows: {line:?}",
                                side_name(side),
                                row + 1,
                                label_word(Some(edit)),
                                &line[first..=last],
                            ),
                            vec![site_on_row(side, row, blank, blank + 1)],
                        ));
                    }
                }
                i = end.max(i + 1);
            }
        }
    }
    violations
}

/// **Invariant 41.** In a painting named for `Extended`, the `.` before an updated member stays
/// unpainted when nothing visible earlier on its row is painted: `s.Label()` -> `s.Name()` leaves
/// the `.` (`settings-example-go`, `-sql`; rule 5.1). Only this half of rule 5.1 is checked: a
/// `.` that joins an update after earlier paint has too few cases outside the settings examples
/// to judge, and the blank part of the rule needs the tree. Numbers (`1.5`), literals and comments
/// are not member accesses and are skipped.
fn member_dots_wait_for_earlier_paint(
    painting: &str,
    labels: &PaintedLabels,
    before: &Code,
    after: &Code,
) -> Vec<GroundTruthViolation> {
    let mut violations = Vec::new();
    for (side, code) in [(0usize, before), (1usize, after)] {
        let skipped = bytes_inside_kinds(code, &[LITERAL_KINDS, &["comment"]].concat());
        for (row, start, line) in rows_of(&code.contents) {
            let bytes = line.as_bytes();
            let label = |i: usize| labels[side].get(start + i).copied().flatten();
            for dot in 1..bytes.len().saturating_sub(1) {
                let (previous, next) = (bytes[dot - 1], bytes[dot + 1]);
                let member_access = bytes[dot] == b'.'
                    && (is_word_byte(previous) || matches!(previous, b')' | b']'))
                    && is_word_byte(next)
                    && !(previous.is_ascii_digit() && next.is_ascii_digit());
                if !member_access
                    || label(dot + 1) != Some(TextLabel::Update)
                    || label(dot - 1).is_some()
                    || label(dot).is_none()
                    || skipped[start + dot]
                {
                    continue;
                }
                let earlier_paint =
                    (0..dot).any(|i| label(i).is_some() && !bytes[i].is_ascii_whitespace());
                if !earlier_paint {
                    violations.push(GroundTruthViolation::new(
                        41,
                        Some(painting),
                        format!(
                            "painting '{painting}' {} row {} paints the `.` before the updated \
                             member at column {} with nothing painted earlier on its row; it \
                             stays unpainted: {line:?}",
                            side_name(side),
                            row + 1,
                            dot + 1,
                        ),
                        vec![site_on_row(side, row, dot, dot + 1)],
                    ));
                }
            }
        }
    }
    violations
}

/// **Invariant 42.** In every painting, a sigil stays unpainted when only the name or digits after
/// it change: a colour's `#` (`#444` -> `#333` updates `444` -> `333`, `settings-example-css`; rule
/// 2.6), an interpolation's `${`/`}` (`${total}` -> `${totalArea}` updates the name inside,
/// `settings-example-javascript`), and inside a literal a bare `$` whose name is partly kept
/// (`$total` -> `$total_area` adds `_area`, `settings-example-bash`; rule 2.9).
///
/// The first two read the painting's entries, not its labels: an update whose spans are a colour,
/// or an interpolation, *on both sides* and include the sigil is the violation. A value replaced
/// by a colour (`guibg=none` -> `guibg=#292b35`) is a different edit, and its `#` is the new
/// text's. A bare name changed whole may take its `$` along, as `Extended` paints a renamed
/// variable entire.
fn sigils_stay_when_their_names_change(
    named: &NamedTextMapping,
    before: &Code,
    after: &Code,
) -> Result<Vec<GroundTruthViolation>> {
    let painting = named.name.as_str();
    let mut violations = Vec::new();
    let colour = |text: &str| {
        text.strip_prefix('#').is_some_and(|digits| {
            matches!(digits.len(), 3 | 4 | 6 | 8) && digits.bytes().all(|b| b.is_ascii_hexdigit())
        })
    };
    let interpolation = |text: &str| {
        text.strip_prefix("${")
            .and_then(|rest| rest.strip_suffix('}'))
            .is_some_and(|name| !name.is_empty() && name.bytes().all(is_word_byte))
    };
    for entry in &named.mapping.entries {
        let ([before_span], [after_span]) = (&entry.before[..], &entry.after[..]) else {
            continue;
        };
        if entry.verdict(&before.contents, &after.contents)? != super::HumanTextVerdict::Update {
            continue;
        }
        let (Some(before_text), Some(after_text)) = (
            super::span_text(&before.contents, *before_span),
            super::span_text(&after.contents, *after_span),
        ) else {
            continue;
        };
        let what = if colour(before_text) && colour(after_text) {
            "a colour's `#` with its digits"
        } else if interpolation(before_text) && interpolation(after_text) {
            "an interpolation's `${`/`}` with the name inside"
        } else {
            continue;
        };
        let site = |side: usize, span: HumanTextSpan| ViolationSite { side, span };
        violations.push(GroundTruthViolation::new(
            42,
            Some(painting),
            format!(
                "painting '{painting}' updates {before_text:?} -> {after_text:?} (before row {}), \
                 painting {what}; only what follows the sigil changed, and the sigil stays \
                 unpainted",
                before_span.start_row + 1,
            ),
            vec![site(0, *before_span), site(1, *after_span)],
        ));
    }

    let labels = painted_labels(named, before, after)?;
    for (side, code) in [(0usize, before), (1usize, after)] {
        let literals = bytes_inside_kinds(code, LITERAL_KINDS);
        for (row, start, line) in rows_of(&code.contents) {
            let bytes = line.as_bytes();
            let label = |i: usize| labels[side].get(start + i).copied().flatten();
            for at in 1..bytes.len() {
                if bytes[at] != b'$'
                    || bytes.get(at + 1) == Some(&b'{')
                    || !literals[start + at]
                    || label(at - 1).is_some()
                    || label(at).is_none()
                {
                    continue;
                }
                let end = (at + 1..bytes.len())
                    .find(|&j| !is_word_byte(bytes[j]))
                    .unwrap_or(bytes.len());
                let name = at + 1..end;
                if !name.is_empty()
                    && name.clone().any(|j| label(j).is_some())
                    && name.clone().any(|j| label(j).is_none())
                    && label(end).is_none()
                {
                    violations.push(GroundTruthViolation::new(
                        42,
                        Some(painting),
                        format!(
                            "painting '{painting}' {} row {} paints the `$` of {:?}, whose name \
                             is partly kept; the `$` stays unpainted: {line:?}",
                            side_name(side),
                            row + 1,
                            &line[at..end],
                        ),
                        vec![site_on_row(side, row, at, at + 1)],
                    ));
                }
            }
        }
    }
    Ok(violations)
}

/// Invariants 37, 39, 40 and 41 over every painting named for `Extended`, and 38 and 42 over every painting.
fn settings_example_standard_violations(
    mapping: &super::HumanMapping,
    before: &Code,
    after: &Code,
) -> Result<Vec<GroundTruthViolation>> {
    let mut violations = digit_runs_are_painted_whole(mapping, before, after);
    for named in &mapping.text_mappings {
        violations.extend(sigils_stay_when_their_names_change(named, before, after)?);
    }
    if mapping.text_mappings.len() < 2 {
        return Ok(violations);
    }
    for (painting, labels) in
        paintings_with_labels(mapping, before, after, RenderOptions::EXTENDED)?
    {
        violations.extend(kept_text_between_edits_is_moved(
            painting, &labels, before, after,
        ));
        violations.extend(list_heads_take_their_blank(
            painting, &labels, before, after,
        ));
        violations.extend(blanks_after_added_words_stay(
            painting, &labels, before, after,
        ));
        violations.extend(member_dots_wait_for_earlier_paint(
            painting, &labels, before, after,
        ));
    }
    Ok(violations)
}

// ─────────────────────────────────────────────────────────────────────────────────────────────
// The assertions the per-fixture tests call
// ─────────────────────────────────────────────────────────────────────────────────────────────

/// Asserts `name`'s ground truth contradicts itself in no way at all.
pub fn assert_ground_truth_invariants(name: &str) -> Result<()> {
    assert_ground_truth_invariants_with_known_violations(name, 0)
}

/// [`assert_ground_truth_invariants`] for a fixture with `expected` known violations.
///
/// **Exact, unlike the mapping and painting clamps**: those bound a distance, while this counts
/// specific contradictions, each described above the call. An over-estimate would stop checking
/// the moment one is repaired; the failure names the number to write instead.
pub fn assert_ground_truth_invariants_with_known_violations(
    name: &str,
    expected: usize,
) -> Result<()> {
    let violations = ground_truth_invariant_violations(name)?;
    let listed = violation_messages(&violations).join("\n  ");
    if violations.len() == expected {
        return Ok(());
    }
    if violations.len() < expected {
        anyhow::bail!(
            "'{name}' now breaks {} of its own ground-truth invariants, not the {expected} \
             recorded here - if that is a repair, record {} and update the note above this call \
             to describe what is left:\n  {listed}",
            violations.len(),
            violations.len(),
        );
    }
    anyhow::bail!(
        "'{name}' breaks {} of its own ground-truth invariants, more than the {expected} recorded \
         here:\n  {listed}",
        violations.len(),
    )
}

/// Each violation's message, numbered by the rule it comes from - what a failure prints.
pub fn violation_messages(violations: &[GroundTruthViolation]) -> Vec<String> {
    violations.iter().map(ToString::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::code::{Code, Language};
    use crate::test::helper::human_mapping::{
        HumanMapping, HumanMappingEntry, HumanOperation, HumanTextEntry, HumanTextMapping,
        HumanTextOperation,
    };
    use crate::test::helper::path_for_node;

    #[test]
    fn identifier_words_split_on_case_and_underscores() {
        assert_eq!(identifier_word_starts("fooBar"), vec![0, 3, 6]);
        assert_eq!(
            identifier_word_starts("SC_EVENT_NEW_FRAME"),
            vec![0, 2, 3, 8, 9, 12, 13, 18]
        );
        // An acronym is one word, and hands off to the next at the capital before a lowercase.
        assert_eq!(identifier_word_starts("XMLHttpRequest"), vec![0, 3, 7, 14]);
        assert_eq!(identifier_word_starts("lowercase"), vec![0, 9]);
        assert_eq!(identifier_word_starts(""), vec![0]);
    }

    #[test]
    fn a_pure_prefix_insertion_paints_only_the_new_words() {
        // The shape `c-genymobile-scrcpy-rename-defines` renames five times over.
        assert_eq!(
            differing_affix("SC_EVENT_NEW_FRAME", "EVENT_NEW_FRAME"),
            (0, 3)
        );
        // An ambiguous run goes as far left as it will go: `_filtered` after `last`, not
        // `filtered_` after `last_`, as rust-gyulyvgc-sniffnet-rename-one-identifier paints it.
        assert_eq!(
            differing_affix("last_filtered_packet_timestamp", "last_packet_timestamp"),
            (4, 13)
        );
        let (start, end) =
            differing_affix("last_packet_timestamp", "last_filtered_packet_timestamp");
        assert_eq!(
            start, end,
            "the side that only lost it has nothing to paint"
        );
        // The appended text starts *at* the underscore, and the highlight stays that tight
        // rather than widening back to the previous word.
        assert_eq!(
            differing_affix("open_read_only_with_config", "open_read_only"),
            (14, 26)
        );
        // ... and nothing at all on the side that only lost it.
        let (start, end) = differing_affix("EVENT_NEW_FRAME", "SC_EVENT_NEW_FRAME");
        assert_eq!(start, end, "the unchanged side has no differing words");
    }

    #[test]
    fn a_single_word_identifier_accepts_the_bare_affix_or_the_whole_token() {
        // `align` -> `halign` and `v` -> `value` have nothing to orient on, so both readings pass.
        let candidates = minimal_affix_candidates("halign", "align");
        assert!(candidates.contains(&vec![(0, 1)]), "the added `h` alone");
        assert!(candidates.contains(&vec![(0, 6)]), "or the whole token");
        let candidates = minimal_affix_candidates("value", "v");
        assert!(candidates.contains(&vec![(1, 5)]));
        assert!(candidates.contains(&vec![(0, 5)]));
        // With a boundary to orient on, the word and the characters both pass.
        assert_eq!(
            minimal_affix_candidates("getDeclaredConstructors", "getDeclaredConstructor"),
            vec![vec![(11, 23)], vec![(22, 23)]]
        );
    }

    #[test]
    fn an_inserted_run_may_sit_wherever_both_sides_line_up() {
        // The shared `e` makes the bare affix `eValu`; the reader's `Value` lines up as well.
        let candidates = minimal_affix_candidates("computeValue", "compute");
        assert!(candidates.contains(&vec![(6, 11)]), "`eValu`");
        assert!(candidates.contains(&vec![(7, 12)]), "`Value`");
        assert!(
            !candidates.contains(&vec![(0, 7)]),
            "never the unchanged `compute`"
        );
    }

    #[test]
    fn a_shared_run_inside_a_word_does_not_split_it() {
        // The bare shared suffix "rea" falls inside a word, so widening takes both whole.
        assert_eq!(differing_affix("calculateArea", "area"), (0, 13));
        assert_eq!(differing_affix("area", "calculateArea"), (0, 4));
        // A suffix added at a word boundary stays narrow.
        assert_eq!(differing_affix("ReplaceAll", "Replace"), (7, 10));
    }

    #[test]
    fn words_that_differ_only_in_case_pair_up_and_paint_the_changed_letters() {
        // `normal` goes, `Name` becomes `name`: the "ame" suffix would cut "ormalN" instead.
        assert_eq!(word_aligned_spans("normalName", "name"), [(0, 7)]);
        assert_eq!(word_aligned_spans("name", "normalName"), [(0, 1)]);
        assert!(minimal_affix_candidates("normalName", "name").contains(&vec![(0, 7)]));
        // Separate changes stay separate spans.
        assert_eq!(
            word_aligned_spans("fooBarBaz", "FooBarQux"),
            [(0, 1), (6, 9)]
        );
        // A word with no case-insensitive partner is painted whole.
        assert_eq!(word_aligned_spans("getFooBar", "getFoobar"), [(3, 9)]);
    }

    fn rust(source: &str) -> Code {
        Code::from_string(source, &Language::Rust)
    }

    fn span(
        start_row: usize,
        start_column: usize,
        end_row: usize,
        end_column: usize,
    ) -> HumanTextSpan {
        HumanTextSpan {
            start_row,
            start_column,
            end_row,
            end_column,
        }
    }

    /// A mapping carrying one named painting and nothing else - enough for the two painting
    /// invariants, which never look at `entries`.
    fn painted(paintings: Vec<(&str, Vec<HumanTextEntry>)>) -> HumanMapping {
        HumanMapping {
            text_mappings: paintings
                .into_iter()
                .map(|(name, entries)| NamedTextMapping {
                    name: name.to_string(),
                    mapping: HumanTextMapping { entries },
                })
                .collect(),
            ..Default::default()
        }
    }

    /// A `Delete` of `count` bytes from column `at` of the first row.
    fn deleted(at: usize, count: usize) -> HumanTextEntry {
        HumanTextEntry {
            operation: HumanTextOperation::Delete,
            before: vec![span(0, at, 0, at + count)],
            after: Vec::new(),
        }
    }

    fn violations(mapping: &HumanMapping, before: &Code, after: &Code) -> Vec<String> {
        ground_truth_invariant_violations_for(mapping, before, after)
            .expect("checks run")
            .into_iter()
            .map(|violation| violation.message)
            .collect()
    }

    // ── Invariant 8 ─────────────────────────────────────────────────────────────────────────

    /// A `Match` over the same columns of both sides - byte-identical, so it resolves to `Move`.
    fn moved(at: usize, count: usize) -> HumanTextEntry {
        HumanTextEntry {
            operation: HumanTextOperation::Match,
            before: vec![span(0, at, 0, at + count)],
            after: vec![span(0, at, 0, at + count)],
        }
    }

    fn survival_violations(mapping: &HumanMapping, before: &Code, after: &Code) -> Vec<String> {
        violations(mapping, before, after)
            .into_iter()
            .filter(|v| v.contains("survive under one preset"))
            .collect()
    }

    #[test]
    fn a_byte_moved_under_one_preset_and_deleted_under_the_other_is_reported() {
        let source = rust("let value = 1;\n");
        let mapping = painted(vec![
            ("Minimal", vec![moved(4, 5)]),
            ("Extended", vec![deleted(4, 5)]),
        ]);

        let reported = survival_violations(&mapping, &source, &source);
        assert_eq!(reported.len(), 1, "got {reported:?}");
        assert!(reported[0].contains("5 byte(s)"), "got {reported:?}");
    }

    /// The pair the presets are *expected* to differ on: `Extended` widening a `Move` into the
    /// `Update` that contains it. Both readings agree the code survived, so there is nothing to
    /// report.
    #[test]
    fn a_move_widened_into_an_update_is_not_a_contradiction() {
        let before = rust("let value = 1;\n");
        let after = rust("let value = 2;\n");
        let updated = HumanTextEntry {
            operation: HumanTextOperation::Match,
            before: vec![span(0, 4, 0, 13)],
            after: vec![span(0, 4, 0, 13)],
        };
        let mapping = painted(vec![
            ("Minimal", vec![moved(4, 5)]),
            ("Extended", vec![updated]),
        ]);

        assert!(
            survival_violations(&mapping, &before, &after).is_empty(),
            "a widening changes the colour, not whether the code is there"
        );
    }

    /// Alternatives are a disjunction: one `Extended` reading contradicting a `Minimal` says
    /// nothing while another agrees with it.
    #[test]
    fn a_minimal_consistent_with_some_full_alternative_is_not_reported() {
        let source = rust("let value = 1;\n");
        let mapping = painted(vec![
            ("Minimal", vec![moved(4, 5)]),
            ("Extended (left)", vec![deleted(4, 5)]),
            ("Extended (right)", vec![moved(4, 5)]),
        ]);

        assert!(
            survival_violations(&mapping, &source, &source).is_empty(),
            "'Extended (right)' agrees, which is all a disjunction needs"
        );
    }

    // ── Invariant 35 ────────────────────────────────────────────────────────────────────────

    /// A `Match` over columns `at..at + count` of both sides, which read differently: an `Update`.
    fn updated(at: usize, count: usize) -> HumanTextEntry {
        HumanTextEntry {
            operation: HumanTextOperation::Match,
            before: vec![span(0, at, 0, at + count)],
            after: vec![span(0, at, 0, at + count)],
        }
    }

    fn coarser_violations(mapping: &HumanMapping, before: &Code, after: &Code) -> Vec<String> {
        violations(mapping, before, after)
            .into_iter()
            .filter(|v| v.contains("Extended's label is Update"))
            .collect()
    }

    /// The pair the rule allows: `Extended` updates `count` -> `counter` whole, `Minimal` inserts
    /// the `er` it gained.
    #[test]
    fn minimal_splitting_an_extended_update_is_not_reported() {
        let before = rust("let count = 1;\n");
        let after = rust("let counter = 1;\n");
        let extended = HumanTextEntry {
            operation: HumanTextOperation::Match,
            before: vec![span(0, 4, 0, 9)],
            after: vec![span(0, 4, 0, 11)],
        };
        let mapping = painted(vec![
            ("Minimal", vec![inserted(9, 2)]),
            ("Extended", vec![extended]),
        ]);

        assert!(
            coarser_violations(&mapping, &before, &after).is_empty(),
            "Minimal is finer than Extended here, which is what the presets are for"
        );
    }

    #[test]
    fn minimal_updating_what_extended_inserts_is_reported() {
        let before = rust("let value = 1;\n");
        let after = rust("let other = 1;\n");
        let mapping = painted(vec![
            ("Minimal", vec![updated(4, 5)]),
            ("Extended", vec![deleted(4, 5), inserted(4, 5)]),
        ]);

        let reported = coarser_violations(&mapping, &before, &after);
        assert_eq!(reported.len(), 1, "got {reported:?}");
        assert!(reported[0].contains("10 byte(s)"), "got {reported:?}");
    }

    /// Alternatives are a disjunction, as in invariant 8.
    #[test]
    fn a_minimal_update_some_extended_alternative_shares_is_not_reported() {
        let before = rust("let value = 1;\n");
        let after = rust("let other = 1;\n");
        let mapping = painted(vec![
            ("Minimal", vec![updated(4, 5)]),
            ("Extended (split)", vec![deleted(4, 5), inserted(4, 5)]),
            ("Extended (whole)", vec![updated(4, 5)]),
        ]);

        assert!(coarser_violations(&mapping, &before, &after).is_empty());
    }

    // ── Invariant 7 ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn two_ranges_claiming_the_same_byte_are_reported() {
        let before = rust("let value = 1;\n");
        let mapping = painted(vec![(
            "Only one solution",
            vec![deleted(4, 5), deleted(8, 3)],
        )]);

        let all = violations(&mapping, &before, &before);
        let reported: Vec<&String> = all
            .iter()
            .filter(|v| v.contains("already claimed"))
            .collect();
        assert_eq!(reported.len(), 1, "got {reported:?}");
        assert!(reported[0].contains("range 1"), "got {reported:?}");
    }

    /// A range ending at column 0 of the next row swallows the break, and nothing paints a line
    /// terminator.
    #[test]
    fn two_ranges_meeting_at_a_line_break_do_not_overlap() {
        let before = rust("let x = 1;\nlet y = 2;\n");
        let first = HumanTextEntry {
            operation: HumanTextOperation::Delete,
            before: vec![span(0, 0, 1, 0)],
            after: Vec::new(),
        };
        let second = HumanTextEntry {
            operation: HumanTextOperation::Delete,
            before: vec![span(1, 0, 1, 10)],
            after: Vec::new(),
        };
        let mapping = painted(vec![("Only one solution", vec![first, second])]);

        assert!(
            !violations(&mapping, &before, &before)
                .iter()
                .any(|v| v.contains("already claimed")),
            "sharing only the newline is not an overlap"
        );
    }

    /// A Windows break is two bytes, and neither is painted.
    #[test]
    fn a_crlf_break_between_two_ranges_is_not_an_overlap() {
        let before = rust("let x = 1;\r\nlet y = 2;\r\n");
        let first = HumanTextEntry {
            operation: HumanTextOperation::Delete,
            before: vec![span(0, 0, 1, 0)],
            after: Vec::new(),
        };
        let second = HumanTextEntry {
            operation: HumanTextOperation::Delete,
            before: vec![span(1, 0, 1, 10)],
            after: Vec::new(),
        };
        let mapping = painted(vec![("Only one solution", vec![first, second])]);

        assert!(
            !violations(&mapping, &before, &before)
                .iter()
                .any(|v| v.contains("already claimed")),
            "the CR belongs to the terminator, not to either range"
        );
    }

    /// Two paintings are alternatives, not conjuncts, so one may claim a byte the other claims.
    #[test]
    fn two_paintings_may_claim_the_same_byte_as_each_other() {
        let before = rust("let value = 1;\n");
        let mapping = painted(vec![
            ("Minimal", vec![deleted(4, 5)]),
            ("Extended", vec![deleted(0, 9)]),
        ]);

        assert!(
            !violations(&mapping, &before, &before)
                .iter()
                .any(|v| v.contains("already claimed")),
            "the rule is within one painting, not across them"
        );
    }

    // ── Invariant 1 ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn a_painted_run_that_ends_on_a_trailing_space_is_reported() {
        let before = rust("let x = 1;  \n");
        let after = rust("\n");
        // `1;  ` - one column past the semicolon, into the trailing spaces.
        let mapping = painted(vec![("Minimal", vec![]), ("Extended", vec![deleted(8, 4)])]);

        let found = violations_of(1, &mapping, &before, &after);
        assert_eq!(found.len(), 1, "got {found:#?}");
        assert!(found[0].contains("not on a visible character"), "{found:?}");
    }

    #[test]
    fn a_painted_run_that_ends_on_the_last_visible_character_is_accepted() {
        let before = rust("let x = 1;  \n");
        let after = rust("\n");
        let mapping = painted(vec![("Only one solution", vec![deleted(8, 2)])]);

        assert!(violations(&mapping, &before, &after).is_empty());
    }

    /// A run stopping on a space with visible text still to come on the row is an ordinary edit
    /// (go-gin-gonic-gin-whitespace-in-comment).
    #[test]
    fn a_painted_run_that_ends_on_a_mid_row_space_is_accepted() {
        let before = rust("let x = 1;  // a  b\n");
        let after = rust("\n");
        // `a ` at columns 15..17 ends on the space at 16, with `b` still to come. It holds a
        // visible character, so the all-whitespace exemption does not mask the mid-row check.
        let mapping = painted(vec![("Only one solution", vec![deleted(15, 2)])]);

        assert!(
            violations(&mapping, &before, &after).is_empty(),
            "a mid-row space is not trailing whitespace"
        );
    }

    /// Under `Extended` a run with no visible character is exempt, as a blank row is: it is how
    /// that preset paints a commit stripping trailing spaces.
    #[test]
    fn a_extended_run_that_is_entirely_whitespace_is_exempt() {
        let before = rust("let x = 1;  \n");
        let after = rust("let x = 1;\n");
        // Just the two trailing spaces: trailing, but with nothing visible inside the run.
        let mapping = painted(vec![
            ("Minimal", vec![]),
            ("Extended", vec![deleted(10, 2)]),
        ]);

        assert!(
            violations_of(1, &mapping, &before, &after).is_empty(),
            "a run that is all whitespace has no visible character it could end on"
        );
    }

    #[test]
    fn a_extended_row_with_nothing_visible_on_it_is_exempt() {
        // The painted row is all whitespace, so nothing on it could legally end a run.
        let before = rust("fn f() {\n    \n}\n");
        let after = rust("fn f() {\n}\n");
        let mapping = painted(vec![
            ("Minimal", vec![]),
            (
                "Extended",
                vec![HumanTextEntry {
                    operation: HumanTextOperation::Delete,
                    before: vec![span(1, 0, 1, 4)],
                    after: Vec::new(),
                }],
            ),
        ]);

        assert!(violations_of(1, &mapping, &before, &after).is_empty());
    }

    /// `Minimal` never paints trailing whitespace, not even the spaces a commit stripped.
    #[test]
    fn a_minimal_painting_of_changed_trailing_whitespace_is_reported() {
        let before = rust("let x = 1;  \n");
        let after = rust("let x = 1;\n");
        let mapping = painted(vec![
            ("Minimal", vec![deleted(10, 2)]),
            ("Extended", vec![deleted(10, 2)]),
        ]);

        let found = violations_of(1, &mapping, &before, &after);
        assert_eq!(found.len(), 1, "got {found:#?}");
        assert!(
            found[0].contains("Minimal never paints trailing whitespace"),
            "{found:?}"
        );
    }

    /// `Extended` must paint the trailing whitespace that changed - the whole run, the way
    /// `RenderOptions::changed_trailing_whitespace` paints it.
    #[test]
    fn an_extended_painting_that_skips_changed_trailing_whitespace_is_reported() {
        let before = rust("let x = 1;  \n");
        let after = rust("let x = 1;\n");
        let mapping = painted(vec![("Minimal", vec![]), ("Extended", vec![])]);

        let found = violations_of(1, &mapping, &before, &after);
        assert_eq!(found.len(), 1, "got {found:#?}");
        assert!(
            found[0].contains("2 of 2 byte(s) of the trailing whitespace that changed"),
            "{found:?}"
        );
    }

    /// Part of the changed run painted is still a violation: the run is painted whole.
    #[test]
    fn an_extended_painting_of_only_part_of_a_changed_run_is_reported() {
        let before = rust("let x = 1;  \n");
        let after = rust("let x = 1;\n");
        let mapping = painted(vec![
            ("Minimal", vec![]),
            ("Extended", vec![deleted(10, 1)]),
        ]);

        let found = violations_of(1, &mapping, &before, &after);
        assert_eq!(found.len(), 1, "got {found:#?}");
        assert!(found[0].contains("1 of 2 byte(s)"), "{found:?}");
    }

    /// Two spaces turned into a tab share no byte: each side's whole run is required, before
    /// and after.
    #[test]
    fn an_extended_painting_must_paint_both_sides_of_a_changed_run() {
        let before = rust("x  \n");
        let after = rust("x\t\n");
        let inserted = HumanTextEntry {
            operation: HumanTextOperation::Insert,
            before: Vec::new(),
            after: vec![span(0, 1, 0, 2)],
        };
        // Only the before side's two spaces painted; the after side's tab is missing.
        let mapping = painted(vec![("Minimal", vec![]), ("Extended", vec![deleted(1, 2)])]);
        let found = violations_of(1, &mapping, &before, &after);
        assert_eq!(found.len(), 1, "got {found:#?}");
        assert!(found[0].contains("after row 1"), "{found:?}");

        let mapping = painted(vec![
            ("Minimal", vec![]),
            ("Extended", vec![deleted(1, 2), inserted]),
        ]);
        assert!(
            violations_of(1, &mapping, &before, &after).is_empty(),
            "both runs painted whole"
        );
    }

    /// A new or gone row's trailing whitespace goes with the row and asks nothing of `Extended`.
    #[test]
    fn an_extended_painting_need_not_paint_a_new_rows_trailing_whitespace() {
        let before = rust("a\n");
        let after = rust("a\nb  \n");
        let mapping = painted(vec![("Minimal", vec![]), ("Extended", vec![])]);

        assert!(violations_of(1, &mapping, &before, &after).is_empty());
    }

    /// Trailing whitespace that did not change asks nothing either.
    #[test]
    fn unchanged_trailing_whitespace_asks_nothing_of_extended() {
        let before = rust("x  \ny\n");
        let after = rust("x  \nz\n");
        let mapping = painted(vec![("Minimal", vec![]), ("Extended", vec![])]);

        assert!(violations_of(1, &mapping, &before, &after).is_empty());
    }

    /// A `\r` is the line break, not trailing whitespace: the changed run before it is required,
    /// the `\r` itself is not part of it.
    #[test]
    fn a_changed_run_before_a_crlf_break_is_required_without_the_cr() {
        let before = rust("x \r\n");
        let after = rust("x\r\n");
        let mapping = painted(vec![("Minimal", vec![]), ("Extended", vec![])]);

        let found = violations_of(1, &mapping, &before, &after);
        assert_eq!(found.len(), 1, "got {found:#?}");
        assert!(found[0].contains("1 of 1 byte(s)"), "{found:?}");
    }

    /// The strict form covers a row with nothing visible on it, and a lone painting, which
    /// `Minimal` answers to as well.
    #[test]
    fn a_lone_painting_of_a_blank_rows_spaces_is_reported() {
        let before = rust("fn f() {\n    \n}\n");
        let after = rust("fn f() {\n}\n");
        let mapping = painted(vec![(
            "Only one solution",
            vec![HumanTextEntry {
                operation: HumanTextOperation::Delete,
                before: vec![span(1, 0, 1, 4)],
                after: Vec::new(),
            }],
        )]);

        let found = violations_of(1, &mapping, &before, &after);
        assert_eq!(found.len(), 1, "got {found:#?}");
        assert!(found[0].contains("columns 0..4"), "{found:?}");
    }

    /// Whitespace inside a string literal is the string's content, not the row's trailing
    /// whitespace: a `Minimal` painting may end a highlight on it with the string (the mirror of
    /// invariant 6's leading-whitespace exemption).
    #[test]
    fn a_minimal_painting_of_whitespace_inside_a_string_is_not_trailing_whitespace() {
        // Row 1 is `let s = "a  ` - its two trailing spaces sit inside the string literal.
        let before = rust("let s = \"a  \nb\";\n");
        let after = rust("let s = \"ab\";\n");
        let mapping = painted(vec![
            ("Minimal", vec![deleted(10, 2)]),
            ("Extended", vec![]),
        ]);

        assert!(
            violations_of(1, &mapping, &before, &after).is_empty(),
            "the spaces are string content: {:#?}",
            violations_of(1, &mapping, &before, &after)
        );
    }

    /// A `\r` ending the row is its line break, which the strict form does not count.
    #[test]
    fn a_minimal_painting_of_a_crlf_break_is_not_trailing_whitespace() {
        let before = rust("let x = 1;\r\nlet y = 2;\r\n");
        let after = rust("let x = 1;\r\n");
        // The deleted second row, its `\r\n` included.
        let mapping = painted(vec![
            (
                "Minimal",
                vec![HumanTextEntry {
                    operation: HumanTextOperation::Delete,
                    before: vec![span(1, 0, 2, 0)],
                    after: Vec::new(),
                }],
            ),
            ("Extended", vec![]),
        ]);

        assert!(violations_of(1, &mapping, &before, &after).is_empty());
    }

    // ── Invariant 6 ─────────────────────────────────────────────────────────────────────────

    fn lua(source: &str) -> Code {
        Code::from_string(source, &Language::LUA)
    }

    /// A row inside a multi-line string leads with spaces that are the string's content, not
    /// the code's indentation: a `Minimal` painting may claim them with the string
    /// (lua-neovim-neovim-constant-changes' expected-screen rows inside `[[...]]`).
    #[test]
    fn a_minimal_painting_of_leading_whitespace_inside_a_string_is_accepted() {
        let before = lua("local s = [[\n      aaa\n]]\n");
        let after = lua("local s = [[\n      bbb\n]]\n");
        // The whole inner row - leading spaces included - deleted before, inserted after.
        let mapping = painted(vec![(
            "Only one solution",
            vec![
                HumanTextEntry {
                    operation: HumanTextOperation::Delete,
                    before: vec![span(1, 0, 1, 9)],
                    after: Vec::new(),
                },
                HumanTextEntry {
                    operation: HumanTextOperation::Insert,
                    before: Vec::new(),
                    after: vec![span(1, 0, 1, 9)],
                },
            ],
        )]);

        let found = violations_of(6, &mapping, &before, &after);
        assert!(
            found.is_empty(),
            "the leading spaces are string content: {found:?}"
        );
    }

    /// The exemption reaches only the string's bytes: a row's code indentation, outside any
    /// string, is still claimed by no `Minimal` painting.
    #[test]
    fn a_minimal_painting_of_code_indentation_is_still_reported() {
        let before = rust("fn f() {\n    let x = 1;\n}\n");
        let after = rust("fn f() {\n    let x = 2;\n}\n");
        let mapping = painted(vec![
            (
                "Minimal",
                vec![HumanTextEntry {
                    operation: HumanTextOperation::Delete,
                    before: vec![span(1, 0, 1, 4)],
                    after: Vec::new(),
                }],
            ),
            ("Extended", vec![]),
        ]);

        let found = violations_of(6, &mapping, &before, &after);
        assert_eq!(found.len(), 1, "got {found:?}");
        assert!(found[0].contains("row 2"), "{found:?}");
    }

    fn python(source: &str) -> Code {
        Code::from_string(source, &Language::Python)
    }

    /// `settings-example-python`'s shape: a loop moved under a new `if`, four spaces deeper.
    fn python_wrapped() -> (Code, Code) {
        (
            python("for s in xs:\n    print(s)\n"),
            python("if d:\n    for s in xs:\n        print(s)\n"),
        )
    }

    /// In Python the indentation is the block: `Minimal` paints the new `if` from column 0 and
    /// the four spaces each moved line gained, and invariant 6 accepts both.
    fn python_wrapped_minimal() -> Vec<HumanTextEntry> {
        vec![
            HumanTextEntry {
                operation: HumanTextOperation::Insert,
                before: Vec::new(),
                after: vec![span(0, 0, 0, 5)],
            },
            HumanTextEntry {
                operation: HumanTextOperation::Insert,
                before: Vec::new(),
                after: vec![span(1, 0, 1, 4)],
            },
            HumanTextEntry {
                operation: HumanTextOperation::Insert,
                before: Vec::new(),
                after: vec![span(2, 0, 2, 4)],
            },
        ]
    }

    #[test]
    fn a_minimal_painting_of_a_python_indentation_change_is_accepted() {
        let (before, after) = python_wrapped();
        let mapping = painted(vec![
            ("Minimal", python_wrapped_minimal()),
            ("Extended", python_wrapped_minimal()),
        ]);
        let found = violations_of(6, &mapping, &before, &after);
        assert!(found.is_empty(), "{found:?}");
    }

    /// Only an addition or removal is exempt: a moved indentation is still not `Minimal`'s.
    #[test]
    fn a_minimal_painting_moving_python_indentation_is_still_reported() {
        let before = python("if d:\n    x = 1\n");
        let after = python("if d:\n    x = 2\n");
        let mapping = painted(vec![
            (
                "Minimal",
                vec![HumanTextEntry {
                    operation: HumanTextOperation::Match,
                    before: vec![span(1, 0, 1, 4)],
                    after: vec![span(1, 0, 1, 4)],
                }],
            ),
            ("Extended", vec![]),
        ]);
        // One per side: the moved run claims both rows' indentation.
        assert_eq!(violations_of(6, &mapping, &before, &after).len(), 2);
    }

    // ── Invariant 2 ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn a_minimal_painting_reaching_past_its_full_counterpart_is_reported() {
        let before = rust("let x = 1;\n");
        let after = rust("let x = 2;\n");
        let update = |from: usize, to: usize| HumanTextEntry {
            operation: HumanTextOperation::Match,
            before: vec![span(0, from, 0, to)],
            after: vec![span(0, from, 0, to)],
        };
        let mapping = painted(vec![
            ("Minimal", vec![update(4, 9)]),
            ("Extended", vec![update(8, 9)]),
        ]);

        let found = violations(&mapping, &before, &after);
        assert_eq!(found.len(), 1, "got {found:#?}");
        assert!(found[0].contains("leaves unpainted"), "{found:?}");
    }

    #[test]
    fn a_full_painting_wider_than_its_minimal_counterpart_is_the_expected_shape() {
        let before = rust("let x = 1;\n");
        let after = rust("let x = 2;\n");
        let update = |from: usize, to: usize| HumanTextEntry {
            operation: HumanTextOperation::Match,
            before: vec![span(0, from, 0, to)],
            after: vec![span(0, from, 0, to)],
        };
        let mapping = painted(vec![
            ("Minimal", vec![update(8, 9)]),
            ("Extended", vec![update(4, 9)]),
        ]);

        assert!(violations(&mapping, &before, &after).is_empty());
    }

    #[test]
    fn a_single_painting_answers_for_both_presets_so_there_is_nothing_to_compare() {
        let before = rust("let x = 1;\n");
        let after = rust("let x = 2;\n");
        let mapping = painted(vec![(
            "Only one solution",
            vec![HumanTextEntry {
                operation: HumanTextOperation::Match,
                before: vec![span(0, 8, 0, 9)],
                after: vec![span(0, 8, 0, 9)],
            }],
        )]);

        assert!(violations(&mapping, &before, &after).is_empty());
    }

    // ── Invariant 3, the painted half ───────────────────────────────────────────────────────

    #[test]
    fn a_painting_that_marks_one_half_of_a_pair_is_a_violation() {
        // If a `(` is painted, its `)` is painted too: a one-sided bracket is not a convention
        // any preset follows.
        let before = rust("fn f() { g(); }\n");
        let after = rust("\n");
        let one_sided = painted(vec![("Only one solution", vec![deleted(7, 1)])]);
        let found = violations_of(3, &one_sided, &before, &after);
        assert_eq!(found.len(), 1, "got {found:?}");
        assert!(
            found[0].contains("paints \"{\" on row 1 but not its matching \"}\""),
            "got {found:?}"
        );
        // Both halves painted passes (`}` is column 14).
        let both = painted(vec![(
            "Only one solution",
            vec![deleted(7, 1), deleted(14, 1)],
        )]);
        assert!(violations_of(3, &both, &before, &after).is_empty());
    }

    #[test]
    fn only_a_leaf_whose_kind_is_its_own_text_is_a_delimiter() {
        // The second `(` is a `string_content` leaf that merely reads `(`, not a delimiter.
        let code = rust("fn f() { g(\"(\"); }\n");
        let pairs = delimiter_pairs(code.ast.as_ref().unwrap().root_node(), &code.contents);

        let mut kinds: Vec<(&str, usize)> = pairs
            .iter()
            .map(|(open, _)| (open.kind(), open.start_position().column))
            .collect();
        // Reported in stack order; only the set of pairs is the contract.
        kinds.sort_by_key(|(_, column)| *column);
        assert_eq!(
            kinds,
            vec![("(", 4), ("{", 7), ("(", 10)],
            "the `(` at column 12 is inside a string literal and must not be paired"
        );
    }

    // ── Invariant 9 ─────────────────────────────────────────────────────────────────────────

    fn survival_across_records(mapping: &HumanMapping, before: &Code, after: &Code) -> Vec<String> {
        violations(mapping, before, after)
            .into_iter()
            .filter(|v| v.contains("the tree mapping leaves unmatched"))
            .collect()
    }

    #[test]
    fn kept_text_between_two_edits_is_moved() {
        // `let a = f(b);` with `a` and `b` updated: `= f(` between them is kept text.
        let source = rust("let a = f(b);\n");
        let mut painted = labels(source.contents.len(), source.contents.len());
        painted[0][4] = Some(TextLabel::Update);
        painted[0][10] = Some(TextLabel::Update);
        let reported = kept_text_between_edits_is_moved("Extended", &painted, &source, &source);
        assert_eq!(reported.len(), 1, "got {reported:#?}");
        assert_eq!(reported[0].invariant, 37);
        assert_eq!(reported[0].sites, vec![site_on_row(0, 0, 5, 10)]);
        // Painted moved, it passes; a gap of whitespace alone is invariant 5's.
        painted[0][5..10].fill(Some(TextLabel::Move));
        assert!(
            kept_text_between_edits_is_moved("Extended", &painted, &source, &source).is_empty()
        );
        let mut spaced = labels(source.contents.len(), source.contents.len());
        spaced[0][4] = Some(TextLabel::Update);
        spaced[0][6] = Some(TextLabel::Update);
        assert!(kept_text_between_edits_is_moved("Extended", &spaced, &source, &source).is_empty());
    }

    fn updated_between(before: HumanTextSpan, after: HumanTextSpan) -> HumanTextEntry {
        HumanTextEntry {
            operation: HumanTextOperation::Match,
            before: vec![before],
            after: vec![after],
        }
    }

    #[test]
    fn a_digit_run_that_changed_length_is_painted_whole() {
        let (before, after) = (rust("let x = 6;\n"), rust("let x = 12;\n"));
        let part = painted(vec![
            (
                "Minimal",
                vec![updated_between(span(0, 8, 0, 9), span(0, 9, 0, 10))],
            ),
            (
                "Extended",
                vec![updated_between(span(0, 8, 0, 9), span(0, 8, 0, 10))],
            ),
        ]);
        let reported = digit_runs_are_painted_whole(&part, &before, &after);
        assert_eq!(reported.len(), 1, "got {reported:#?}");
        assert_eq!(reported[0].invariant, 38);
        assert_eq!(reported[0].painting.as_deref(), Some("Minimal"));
    }

    #[test]
    fn minimal_keeps_the_digits_a_run_of_one_length_shares() {
        // `100` -> `120` (`settings-example-sql`): `Minimal` paints the `0` -> `2` alone.
        let (before, after) = (rust("let x = 100;\n"), rust("let x = 120;\n"));
        let narrow = painted(vec![
            (
                "Minimal",
                vec![updated_between(span(0, 9, 0, 10), span(0, 9, 0, 10))],
            ),
            (
                "Extended",
                vec![updated_between(span(0, 8, 0, 11), span(0, 8, 0, 11))],
            ),
        ]);
        assert!(digit_runs_are_painted_whole(&narrow, &before, &after).is_empty());
        let whole = painted(vec![
            (
                "Minimal",
                vec![updated_between(span(0, 8, 0, 11), span(0, 8, 0, 11))],
            ),
            (
                "Extended",
                vec![updated_between(span(0, 8, 0, 11), span(0, 8, 0, 11))],
            ),
        ]);
        let reported = digit_runs_are_painted_whole(&whole, &before, &after);
        assert_eq!(reported.len(), 1, "got {reported:#?}");
        assert_eq!(reported[0].painting.as_deref(), Some("Minimal"));
    }

    #[test]
    fn a_new_list_head_takes_the_blank_after_its_comma() {
        // `[a]` -> `[x, a]`: `x,` inserted, and the blank after it comes with it.
        let (before, after) = (rust("let v = [a];\n"), rust("let v = [x, a];\n"));
        let mut painted = labels(before.contents.len(), after.contents.len());
        painted[1][9] = Some(TextLabel::Insert);
        painted[1][10] = Some(TextLabel::Insert);
        let reported = list_heads_take_their_blank("Extended", &painted, &before, &after);
        assert_eq!(reported.len(), 1, "got {reported:#?}");
        assert_eq!(reported[0].invariant, 39);
        assert_eq!(reported[0].sites, vec![site_on_row(1, 0, 11, 12)]);
        painted[1][11] = Some(TextLabel::Insert);
        assert!(list_heads_take_their_blank("Extended", &painted, &before, &after).is_empty());
    }

    #[test]
    fn the_blank_after_an_added_word_stays_unpainted() {
        // `let x` -> `let mut x`: ` mut` is the word with its blank; the blank after it is `x`'s.
        let (before, after) = (rust("let x = a;\n"), rust("let mut x = a;\n"));
        let mut painted = labels(before.contents.len(), after.contents.len());
        painted[1][3..7].fill(Some(TextLabel::Insert));
        assert!(blanks_after_added_words_stay("Extended", &painted, &before, &after).is_empty());
        painted[1][7] = Some(TextLabel::Insert);
        let reported = blanks_after_added_words_stay("Extended", &painted, &before, &after);
        assert_eq!(reported.len(), 1, "got {reported:#?}");
        assert_eq!(reported[0].invariant, 40);
        assert_eq!(reported[0].sites, vec![site_on_row(1, 0, 7, 8)]);
    }

    #[test]
    fn an_added_word_in_a_string_may_take_the_blank_after_it() {
        // `"a b"` -> `"a new b"`: inside a literal, rule 2.8 decides, not invariant 40.
        let (before, after) = (rust("let s = \"a b\";\n"), rust("let s = \"a new b\";\n"));
        let mut painted = labels(before.contents.len(), after.contents.len());
        painted[1][11..15].fill(Some(TextLabel::Insert));
        assert!(blanks_after_added_words_stay("Extended", &painted, &before, &after).is_empty());
    }

    #[test]
    fn a_member_dot_waits_for_earlier_paint() {
        // `s.label()` -> `s.name()` with nothing else on the row painted leaves the `.`.
        let (before, after) = (rust("let v = s.label();\n"), rust("let v = s.name();\n"));
        let mut painted = labels(before.contents.len(), after.contents.len());
        painted[0][10..15].fill(Some(TextLabel::Update));
        painted[1][10..14].fill(Some(TextLabel::Update));
        assert!(
            member_dots_wait_for_earlier_paint("Extended", &painted, &before, &after).is_empty()
        );
        painted[1][9] = Some(TextLabel::Update);
        let reported = member_dots_wait_for_earlier_paint("Extended", &painted, &before, &after);
        assert_eq!(reported.len(), 1, "got {reported:#?}");
        assert_eq!(reported[0].invariant, 41);
        assert_eq!(reported[0].sites, vec![site_on_row(1, 0, 9, 10)]);
        // With `v` updated earlier on the row, the `.` may join the update (rule 5.1).
        painted[1][4] = Some(TextLabel::Update);
        assert!(
            member_dots_wait_for_earlier_paint("Extended", &painted, &before, &after).is_empty()
        );
    }

    #[test]
    fn a_colours_hash_stays_when_its_digits_change() {
        let (before, after) = (rust("let c = \"#444\";\n"), rust("let c = \"#333\";\n"));
        let digits = painted(vec![(
            "Minimal",
            vec![updated_between(span(0, 10, 0, 13), span(0, 10, 0, 13))],
        )]);
        assert!(
            sigils_stay_when_their_names_change(&digits.text_mappings[0], &before, &after)
                .unwrap()
                .is_empty()
        );
        let with_hash = painted(vec![(
            "Minimal",
            vec![updated_between(span(0, 9, 0, 13), span(0, 9, 0, 13))],
        )]);
        let reported =
            sigils_stay_when_their_names_change(&with_hash.text_mappings[0], &before, &after)
                .unwrap();
        assert_eq!(reported.len(), 1, "got {reported:#?}");
        assert_eq!(reported[0].invariant, 42);
    }

    #[test]
    fn a_value_replaced_by_a_colour_takes_its_hash() {
        // `none` -> `#292b35` (vimscript-protesilaos-tempus-themes-vim-change-two-values) is not a
        // colour whose digits changed.
        let (before, after) = (rust("let c = \"none\";\n"), rust("let c = \"#292b35\";\n"));
        let replaced = painted(vec![(
            "Minimal",
            vec![updated_between(span(0, 9, 0, 13), span(0, 9, 0, 16))],
        )]);
        assert!(
            sigils_stay_when_their_names_change(&replaced.text_mappings[0], &before, &after)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_partly_kept_names_dollar_stays() {
        // `"$total"` -> `"$total_area"`: `_area` is added, and the `$` is not painted.
        let (before, after) = (
            rust("let s = \"$total\";\n"),
            rust("let s = \"$total_area\";\n"),
        );
        let added = painted(vec![(
            "Minimal",
            vec![HumanTextEntry {
                operation: HumanTextOperation::Insert,
                before: vec![],
                after: vec![span(0, 15, 0, 20)],
            }],
        )]);
        assert!(
            sigils_stay_when_their_names_change(&added.text_mappings[0], &before, &after)
                .unwrap()
                .is_empty()
        );
        let with_dollar = painted(vec![(
            "Minimal",
            vec![
                HumanTextEntry {
                    operation: HumanTextOperation::Insert,
                    before: vec![],
                    after: vec![span(0, 15, 0, 20)],
                },
                HumanTextEntry {
                    operation: HumanTextOperation::Match,
                    before: vec![span(0, 9, 0, 10)],
                    after: vec![span(0, 9, 0, 10)],
                },
            ],
        )]);
        let reported =
            sigils_stay_when_their_names_change(&with_dollar.text_mappings[0], &before, &after)
                .unwrap();
        // Only the after side's name is partly painted; the before side's `$` is not judged.
        assert_eq!(reported.len(), 1, "got {reported:#?}");
        assert_eq!(reported[0].invariant, 42);
        assert_eq!(reported[0].sites, vec![site_on_row(1, 0, 9, 10)]);
    }

    /// Label vectors rather than a built mapping: a synthetic pair contrived to make `TextDiff`
    /// emit a `Delete` would test the renderer instead of the rule.
    fn labels(before_len: usize, after_len: usize) -> PaintedLabels {
        [vec![None; before_len], vec![None; after_len]]
    }

    /// An `unmatched_bytes` mask saying every byte is unmatched - the gate held open.
    fn all_unmatched(before_len: usize, after_len: usize) -> [Vec<bool>; 2] {
        [vec![true; before_len], vec![true; after_len]]
    }

    #[test]
    fn a_painted_move_over_a_node_the_mapping_deletes_is_reported() {
        let source = rust("let value = 1;\n");
        let mut painted = labels(source.contents.len(), source.contents.len());
        let mut tree = labels(source.contents.len(), source.contents.len());
        for offset in 4..9 {
            painted[0][offset] = Some(TextLabel::Move);
            tree[0][offset] = Some(TextLabel::Delete);
        }

        let unmatched = all_unmatched(source.contents.len(), source.contents.len());
        let reported =
            move_against_unmatched("Minimal", &painted, &tree, &unmatched, &source, &source);
        assert_eq!(reported.len(), 1, "got {reported:#?}");
        assert!(
            reported[0].message.contains("5 byte(s) Move"),
            "got {reported:#?}"
        );
        assert!(reported[0].message.contains("Delete"), "got {reported:#?}");
        assert_eq!(reported[0].invariant, 9);
        // The five bytes are contiguous, so they collapse to one site rather than five.
        assert_eq!(
            reported[0].sites,
            vec![site_on_row(0, 0, 4, 9)],
            "got {reported:#?}"
        );
    }

    #[test]
    fn a_painted_move_over_a_node_the_mapping_inserts_is_reported() {
        let source = rust("let value = 1;\n");
        let mut painted = labels(source.contents.len(), source.contents.len());
        let mut tree = labels(source.contents.len(), source.contents.len());
        painted[1][4] = Some(TextLabel::Move);
        tree[1][4] = Some(TextLabel::Insert);

        let unmatched = all_unmatched(source.contents.len(), source.contents.len());
        let reported =
            move_against_unmatched("Extended", &painted, &tree, &unmatched, &source, &source);
        assert_eq!(reported.len(), 1, "got {reported:#?}");
        assert!(reported[0].message.contains("after"), "got {reported:#?}");
        assert_eq!(reported[0].sites, vec![site_on_row(1, 0, 4, 5)]);
    }

    /// The renderer says these bytes were deleted, but they sit in a node the mapping *matched*: a
    /// character edited out of a surviving leaf (`rust-rust-lang-rust-update-comment`).
    #[test]
    fn a_painted_move_the_renderer_deletes_from_inside_a_matched_node_is_not_reported() {
        let source = rust("let value = 1;\n");
        let mut painted = labels(source.contents.len(), source.contents.len());
        let mut tree = labels(source.contents.len(), source.contents.len());
        for offset in 4..9 {
            painted[0][offset] = Some(TextLabel::Move);
            tree[0][offset] = Some(TextLabel::Delete);
        }
        // Everything else is as in `a_painted_move_over_a_node_the_mapping_deletes_is_reported`,
        // which reports it; the mask is the only difference.
        let unmatched = [
            vec![false; source.contents.len()],
            vec![false; source.contents.len()],
        ];
        assert!(
            move_against_unmatched("Minimal", &painted, &tree, &unmatched, &source, &source)
                .is_empty(),
            "a tree-side Delete inside a matched node is the renderer, not a missing counterpart"
        );
    }

    /// The smallest node containing a byte decides: a matched node inside a deleted subtree reads
    /// as matched, while whitespace between that subtree's children keeps the deleted answer.
    #[test]
    fn unmatched_bytes_lets_a_matched_node_override_the_subtree_deleted_around_it() {
        let before = rust("fn f() { g(); }\n");
        let root = before.ast.as_ref().unwrap().root_node();
        let find = |text: &str| {
            let mut stack = vec![root];
            while let Some(node) = stack.pop() {
                if node.child_count() == 0 && &before.contents[node.byte_range()] == text {
                    return node;
                }
                let mut cursor = node.walk();
                for child in node.children(&mut cursor) {
                    stack.push(child);
                }
            }
            panic!("no leaf reads {text:?}");
        };
        let block = find("{").parent().expect("the brace's block");
        assert_eq!(block.kind(), "block");
        let call = find("g");

        let mut caches = Caches::default();
        // The whole block deleted, children included - so everything under it inherits the mark -
        // and one leaf inside it matched anyway, which is the case being drawn.
        caches.before_removed.insert(block.id(), true);
        caches.before_match.insert(call.id(), call.id());

        let mask = unmatched_bytes(root, before.contents.len(), 0, &[], &caches);
        assert!(
            mask[block.start_byte()],
            "the deleted block's own brace inherits the mark"
        );
        assert!(
            mask[block.start_byte() + 1],
            "and so does the space after it, which no node of its own covers"
        );
        assert!(
            !mask[call.start_byte()],
            "but the leaf the mapping matched does not"
        );
        assert!(
            !mask[0],
            "and nothing outside the block is touched - `fn` is unmarked, which is not unmatched"
        );
    }

    /// Not reported: a tree-side `Move` comes from `TextDiff::from`'s column-shift heuristic, so
    /// against a painted `Delete` it measures the renderer.
    #[test]
    fn a_painted_delete_over_a_node_the_renderer_calls_moved_is_not_reported() {
        let source = rust("let value = 1;\n");
        let mut painted = labels(source.contents.len(), source.contents.len());
        let mut tree = labels(source.contents.len(), source.contents.len());
        painted[0][4] = Some(TextLabel::Delete);
        tree[0][4] = Some(TextLabel::Move);

        assert!(
            move_against_unmatched(
                "Minimal",
                &painted,
                &tree,
                &all_unmatched(source.contents.len(), source.contents.len()),
                &source,
                &source
            )
            .is_empty(),
            "only a painted Move against an unmatched node is a contradiction"
        );
    }

    /// The two records differing about *granularity* is the ordinary case, not a contradiction.
    #[test]
    fn a_painted_move_the_mapping_calls_updated_is_not_reported() {
        let source = rust("let value = 1;\n");
        let mut painted = labels(source.contents.len(), source.contents.len());
        let mut tree = labels(source.contents.len(), source.contents.len());
        painted[0][4] = Some(TextLabel::Move);
        tree[0][4] = Some(TextLabel::Update);

        assert!(
            move_against_unmatched(
                "Minimal",
                &painted,
                &tree,
                &all_unmatched(source.contents.len(), source.contents.len()),
                &source,
                &source
            )
            .is_empty(),
            "an Update says the node survived too"
        );
    }

    /// A fixture with one ground truth and not the other has nothing to compare.
    #[test]
    fn a_fixture_with_no_tree_mapping_is_skipped() {
        let source = rust("fn f() { g(); }\n");
        let mapping = painted(vec![(
            "Only one solution",
            vec![HumanTextEntry {
                operation: HumanTextOperation::Match,
                before: vec![span(0, 9, 0, 10)],
                after: vec![span(0, 9, 0, 10)],
            }],
        )]);

        assert!(survival_across_records(&mapping, &source, &source).is_empty());
    }

    // ── Invariant 3, the mapped half ────────────────────────────────────────────────────────

    /// Every before node paired with the identically-positioned after node, except the nodes whose
    /// text is `mark_deleted`, which are recorded as deletions instead.
    fn mapping_with_deleted_text(before: &Code, after: &Code, mark_deleted: &str) -> HumanMapping {
        let before_root = before.ast.as_ref().unwrap().root_node();
        let after_root = after.ast.as_ref().unwrap().root_node();
        let mut entries = Vec::new();
        let mut stack = vec![(before_root, after_root)];
        while let Some((b, a)) = stack.pop() {
            let (before_path, after_path) = (path_for_node(b), path_for_node(a));
            if &before.contents[b.byte_range()] == mark_deleted {
                entries.push(HumanMappingEntry {
                    operation: HumanOperation::Delete,
                    before_path: Some(before_path),
                    after_path: None,
                });
            } else {
                entries.push(HumanMappingEntry {
                    operation: HumanOperation::Identical,
                    before_path: Some(before_path),
                    after_path: Some(after_path),
                });
            }
            for index in 0..b.child_count().min(a.child_count()) {
                stack.push((b.child(index).unwrap(), a.child(index).unwrap()));
            }
        }
        HumanMapping {
            entries,
            ..Default::default()
        }
    }

    #[test]
    fn a_deleted_paren_whose_partner_is_matched_is_reported() {
        let before = rust("fn f() { g(); }\n");
        let after = before.clone();
        let mut after = rust(&after.contents);
        after.ensure_parsed().unwrap();
        let mapping = mapping_with_deleted_text(&before, &after, "(");

        let found = violations(&mapping, &before, &after);
        assert!(
            found
                .iter()
                .any(|v| v.contains("as deleted but its matching")),
            "got {found:#?}"
        );
    }

    /// Every leaf in `code` whose text is exactly `text` and whose parent is `parent`, in document
    /// order. The parent is what keeps `fn f()`'s own parentheses out of a group about a call's.
    fn leaves_reading<'a>(code: &'a Code, text: &str, parent: &str) -> Vec<Node<'a>> {
        let root = code.ast.as_ref().unwrap().root_node();
        let mut found = Vec::new();
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            if node.child_count() == 0
                && &code.contents[node.byte_range()] == text
                && node
                    .parent()
                    .is_some_and(|node_parent| node_parent.kind() == parent)
            {
                found.push(node);
            }
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                stack.push(child);
            }
        }
        found.sort_by_key(Node::start_byte);
        found
    }

    #[test]
    fn a_delimiter_whose_group_leaves_it_free_contradicts_nothing() {
        // One call becomes two nested calls: 1:2 groups for `(` and for `)`. Pairing outer with
        // outer is consistent, but `representative_entries` sorts by start byte and takes the
        // outer opener with the *inner* closer, splitting both pairs.
        let before = rust("fn f() { g(x); }\n");
        let after = rust("fn f() { g(h(x)); }\n");

        let mut groups = Vec::new();
        for delimiter in ["(", ")"] {
            groups.push(super::super::MultiMapGroup {
                before_paths: leaves_reading(&before, delimiter, "arguments")
                    .iter()
                    .map(|node| path_for_node(*node))
                    .collect(),
                after_paths: leaves_reading(&after, delimiter, "arguments")
                    .iter()
                    .map(|node| path_for_node(*node))
                    .collect(),
                operation: HumanOperation::Identical,
                with_children: false,
                pairing: super::super::GroupPairing::AnyOneToOne,
            });
        }
        assert_eq!(groups[0].before_paths.len(), 1);
        assert_eq!(
            groups[0].after_paths.len(),
            2,
            "the after side nests two calls"
        );

        let mapping = HumanMapping {
            groups,
            ..Default::default()
        };

        assert!(
            violations(&mapping, &before, &after).is_empty(),
            "a member the group could leave over states nothing to contradict"
        );
    }

    #[test]
    fn an_all_to_all_group_member_is_a_claim_under_every_reading() {
        // One statement duplicated under an all-to-all group: a leaf inside either copy has a
        // twin, so nothing is undecided and nothing is objected to.
        let before = rust("fn f() { g(); }\n");
        let after = rust("fn f() { g(); g(); }\n");
        let before_root = before.ast.as_ref().unwrap().root_node();
        let after_root = after.ast.as_ref().unwrap().root_node();
        fn statements<'t>(root: Node<'t>) -> Vec<Node<'t>> {
            let body = root
                .child(0)
                .and_then(|f| f.child_by_field_name("body"))
                .expect("fn f has a body");
            let mut cursor = body.walk();
            body.named_children(&mut cursor).collect()
        }
        let before_statements = statements(before_root);
        let after_statements = statements(after_root);
        assert_eq!((before_statements.len(), after_statements.len()), (1, 2));

        let group = |pairing| super::super::MultiMapGroup {
            before_paths: before_statements
                .iter()
                .map(|n| path_for_node(*n))
                .collect(),
            after_paths: after_statements.iter().map(|n| path_for_node(*n)).collect(),
            operation: HumanOperation::Identical,
            with_children: true,
            pairing,
        };
        fn leaf_of<'t>(statement: Node<'t>) -> Node<'t> {
            let mut node = statement;
            while let Some(first) = node.child(0) {
                node = first;
            }
            node
        }

        let open = HumanMapping {
            groups: vec![group(super::super::GroupPairing::AnyOneToOne)],
            ..Default::default()
        };
        let context = TreeContext::build(&open, before_root, after_root);
        let undecided = (0..2)
            .filter(|i| {
                matches!(
                    context.status(leaf_of(after_statements[*i]), 1),
                    LeafStatus::Undecided
                )
            })
            .count();
        assert_eq!(
            undecided, 1,
            "one copy is the leftover the group leaves open"
        );

        let all = HumanMapping {
            groups: vec![group(super::super::GroupPairing::AllToAll)],
            ..Default::default()
        };
        let context = TreeContext::build(&all, before_root, after_root);
        for statement in &after_statements {
            assert!(
                matches!(context.status(leaf_of(*statement), 1), LeafStatus::Same(_)),
                "every copy's leaf has a twin in the original"
            );
        }
        assert!(
            violations(&all, &before, &after).is_empty(),
            "{:#?}",
            violations(&all, &before, &after)
        );
    }

    #[test]
    fn a_delimiter_its_group_pins_is_still_checked() {
        // A 1:1 group matches its only member under every pairing it admits, so "matched" here is
        // a claim the group really makes - and an entry deleting the partner contradicts it.
        let before = rust("fn f() { g(); }\n");
        let after = rust("fn f() { g(); }\n");

        let open = leaves_reading(&before, "(", "arguments");
        let after_open = leaves_reading(&after, "(", "arguments");
        let close = leaves_reading(&before, ")", "arguments");
        let mapping = HumanMapping {
            entries: vec![HumanMappingEntry {
                operation: HumanOperation::Delete,
                before_path: Some(path_for_node(close[0])),
                after_path: None,
            }],
            groups: vec![super::super::MultiMapGroup {
                before_paths: vec![path_for_node(open[0])],
                after_paths: vec![path_for_node(after_open[0])],
                operation: HumanOperation::Identical,
                with_children: false,
                pairing: super::super::GroupPairing::AnyOneToOne,
            }],
            ..Default::default()
        };

        let found = violations(&mapping, &before, &after);
        assert!(
            found
                .iter()
                .any(|v| v.contains("as matched but its matching")),
            "got {found:#?}"
        );
    }

    #[test]
    fn a_mapping_that_says_nothing_about_a_delimiter_contradicts_nothing() {
        // No entries at all: every node is `Unmarked`, so no pair has two claims to compare.
        let before = rust("fn f() { g(); }\n");
        let after = rust("fn f() { g(); }\n");

        assert!(violations(&HumanMapping::default(), &before, &after).is_empty());
    }

    #[test]
    fn a_pair_with_a_parse_error_between_its_halves_is_skipped() {
        // tree-sitter recovers from the stray `@` by inventing structure; whatever braces it pairs
        // across that region are not pairs anybody wrote.
        let before = rust("fn f() { @ }\n");
        let after = rust("fn f() { @ }\n");
        assert!(
            !error_ranges(before.ast.as_ref().unwrap().root_node()).is_empty(),
            "this test is only meaningful if the source really does fail to parse"
        );
        let mapping = mapping_with_deleted_text(&before, &after, "{");

        assert!(
            violations(&mapping, &before, &after).is_empty(),
            "a pair straddling an ERROR must not be checked"
        );
    }

    // ── The assertion wrappers ──────────────────────────────────────────────────────────────

    #[test]
    fn the_delimiter_table_pairs_every_opener_with_at_least_one_closer() {
        for (open, closers) in DELIMITERS {
            assert!(!closers.is_empty(), "{open} has no closer");
            assert!(closers.iter().all(|closer| is_closer(closer)));
            assert!(closers_of(open).is_some());
        }
    }

    // ── Invariants 10-15 ────────────────────────────────────────────────────────────────────

    /// A mapping built from the two texts alone: equal subtrees are `Identical`, differing leaves
    /// of one kind are `Update`, differing interior nodes are `MatchButNotIdentical` with their
    /// children paired by index, and leftover children are `Delete`/`Insert`.
    fn mapping_by_text(before: &Code, after: &Code) -> HumanMapping {
        fn walk(b: Node, a: Node, before: &str, after: &str, entries: &mut Vec<HumanMappingEntry>) {
            let entry = |operation, b: Option<Node>, a: Option<Node>| HumanMappingEntry {
                operation,
                before_path: b.map(path_for_node),
                after_path: a.map(path_for_node),
            };
            if before[b.byte_range()] == after[a.byte_range()] {
                entries.push(entry(HumanOperation::Identical, Some(b), Some(a)));
                return;
            }
            if b.child_count() == 0 && a.child_count() == 0 {
                entries.push(entry(HumanOperation::Update, Some(b), Some(a)));
                return;
            }
            entries.push(entry(
                HumanOperation::MatchButNotIdentical,
                Some(b),
                Some(a),
            ));
            let shared = b.child_count().min(a.child_count());
            for index in 0..shared {
                walk(
                    b.child(index).unwrap(),
                    a.child(index).unwrap(),
                    before,
                    after,
                    entries,
                );
            }
            for index in shared..b.child_count() {
                entries.push(entry(
                    HumanOperation::DeleteWithChildren,
                    Some(b.child(index).unwrap()),
                    None,
                ));
            }
            for index in shared..a.child_count() {
                entries.push(entry(
                    HumanOperation::InsertWithChildren,
                    None,
                    Some(a.child(index).unwrap()),
                ));
            }
        }
        let mut entries = Vec::new();
        walk(
            before.ast.as_ref().unwrap().root_node(),
            after.ast.as_ref().unwrap().root_node(),
            &before.contents,
            &after.contents,
            &mut entries,
        );
        HumanMapping {
            entries,
            ..Default::default()
        }
    }

    fn with_painting(
        mut mapping: HumanMapping,
        name: &str,
        entries: Vec<HumanTextEntry>,
    ) -> HumanMapping {
        mapping.text_mappings.push(NamedTextMapping {
            name: name.to_string(),
            mapping: HumanTextMapping { entries },
        });
        mapping
    }

    fn inserted(at: usize, count: usize) -> HumanTextEntry {
        HumanTextEntry {
            operation: HumanTextOperation::Insert,
            before: Vec::new(),
            after: vec![span(0, at, 0, at + count)],
        }
    }

    fn matched(before: (usize, usize), after: (usize, usize)) -> HumanTextEntry {
        HumanTextEntry {
            operation: HumanTextOperation::Match,
            before: vec![span(0, before.0, 0, before.1)],
            after: vec![span(0, after.0, 0, after.1)],
        }
    }

    fn violations_mentioning(
        mapping: &HumanMapping,
        before: &Code,
        after: &Code,
        phrase: &str,
    ) -> Vec<String> {
        violations(mapping, before, after)
            .into_iter()
            .filter(|v| v.contains(phrase))
            .collect()
    }

    fn violations_of(
        invariant: u8,
        mapping: &HumanMapping,
        before: &Code,
        after: &Code,
    ) -> Vec<String> {
        ground_truth_invariant_violations_for(mapping, before, after)
            .expect("checks run")
            .into_iter()
            .filter(|violation| violation.invariant == invariant)
            .map(|violation| violation.message)
            .collect()
    }

    // ── Invariant 12: multi-node groups ────────────────────────────────────────────────────

    fn shell(source: &str) -> Code {
        Code::from_string(source, &Language::ShellScript)
    }

    /// The 2-before-nodes-to-1-after-node shape of
    /// shellscript-scikit-learn-scikit-learn-string-to-regex: a quoted pattern's `string_content`
    /// and its trailing `$` are consecutive children of `string`; unquoted, the pattern is one
    /// `regex`. Grouped all-to-all with `MatchButNotIdentical`.
    fn quoted_pattern_group(before: &Code, after: &Code) -> super::super::MultiMapGroup {
        let content = leaves_reading(before, "^[0-9]+", "string");
        let dollar = leaves_reading(before, "$", "string");
        let regexes = nodes_of_kind(after, "regex");
        assert_eq!(
            (content.len(), dollar.len(), regexes.len()),
            (1, 1, 1),
            "the quoted pattern parses into `string_content` + `$`, the bare one into one `regex`"
        );
        super::super::MultiMapGroup {
            before_paths: [content[0], dollar[0]]
                .iter()
                .map(|node| path_for_node(*node))
                .collect(),
            after_paths: vec![path_for_node(regexes[0])],
            operation: HumanOperation::MatchButNotIdentical,
            with_children: false,
            pairing: super::super::GroupPairing::AllToAll,
        }
    }

    /// Every node of `kind` in `code`, in document order.
    fn nodes_of_kind<'a>(code: &'a Code, kind: &str) -> Vec<Node<'a>> {
        let root = code.ast.as_ref().unwrap().root_node();
        let mut found = Vec::new();
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            if node.kind() == kind {
                found.push(node);
            }
            let mut cursor = node.walk();
            stack.extend(node.children(&mut cursor));
        }
        found.sort_by_key(Node::start_byte);
        found
    }

    #[test]
    fn a_multi_node_group_forming_a_sequence_is_judged_as_one_sequence() {
        // `"^[0-9]+$"` -> `^[0-9]+$`: the two before members sit consecutively under `string` and
        // read together exactly what the one `regex` reads, so even a painting that marks only
        // the removed quotes leaves no edited-but-unpainted sequence.
        let before = shell("[[ $v =~ \"^[0-9]+$\" ]]\n");
        let after = shell("[[ $v =~ ^[0-9]+$ ]]\n");
        let string = nodes_of_kind(&before, "string");
        assert_eq!(string.len(), 1);
        let quote_deletes: Vec<HumanTextEntry> = {
            let mut cursor = string[0].walk();
            string[0]
                .children(&mut cursor)
                .filter(|child| child.kind() == "\"")
                .map(|quote| deleted(quote.start_position().column, 1))
                .collect()
        };
        assert_eq!(quote_deletes.len(), 2);
        let mapping = with_painting(
            HumanMapping {
                groups: vec![quoted_pattern_group(&before, &after)],
                ..Default::default()
            },
            "Minimal",
            quote_deletes,
        );

        let found = violations_of(12, &mapping, &before, &after);
        assert!(
            found.is_empty(),
            "the sequence reads the same on both sides: {found:?}"
        );
    }

    #[test]
    fn a_sequence_group_whose_text_changed_is_one_violation_not_one_per_member() {
        // Same shape, but the pattern itself changed (`+` -> `*`): the sequence reads differently,
        // and with nothing painted the invariant fires once for the whole group.
        let before = shell("[[ $v =~ \"^[0-9]+$\" ]]\n");
        let after = shell("[[ $v =~ ^[0-9]*$ ]]\n");
        let mapping = with_painting(
            HumanMapping {
                groups: vec![quoted_pattern_group(&before, &after)],
                ..Default::default()
            },
            "Minimal",
            Vec::new(),
        );

        let found = violations_of(12, &mapping, &before, &after);
        assert_eq!(found.len(), 1, "one violation per group, got {found:?}");
        assert!(
            found[0].contains("1 edited leaf/leaves")
                && found[0].contains("`^[0-9]+$` becoming `^[0-9]*$`"),
            "the whole sequence is the edit: {found:?}"
        );
    }

    #[test]
    fn a_multi_node_group_not_in_a_sequence_is_left_alone() {
        // `g(a, b)` -> `g(ab)`: the two before members are separated by the `,`, so they are not
        // one sequence; the group says the nodes changed but not what they changed as, and the
        // invariant stays silent even with nothing painted.
        let before = rust("fn f() { g(a, b); }\n");
        let after = rust("fn f() { g(ab); }\n");
        let a = leaves_reading(&before, "a", "arguments");
        let b = leaves_reading(&before, "b", "arguments");
        let ab = leaves_reading(&after, "ab", "arguments");
        assert_eq!((a.len(), b.len(), ab.len()), (1, 1, 1));
        let mapping = with_painting(
            HumanMapping {
                groups: vec![super::super::MultiMapGroup {
                    before_paths: vec![path_for_node(a[0]), path_for_node(b[0])],
                    after_paths: vec![path_for_node(ab[0])],
                    operation: HumanOperation::MatchButNotIdentical,
                    with_children: false,
                    pairing: super::super::GroupPairing::AllToAll,
                }],
                ..Default::default()
            },
            "Minimal",
            Vec::new(),
        );

        let found = violations_of(12, &mapping, &before, &after);
        assert!(found.is_empty(), "not a sequence, so no claim: {found:?}");
    }

    /// Invariant 16 skips a multi-map group's members: 2 nodes becoming 1 is not a 1:1 rename,
    /// so which word differs is not defined (csharp-lidarr-lidarr-small-but-complex-mapping:
    /// `FindByProviderId` and `Delete` both becoming `DeleteByProviderId`).
    #[test]
    fn a_multi_map_groups_identifier_is_not_judged_as_a_rename() {
        let before = rust("let a = FindByProviderId;\nlet b = Delete;\n");
        let after = rust("let a = DeleteByProviderId;\n");
        fn ident<'a>(code: &'a Code, text: &str) -> Node<'a> {
            nodes_of_kind(code, "identifier")
                .into_iter()
                .find(|node| &code.contents[node.byte_range()] == text)
                .unwrap()
        }
        // The 1:1 entry the caches pair `FindByProviderId` with, plus the 2-to-1 group.
        let pair = super::super::HumanMappingEntry {
            operation: HumanOperation::MatchButNotIdentical,
            before_path: Some(path_for_node(ident(&before, "FindByProviderId"))),
            after_path: Some(path_for_node(ident(&after, "DeleteByProviderId"))),
        };
        let grouped = with_painting(
            HumanMapping {
                entries: vec![pair.clone()],
                groups: vec![super::super::MultiMapGroup {
                    before_paths: vec![
                        path_for_node(ident(&before, "FindByProviderId")),
                        path_for_node(ident(&before, "Delete")),
                    ],
                    after_paths: vec![path_for_node(ident(&after, "DeleteByProviderId"))],
                    operation: HumanOperation::MatchButNotIdentical,
                    with_children: false,
                    pairing: super::super::GroupPairing::AllToAll,
                }],
                ..Default::default()
            },
            "Minimal",
            Vec::new(),
        );
        let found = violations_of(16, &grouped, &before, &after);
        assert!(
            found.is_empty(),
            "a multi-map member is not a 1:1 rename: {found:?}"
        );
        // Control: the same pair without the group is a rename and is judged.
        let plain = with_painting(
            HumanMapping {
                entries: vec![pair],
                ..Default::default()
            },
            "Minimal",
            Vec::new(),
        );
        assert_eq!(
            violations_of(16, &plain, &before, &after).len(),
            2,
            "without the group the pair is a rename, one violation per side"
        );
    }

    // ── Invariant 33 ────────────────────────────────────────────────────────────────────────

    /// [`mapping_by_text`], except that a node whose children are the same texts in another order
    /// pairs each child with an unused one that reads the same: a reordering mapped as moves.
    fn mapping_by_text_with_moves(before: &Code, after: &Code) -> HumanMapping {
        let mut mapping = mapping_by_text(before, after);
        let (before_root, after_root) = (
            before.ast.as_ref().unwrap().root_node(),
            after.ast.as_ref().unwrap().root_node(),
        );
        let mut stack = vec![(before_root, after_root)];
        while let Some((b, a)) = stack.pop() {
            let text = |node: Node, contents: &str| contents[node.byte_range()].to_string();
            let mut cursor = b.walk();
            let before_children: Vec<Node> = b.children(&mut cursor).collect();
            let mut cursor = a.walk();
            let after_children: Vec<Node> = a.children(&mut cursor).collect();
            let mut before_texts: Vec<String> = before_children
                .iter()
                .map(|n| text(*n, &before.contents))
                .collect();
            let mut after_texts: Vec<String> = after_children
                .iter()
                .map(|n| text(*n, &after.contents))
                .collect();
            let reordered = before_texts != after_texts && {
                before_texts.sort();
                after_texts.sort();
                before_texts == after_texts
            };
            if !reordered {
                for (b, a) in before_children.iter().zip(&after_children) {
                    stack.push((*b, *a));
                }
                continue;
            }
            let under = |path: &[String], parent: Node| {
                let parent = path_for_node(parent);
                path.len() > parent.len() && path[..parent.len()] == parent[..]
            };
            mapping.entries.retain(|entry| {
                !entry
                    .before_path
                    .as_deref()
                    .is_some_and(|path| under(path, b))
                    && !entry
                        .after_path
                        .as_deref()
                        .is_some_and(|path| under(path, a))
            });
            let mut used = vec![false; after_children.len()];
            for child in &before_children {
                let twin = (0..after_children.len())
                    .find(|&i| {
                        !used[i]
                            && text(after_children[i], &after.contents)
                                == text(*child, &before.contents)
                    })
                    .unwrap();
                used[twin] = true;
                mapping.entries.push(HumanMappingEntry {
                    operation: HumanOperation::Identical,
                    before_path: Some(path_for_node(*child)),
                    after_path: Some(path_for_node(after_children[twin])),
                });
            }
        }
        mapping
    }

    #[test]
    fn a_reordering_mapped_by_position_is_reported() {
        let (before, after) = (rust("f([a, b, c]);\n"), rust("f([c, a, b]);\n"));
        let found = violations_of(33, &mapping_by_text(&before, &after), &before, &after);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("same 3 elements"), "{found:?}");
    }

    #[test]
    fn a_reordering_mapped_as_moves_passes() {
        let (before, after) = (rust("f([a, b, c]);\n"), rust("f([c, a, b]);\n"));
        let mapping = mapping_by_text_with_moves(&before, &after);
        assert!(violations_of(33, &mapping, &before, &after).is_empty());
    }

    #[test]
    fn equal_elements_are_interchangeable() {
        let (before, after) = (rust("f([a, a, b]);\n"), rust("f([a, b, a]);\n"));
        let mapping = mapping_by_text_with_moves(&before, &after);
        assert!(violations_of(33, &mapping, &before, &after).is_empty());
    }

    /// One element edited, or the punctuation changed: not only an order, so not judged.
    #[test]
    fn a_reordering_with_another_change_is_not_judged() {
        for (before, after) in [
            ("f([a, b, c]);\n", "f([c, a, d]);\n"),
            ("f([a, b]);\n", "f([b, a,]);\n"),
        ] {
            let (before, after) = (rust(before), rust(after));
            let found = violations_of(33, &mapping_by_text(&before, &after), &before, &after);
            assert!(found.is_empty(), "{found:?}");
        }
    }

    // ── Invariant 34 ────────────────────────────────────────────────────────────────────────

    /// `mapping` with the after partners of the entries ending in `,:first` and `,:second`
    /// swapped: the commas re-paired by hand.
    fn with_commas_swapped(mut mapping: HumanMapping, first: usize, second: usize) -> HumanMapping {
        let ends_in = |path: &Option<Vec<String>>, index: usize| {
            path.as_ref()
                .and_then(|path| path.last())
                .is_some_and(|last| *last == format!(",:{index}"))
        };
        let a = mapping
            .entries
            .iter()
            .position(|entry| ends_in(&entry.after_path, first))
            .unwrap();
        let b = mapping
            .entries
            .iter()
            .position(|entry| ends_in(&entry.after_path, second))
            .unwrap();
        let (left, right) = (
            mapping.entries[a].after_path.clone(),
            mapping.entries[b].after_path.clone(),
        );
        mapping.entries[a].after_path = right;
        mapping.entries[b].after_path = left;
        mapping
    }

    /// `[a, b]` -> `[b, a]`: neither element has a comma on both sides, so the one comma pairs
    /// with the one comma, which is also its position.
    #[test]
    fn a_swap_keeps_its_one_comma() {
        let (before, after) = (rust("f([a, b]);\n"), rust("f([b, a]);\n"));
        let mapping = mapping_by_text_with_moves(&before, &after);
        assert!(violations_of(34, &mapping, &before, &after).is_empty());
    }

    /// `[a, b, c]` -> `[c, a, b]`: `a` has a comma on both sides and takes it along, so pairing
    /// the commas by position is wrong.
    #[test]
    fn a_comma_left_behind_by_its_element_is_reported() {
        let (before, after) = (rust("f([a, b, c]);\n"), rust("f([c, a, b]);\n"));
        let positional = mapping_by_text_with_moves(&before, &after);
        let found = violations_of(34, &positional, &before, &after);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("2 of its 4"), "{found:?}");
        // `a`'s comma is the first before and the second after; `b`'s old one takes `c`'s new one.
        let by_rule = with_commas_swapped(positional, 1, 2);
        assert!(violations_of(34, &by_rule, &before, &after).is_empty());
    }

    /// A comma painted inserted in a strict reordering is reported against that painting.
    #[test]
    fn a_comma_painted_inserted_in_a_reordering_is_reported() {
        let (before, after) = (rust("f([a, b]);\n"), rust("f([b, a]);\n"));
        let mapping = with_painting(
            mapping_by_text_with_moves(&before, &after),
            "Minimal",
            vec![inserted(4, 1)],
        );
        let found = violations_of(34, &mapping, &before, &after);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("painting 'Minimal'"), "{found:?}");
    }

    // ── Invariant 24 ────────────────────────────────────────────────────────────────────────

    #[test]
    fn an_inserted_call_takes_its_dot() {
        let (before, after) = (rust("a.b();\n"), rust("a.b().c();\n"));
        let mapping = with_painting(
            mapping_by_text(&before, &after),
            "Extended",
            vec![inserted(5, 4)],
        );
        assert!(violations_of(24, &mapping, &before, &after).is_empty());
    }

    #[test]
    fn an_inserted_call_leaving_its_dot_behind_is_reported() {
        let (before, after) = (rust("a.b();\n"), rust("a.b().c();\n"));
        let mapping = with_painting(
            mapping_by_text(&before, &after),
            "Extended",
            vec![inserted(6, 3)],
        );
        let found = violations_of(24, &mapping, &before, &after);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("after row 1 paints the `.` before `c` apart from the member"),
            "{found:?}"
        );
    }

    #[test]
    fn a_renamed_member_leaves_its_dot_alone() {
        let (before, after) = (rust("a.b();\n"), rust("a.c();\n"));
        let mapping = with_painting(
            mapping_by_text(&before, &after),
            "Extended",
            vec![matched((2, 3), (2, 3))],
        );
        assert!(violations_of(24, &mapping, &before, &after).is_empty());
    }

    #[test]
    fn a_dot_ending_its_row_goes_with_the_object() {
        let (before, after) = (rust("a.b();\n"), rust("a.b().\nc();\n"));
        let insert = |spans| HumanTextEntry {
            operation: HumanTextOperation::Insert,
            before: Vec::new(),
            after: spans,
        };
        let member_only = with_painting(
            mapping_by_text(&before, &after),
            "Extended",
            vec![insert(vec![span(1, 0, 1, 3)])],
        );
        assert!(violations_of(24, &member_only, &before, &after).is_empty());
        let with_dot = with_painting(
            mapping_by_text(&before, &after),
            "Extended",
            vec![insert(vec![span(0, 5, 0, 6), span(1, 0, 1, 3)])],
        );
        let found = violations_of(24, &with_dot, &before, &after);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("apart from the object before it"),
            "{found:?}"
        );
    }

    // ── Invariant 25 ────────────────────────────────────────────────────────────────────────

    #[test]
    fn an_inserted_statement_takes_its_semicolon() {
        let (before, after) = (rust("f();\n"), rust("f();\ng();\n"));
        let insert = |end_column| HumanTextEntry {
            operation: HumanTextOperation::Insert,
            before: Vec::new(),
            after: vec![span(1, 0, 1, end_column)],
        };
        let whole = with_painting(
            mapping_by_text(&before, &after),
            "Extended",
            vec![insert(4)],
        );
        assert!(violations_of(25, &whole, &before, &after).is_empty());
        let without_semicolon = with_painting(
            mapping_by_text(&before, &after),
            "Extended",
            vec![insert(3)],
        );
        let found = violations_of(25, &without_semicolon, &before, &after);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains(
                "after row 2 paints the removed `expression_statement` insert at its start but \
                 its `;` unpainted"
            ),
            "{found:?}"
        );
    }

    /// `x.run();` -> `Object y = x.run();`: the call survives inside the new declaration, and the
    /// `;` is paired with `;` when `semicolon_survives`, else deleted and inserted.
    fn declaration_around_a_call(semicolon_survives: bool) -> (Code, Code, HumanMapping) {
        let java = |source: &str| Code::from_string(source, &Language::Java);
        let (before, after) = (
            java("class A { void m() { x.run(); } }\n"),
            java("class A { void m() { Object y = x.run(); } }\n"),
        );
        let first = |code: &Code, kind: &str| -> Vec<String> {
            let root = code.ast.as_ref().expect("parsed").root_node();
            path_for_node(crate::test::helper::find_first_of_kind(root, kind).expect("present"))
        };
        let statement = first(&before, "expression_statement");
        let declaration = first(&after, "local_variable_declaration");
        let mut mapping = mapping_by_text(&before, &after);
        // The positional walk pairs the two statements; this mapping does not.
        mapping.entries.retain(|entry| {
            !entry
                .before_path
                .as_ref()
                .is_some_and(|path| path.starts_with(&statement))
                && !entry
                    .after_path
                    .as_ref()
                    .is_some_and(|path| path.starts_with(&declaration))
        });
        let entry = |operation, before_path, after_path| HumanMappingEntry {
            operation,
            before_path,
            after_path,
        };
        let child = |path: &[String], step: &str| -> Vec<String> {
            let mut path = path.to_vec();
            path.push(step.to_string());
            path
        };
        let declarator = child(&declaration, "variable_declarator:1");
        mapping.entries.extend([
            entry(HumanOperation::Delete, Some(statement.clone()), None),
            entry(HumanOperation::Insert, None, Some(declaration.clone())),
            entry(
                HumanOperation::InsertWithChildren,
                None,
                Some(child(&declaration, "type_identifier:1")),
            ),
            entry(HumanOperation::Insert, None, Some(declarator.clone())),
            entry(
                HumanOperation::InsertWithChildren,
                None,
                Some(child(&declarator, "identifier:1")),
            ),
            entry(
                HumanOperation::InsertWithChildren,
                None,
                Some(child(&declarator, "=:1")),
            ),
            entry(
                HumanOperation::Identical,
                Some(child(&statement, "method_invocation:1")),
                Some(child(&declarator, "method_invocation:1")),
            ),
        ]);
        let (before_semicolon, after_semicolon) =
            (child(&statement, ";:1"), child(&declaration, ";:1"));
        if semicolon_survives {
            mapping.entries.push(entry(
                HumanOperation::Identical,
                Some(before_semicolon),
                Some(after_semicolon),
            ));
        } else {
            mapping.entries.extend([
                entry(
                    HumanOperation::DeleteWithChildren,
                    Some(before_semicolon),
                    None,
                ),
                entry(
                    HumanOperation::InsertWithChildren,
                    None,
                    Some(after_semicolon),
                ),
            ]);
        }
        // Only `Object y = ` is painted: the call and the `;` read as they did.
        let at = after.contents.find("Object").expect("present");
        let mapping = with_painting(mapping, "Extended", vec![inserted(at, "Object y = ".len())]);
        (before, after, mapping)
    }

    // ── Invariant 26 ────────────────────────────────────────────────────────────────────────

    /// `mapping_by_text`'s mapping of `before`/`after` with the first `;` pair replaced by
    /// `replacement`.
    fn with_semicolons(
        before: &Code,
        after: &Code,
        replacement: impl Fn(Vec<String>, Vec<String>) -> Vec<HumanMappingEntry>,
    ) -> HumanMapping {
        let mut mapping = mapping_by_text(before, after);
        let index = mapping
            .entries
            .iter()
            .position(|entry| {
                entry
                    .before_path
                    .as_ref()
                    .and_then(|path| path.last())
                    .is_some_and(|step| step.starts_with(";:"))
            })
            .expect("a paired `;`");
        let entry = mapping.entries.remove(index);
        mapping.entries.extend(replacement(
            entry.before_path.expect("before"),
            entry.after_path.expect("after"),
        ));
        mapping
    }

    #[test]
    fn a_paired_statement_keeps_its_semicolon_paired() {
        let (before, after) = (rust("x = 1;\n"), rust("x = 2;\n"));
        let paired = mapping_by_text(&before, &after);
        assert!(violations_of(26, &paired, &before, &after).is_empty());

        let traded = with_semicolons(&before, &after, |before_path, after_path| {
            vec![
                HumanMappingEntry {
                    operation: HumanOperation::Delete,
                    before_path: Some(before_path),
                    after_path: None,
                },
                HumanMappingEntry {
                    operation: HumanOperation::Insert,
                    before_path: None,
                    after_path: Some(after_path),
                },
            ]
        });
        let found = violations_of(26, &traded, &before, &after);
        assert_eq!(
            found,
            [
                "the `expression_statement` on before row 1 is paired with the \
             `expression_statement` on after row 1, but its `;` is deleted rather than paired \
             with that statement's own - a `;` goes with its statement"
            ]
        );
    }

    #[test]
    fn a_removed_statement_takes_its_semicolon_along() {
        let (before, after) = (rust("a();\n"), rust("b();\n"));
        // Both statements removed, every node split into a delete and an insert, but the `;`
        // paired.
        let mut mapping = mapping_by_text(&before, &after);
        mapping.entries = mapping
            .entries
            .into_iter()
            .flat_map(|entry| {
                let semicolon = entry
                    .before_path
                    .as_ref()
                    .and_then(|path| path.last())
                    .is_some_and(|step| step.starts_with(";:"));
                if semicolon {
                    return vec![entry];
                }
                vec![
                    HumanMappingEntry {
                        operation: HumanOperation::Delete,
                        before_path: entry.before_path,
                        after_path: None,
                    },
                    HumanMappingEntry {
                        operation: HumanOperation::Insert,
                        before_path: None,
                        after_path: entry.after_path,
                    },
                ]
            })
            .collect();
        let found = violations_of(26, &mapping, &before, &after);
        assert_eq!(
            found,
            [
                "the `expression_statement` on before row 1 is deleted, but its `;` is paired with \
             the `;` on after row 1 - a `;` leaves with its statement"
            ]
        );
    }

    #[test]
    fn a_new_statement_around_a_surviving_value_may_keep_its_semicolon() {
        for semicolon_survives in [true, false] {
            let (before, after, mapping) = declaration_around_a_call(semicolon_survives);
            let found = violations_of(26, &mapping, &before, &after);
            assert!(found.is_empty(), "{found:?}");
        }
    }

    #[test]
    fn a_new_statement_around_a_surviving_value_keeps_the_surviving_semicolon() {
        let (before, after, mapping) = declaration_around_a_call(true);
        let found = violations_of(25, &mapping, &before, &after);
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn a_new_statement_around_a_surviving_value_takes_a_new_semicolon() {
        let (before, after, mapping) = declaration_around_a_call(false);
        let found = violations_of(25, &mapping, &before, &after);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("`local_variable_declaration` insert at its start"),
            "{found:?}"
        );
    }

    #[test]
    fn a_paired_statement_may_keep_its_semicolon() {
        let (before, after) = (rust("x = 1;\n"), rust("y = 1;\n"));
        let mapping = with_painting(
            mapping_by_text(&before, &after),
            "Extended",
            vec![deleted(0, 1), inserted(0, 1)],
        );
        assert!(violations_of(25, &mapping, &before, &after).is_empty());
    }

    #[test]
    fn a_paired_leaf_painted_gone_and_new_is_reported() {
        let (before, after) = (rust("let x = 1;\n"), rust("let x = 1;\n"));
        let mapping = with_painting(
            mapping_by_text(&before, &after),
            "Extended",
            vec![deleted(4, 1), inserted(4, 1)],
        );
        let found = violations_mentioning(
            &mapping,
            &before,
            &after,
            "gone on one side and new on the other",
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("on before row 1 and after row 1 - the first is `x`"),
            "{found:?}"
        );
    }

    #[test]
    fn an_updated_leaf_painted_gone_and_new_is_reported() {
        let (before, after) = (rust("let x = 1;\n"), rust("let y = 1;\n"));
        let split = with_painting(
            mapping_by_text(&before, &after),
            "Extended",
            vec![deleted(4, 1), inserted(4, 1)],
        );
        let found = violations_of(27, &split, &before, &after);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains(
                "that the tree mapping pairs as one edit, on before row 1 and after \
                 row 1 - the first is `x`"
            ),
            "{found:?}"
        );
        assert!(violations_of(10, &split, &before, &after).is_empty());

        let one_edit = with_painting(
            mapping_by_text(&before, &after),
            "Extended",
            vec![matched((4, 5), (4, 5))],
        );
        assert!(violations_of(27, &one_edit, &before, &after).is_empty());
    }

    #[test]
    fn a_paired_leaf_painted_gone_on_one_side_only_is_not_reported() {
        let (before, after) = (rust("let x = 1;\n"), rust("let x = 1;\n"));
        let mapping = with_painting(
            mapping_by_text(&before, &after),
            "Extended",
            vec![deleted(4, 1)],
        );
        assert!(violations_mentioning(&mapping, &before, &after, "gone on one side").is_empty());
    }

    #[test]
    fn a_removed_named_leaf_nobody_painted_is_reported_and_punctuation_is_not() {
        let (before, after) = (rust("f(x, y);\n"), rust("f(x);\n"));
        let mapping = with_painting(mapping_by_text(&before, &after), "Extended", Vec::new());
        let found =
            violations_mentioning(&mapping, &before, &after, "removed leaf/leaves unpainted");
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains(
                "before leaves 1 removed leaf/leaves unpainted on row 1, the first \"identifier\" `y`"
            ),
            "{found:?}"
        );
    }

    #[test]
    fn a_removed_leaf_with_one_painted_byte_is_not_reported() {
        let (before, after) = (rust("f(x, y);\n"), rust("f(x);\n"));
        let mapping = with_painting(
            mapping_by_text(&before, &after),
            "Extended",
            vec![deleted(3, 3)],
        );
        assert!(
            violations_mentioning(&mapping, &before, &after, "removed leaf/leaves unpainted")
                .is_empty()
        );
    }

    #[test]
    fn an_edited_leaf_painted_on_neither_side_is_reported() {
        let (before, after) = (rust("let x = 1;\n"), rust("let x = 2;\n"));
        let mapping = with_painting(mapping_by_text(&before, &after), "Minimal", Vec::new());
        let found = violations_mentioning(&mapping, &before, &after, "edited leaf/leaves");
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("on before row 1 and after row 1 - the first is `1` becoming `2`"),
            "{found:?}"
        );
    }

    #[test]
    fn an_edited_leaf_painted_on_one_side_is_enough() {
        let (before, after) = (rust("let x = 1;\n"), rust("let x = 2;\n"));
        let mapping = with_painting(
            mapping_by_text(&before, &after),
            "Minimal",
            vec![inserted(8, 1)],
        );
        assert!(violations_mentioning(&mapping, &before, &after, "edited leaf/leaves").is_empty());
    }

    #[test]
    fn a_painted_edit_over_an_all_identical_mapping_is_reported() {
        let (before, after) = (rust("let x = 1;\n"), rust("let x = 2;\n"));
        let mapping = with_painting(
            mapping_by_text(&before, &before),
            "Minimal",
            vec![matched((8, 9), (8, 9))],
        );
        let found = violations_mentioning(
            &mapping,
            &before,
            &after,
            "every entry of the tree mapping is Identical",
        );
        assert_eq!(found.len(), 1, "{found:?}");
    }

    #[test]
    fn a_whitespace_only_painting_over_an_all_identical_mapping_is_not_reported() {
        let (before, after) = (rust("let x = 1;\n"), rust("let x =  1;\n"));
        let mapping = with_painting(
            mapping_by_text(&before, &after),
            "Minimal",
            vec![matched((6, 9), (6, 10))],
        );
        assert!(
            violations_mentioning(&mapping, &before, &after, "every entry of the tree mapping")
                .is_empty()
        );
    }

    #[test]
    fn an_identical_entry_over_differing_tokens_is_reported() {
        let (before, after) = (rust("let x = 1;\n"), rust("let y = 1;\n"));
        // The mapping built from `before` alone pairs every node with itself by path, so it is
        // all `Identical` - and wrong about the root once the after side reads `y`.
        let mapping = mapping_by_text(&before, &before);
        let found = violations_mentioning(&mapping, &before, &after, "tokens differ");
        assert!(!found.is_empty(), "{found:?}");
        assert!(found[0].contains("`x` against `y`"), "{found:?}");
    }

    #[test]
    fn an_identical_entry_over_a_whitespace_difference_is_not_reported() {
        let (before, after) = (rust("let x = 1;\n"), rust("let x =  1;\n"));
        let mapping = mapping_by_text(&before, &before);
        assert!(violations_mentioning(&mapping, &before, &after, "tokens differ").is_empty());
    }

    #[test]
    fn a_match_but_not_identical_over_byte_identical_subtrees_is_reported() {
        let (before, after) = (rust("let x = 1;\n"), rust("let x = 1;\n"));
        let mut mapping = mapping_by_text(&before, &after);
        mapping.entries[0].operation = HumanOperation::MatchButNotIdentical;
        let found = violations_mentioning(&mapping, &before, &after, "read byte-identically");
        assert_eq!(found.len(), 1, "{found:?}");
    }

    #[test]
    fn a_match_but_not_identical_whose_subtrees_differ_is_the_expected_shape() {
        let (before, after) = (rust("let x = 1;\n"), rust("let x = 2;\n"));
        let mapping = mapping_by_text(&before, &after);
        assert!(
            violations_mentioning(&mapping, &before, &after, "read byte-identically").is_empty()
        );
    }

    // ── Invariant 20 ────────────────────────────────────────────────────────────────────────

    fn c(source: &str) -> Code {
        Code::from_string(source, &Language::C)
    }

    fn first_of_kind<'tree>(node: Node<'tree>, kind: &str) -> Option<Node<'tree>> {
        if node.kind() == kind {
            return Some(node);
        }
        let mut cursor = node.walk();
        let children: Vec<Node<'tree>> = node.children(&mut cursor).collect();
        children
            .into_iter()
            .find_map(|child| first_of_kind(child, kind))
    }

    fn wrapped_token_violations(
        mapping: &HumanMapping,
        before: &Code,
        after: &Code,
    ) -> Vec<String> {
        ground_truth_invariant_violations_for(mapping, before, after)
            .expect("checks run")
            .into_iter()
            .filter(|violation| violation.invariant == 20)
            .map(|violation| violation.message)
            .collect()
    }

    /// `mapping` without the entries on `before` or `after` or any node under them, plus `added`.
    fn replacing(
        mut mapping: HumanMapping,
        before: Node,
        after: Node,
        added: Vec<HumanMappingEntry>,
    ) -> HumanMapping {
        let (before_path, after_path) = (path_for_node(before), path_for_node(after));
        mapping.entries.retain(|entry| {
            !entry
                .before_path
                .as_ref()
                .is_some_and(|path| path.starts_with(&before_path))
                && !entry
                    .after_path
                    .as_ref()
                    .is_some_and(|path| path.starts_with(&after_path))
        });
        mapping.entries.extend(added);
        mapping
    }

    fn entry(
        operation: HumanOperation,
        before: Option<Node>,
        after: Option<Node>,
    ) -> HumanMappingEntry {
        HumanMappingEntry {
            operation,
            before_path: before.map(path_for_node),
            after_path: after.map(path_for_node),
        }
    }

    #[test]
    fn null_to_nullptr_paired_by_text_is_the_expected_shape() {
        let (before, after) = (c("int *p = NULL;\n"), c("int *p = nullptr;\n"));
        let mapping = mapping_by_text(&before, &after);
        assert!(wrapped_token_violations(&mapping, &before, &after).is_empty());
    }

    #[test]
    fn a_matched_null_whose_token_is_deleted_and_inserted_is_reported() {
        let (before, after) = (c("int *p = NULL;\n"), c("int *p = nullptr;\n"));
        let before_null = first_of_kind(before.ast.as_ref().unwrap().root_node(), "null").unwrap();
        let after_null = first_of_kind(after.ast.as_ref().unwrap().root_node(), "null").unwrap();
        let (before_token, after_token) =
            (before_null.child(0).unwrap(), after_null.child(0).unwrap());
        let mapping = replacing(
            mapping_by_text(&before, &after),
            before_token,
            after_token,
            vec![
                entry(HumanOperation::Delete, Some(before_token), None),
                entry(HumanOperation::Insert, None, Some(after_token)),
            ],
        );
        let found = wrapped_token_violations(&mapping, &before, &after);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("`null` reads `NULL` on before row 1 and `nullptr` on after row 1"),
            "{found:?}"
        );
        assert!(found[0].contains("nothing but its token"), "{found:?}");
    }

    #[test]
    fn a_null_deleted_and_inserted_whole_in_a_pinned_position_is_reported() {
        let (before, after) = (c("int *p = NULL;\n"), c("int *p = nullptr;\n"));
        let before_null = first_of_kind(before.ast.as_ref().unwrap().root_node(), "null").unwrap();
        let after_null = first_of_kind(after.ast.as_ref().unwrap().root_node(), "null").unwrap();
        let mapping = replacing(
            mapping_by_text(&before, &after),
            before_null,
            after_null,
            vec![
                entry(HumanOperation::DeleteWithChildren, Some(before_null), None),
                entry(HumanOperation::InsertWithChildren, None, Some(after_null)),
            ],
        );
        let found = wrapped_token_violations(&mapping, &before, &after);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("inserts the other whole"), "{found:?}");
    }

    /// `static` -> `const` is a storage class removed beside a type qualifier added: two wrappers
    /// of different kinds are two roles, so neither invariant 20 nor 18 pairs them
    /// (`cpp-microsoft-terminal-funny-code-comment`).
    #[test]
    fn wrappers_of_different_kinds_are_not_one_element() {
        let (before, after) = (c("static int x = 1;\n"), c("const int x = 1;\n"));
        let before_static = first_of_kind(
            before.ast.as_ref().unwrap().root_node(),
            "storage_class_specifier",
        )
        .unwrap();
        let after_const =
            first_of_kind(after.ast.as_ref().unwrap().root_node(), "type_qualifier").unwrap();
        assert_eq!(
            (before_static.child_count(), after_const.child_count()),
            (1, 1),
            "the premise: both are wrappers around one token"
        );
        let mapping = replacing(
            mapping_by_text(&before, &after),
            before_static,
            after_const,
            vec![
                entry(
                    HumanOperation::DeleteWithChildren,
                    Some(before_static),
                    None,
                ),
                entry(HumanOperation::InsertWithChildren, None, Some(after_const)),
            ],
        );
        let reported: Vec<String> =
            ground_truth_invariant_violations_for(&mapping, &before, &after)
                .expect("checks run")
                .into_iter()
                .filter(|violation| matches!(violation.invariant, 18 | 20))
                .map(|violation| violation.message)
                .collect();
        assert!(reported.is_empty(), "{reported:?}");
    }

    /// A Rust `line_comment`'s only child is its `//`, but the comment reads more than that token,
    /// so pairing the comment says nothing about the `//` (`rust-algorithm-change`).
    #[test]
    fn a_node_reading_more_than_its_only_token_is_not_a_wrapper() {
        let (before, after) = (rust("// a\nfn f() {}\n"), rust("// b\nfn f() {}\n"));
        let before_comment =
            first_of_kind(before.ast.as_ref().unwrap().root_node(), "line_comment").unwrap();
        let after_comment =
            first_of_kind(after.ast.as_ref().unwrap().root_node(), "line_comment").unwrap();
        assert_eq!(
            before_comment.child_count(),
            1,
            "the premise: `//` is its only child"
        );
        let (before_token, after_token) = (
            before_comment.child(0).unwrap(),
            after_comment.child(0).unwrap(),
        );
        let mapping = replacing(
            mapping_by_text(&before, &after),
            before_token,
            after_token,
            vec![
                entry(HumanOperation::Delete, Some(before_token), None),
                entry(HumanOperation::Insert, None, Some(after_token)),
            ],
        );
        assert!(wrapped_token_violations(&mapping, &before, &after).is_empty());
    }

    /// `0` -> `nullptr` is a leaf against a wrapped token: invariant 18's shape, not this one's.
    #[test]
    fn a_leaf_against_a_wrapped_token_is_invariant_18s() {
        let (before, after) = (c("int *p = 0;\n"), c("int *p = nullptr;\n"));
        let before_zero =
            first_of_kind(before.ast.as_ref().unwrap().root_node(), "number_literal").unwrap();
        let after_null = first_of_kind(after.ast.as_ref().unwrap().root_node(), "null").unwrap();
        let mapping = replacing(
            mapping_by_text(&before, &after),
            before_zero,
            after_null,
            vec![
                entry(HumanOperation::Delete, Some(before_zero), None),
                entry(HumanOperation::InsertWithChildren, None, Some(after_null)),
            ],
        );
        assert!(wrapped_token_violations(&mapping, &before, &after).is_empty());
        let found: Vec<String> = ground_truth_invariant_violations_for(&mapping, &before, &after)
            .expect("checks run")
            .into_iter()
            .filter(|violation| violation.invariant == 18)
            .map(|violation| violation.message)
            .collect();
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("holds number_literal `0` on before row 1 and null `nullptr`"),
            "{found:?}"
        );
    }

    // ── Invariants 21-23 ────────────────────────────────────────────────────────────────────

    fn numbered(mapping: &HumanMapping, before: &Code, after: &Code, rule: u8) -> Vec<String> {
        ground_truth_invariant_violations_for(mapping, before, after)
            .expect("checks run")
            .into_iter()
            .filter(|violation| violation.invariant == rule)
            .map(|violation| violation.message)
            .collect()
    }

    /// `let v = a + b;` -> `let v = a - b;`, the operator at column 10 on both sides.
    fn operator_swap() -> (Code, Code) {
        (rust("let v = a + b;\n"), rust("let v = a - b;\n"))
    }

    #[test]
    fn a_token_painted_as_its_own_update_but_deleted_and_inserted_is_reported() {
        let (before, after) = operator_swap();
        let plus = first_of_kind(before.ast.as_ref().unwrap().root_node(), "+").unwrap();
        let minus = first_of_kind(after.ast.as_ref().unwrap().root_node(), "-").unwrap();
        let mapping = replacing(
            mapping_by_text(&before, &after),
            plus,
            minus,
            vec![
                entry(HumanOperation::Delete, Some(plus), None),
                entry(HumanOperation::Insert, None, Some(minus)),
            ],
        );
        let mapping = with_painting(mapping, "Minimal", vec![matched((10, 11), (10, 11))]);
        let found = numbered(&mapping, &before, &after, 21);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("the first is `+`"), "{found:?}");
    }

    #[test]
    fn a_token_painted_as_its_own_update_and_paired_is_the_expected_shape() {
        let (before, after) = operator_swap();
        let mapping = with_painting(
            mapping_by_text(&before, &after),
            "Minimal",
            vec![matched((10, 11), (10, 11))],
        );
        assert!(numbered(&mapping, &before, &after, 21).is_empty());
    }

    #[test]
    fn an_identical_pair_painted_new_on_one_side_is_reported_and_punctuation_is_not() {
        let source = rust("let v = a + b;\n");
        let mapping = with_painting(
            mapping_by_text(&source, &source),
            "Minimal",
            vec![inserted(8, 1), inserted(13, 1)],
        );
        let found = numbered(&mapping, &source, &source, 22);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("1 leaf/leaves"),
            "only `a`, not `;`: {found:?}"
        );
        assert!(found[0].contains("the first is `a`"), "{found:?}");
    }

    #[test]
    fn a_painted_match_pairing_a_leaf_elsewhere_than_the_mapping_is_reported() {
        let source = rust("let v = a + b;\n");
        // The painting says `a` became `b`; the mapping keeps `a` as `a`.
        let mapping = with_painting(
            mapping_by_text(&source, &source),
            "Minimal",
            vec![matched((8, 9), (12, 13))],
        );
        let found = numbered(&mapping, &source, &source, 23);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("the first is `a`"), "{found:?}");

        let agreeing = with_painting(
            mapping_by_text(&source, &source),
            "Minimal",
            vec![matched((8, 9), (8, 9))],
        );
        assert!(numbered(&agreeing, &source, &source, 23).is_empty());
    }

    // ── Invariant 28 ────────────────────────────────────────────────────────────────────────

    /// `mapping_by_text` of `before`/`after` with every entry inside a `binary_expression` taken
    /// out, for a test to say what happens there.
    fn without_binary_expressions(before: &Code, after: &Code) -> HumanMapping {
        let mut mapping = mapping_by_text(before, after);
        let inside = |path: &Option<Vec<String>>| {
            path.as_ref().is_some_and(|path| {
                path.iter()
                    .any(|step| step.starts_with("binary_expression:"))
            })
        };
        mapping
            .entries
            .retain(|entry| !inside(&entry.before_path) && !inside(&entry.after_path));
        mapping
    }

    fn children_of(node: Node) -> Vec<Node> {
        let mut cursor = node.walk();
        node.children(&mut cursor).collect()
    }

    /// `a + b` grown into `a + b + c`, the old `a + b` paired with the new outer expression while
    /// its three children go to the new inner one: the inner one is the old one again.
    #[test]
    fn grown_code_paired_with_its_wrapper_while_its_children_stay_is_reported() {
        let (before, after) = (rust("f(a + b);\n"), rust("f(a + b + c);\n"));
        let old = first_of_kind(
            before.ast.as_ref().unwrap().root_node(),
            "binary_expression",
        )
        .unwrap();
        let outer =
            first_of_kind(after.ast.as_ref().unwrap().root_node(), "binary_expression").unwrap();
        let [inner, plus, c] = children_of(outer)[..] else {
            panic!("`a + b + c` is `(a + b) + c`");
        };
        let mut mapping = without_binary_expressions(&before, &after);
        mapping.entries.push(entry(
            HumanOperation::MatchButNotIdentical,
            Some(old),
            Some(outer),
        ));
        for (theirs, ours) in children_of(old).into_iter().zip(children_of(inner)) {
            mapping
                .entries
                .push(entry(HumanOperation::Identical, Some(theirs), Some(ours)));
        }
        for added in [inner, plus, c] {
            mapping
                .entries
                .push(entry(HumanOperation::Insert, None, Some(added)));
        }
        assert_eq!(
            violations_of(28, &mapping, &before, &after),
            [
                "the `binary_expression` on after row 1 is inserted, but every child of it is \
                 paired with a child of the `binary_expression` on before row 1, and that is all \
                 that node holds - which is paired elsewhere: the two are one node"
            ]
        );

        // The old `a + b` paired with the inner one instead, the wrapper new: nothing to report.
        let mut wrapped = without_binary_expressions(&before, &after);
        wrapped
            .entries
            .push(entry(HumanOperation::Identical, Some(old), Some(inner)));
        for added in [outer, plus, c] {
            wrapped
                .entries
                .push(entry(HumanOperation::Insert, None, Some(added)));
        }
        assert!(violations_of(28, &wrapped, &before, &after).is_empty());
    }

    /// One node deleted and inserted while its children pair across is one contradiction,
    /// reported once.
    #[test]
    fn a_node_deleted_and_inserted_around_paired_children_is_reported_once() {
        let (before, after) = (rust("f(a + b);\n"), rust("g(a + b);\n"));
        let old = first_of_kind(
            before.ast.as_ref().unwrap().root_node(),
            "binary_expression",
        )
        .unwrap();
        let new =
            first_of_kind(after.ast.as_ref().unwrap().root_node(), "binary_expression").unwrap();
        let mut mapping = without_binary_expressions(&before, &after);
        mapping
            .entries
            .push(entry(HumanOperation::Delete, Some(old), None));
        mapping
            .entries
            .push(entry(HumanOperation::Insert, None, Some(new)));
        for (theirs, ours) in children_of(old).into_iter().zip(children_of(new)) {
            mapping
                .entries
                .push(entry(HumanOperation::Identical, Some(theirs), Some(ours)));
        }
        assert_eq!(
            violations_of(28, &mapping, &before, &after),
            [
                "the `binary_expression` on before row 1 is deleted, but every child of it is \
                 paired with a child of the `binary_expression` on after row 1, and that is all \
                 that node holds - which is itself inserted: the two are one node"
            ]
        );
    }

    /// A removed node with a child of its own that does not survive (`a + b` -> `a + c`, `b`
    /// deleted and `c` inserted) is a real edit, not a node kept twice.
    #[test]
    fn a_removed_node_with_a_new_child_is_not_reported() {
        let (before, after) = (rust("f(a + b);\n"), rust("f(a + c);\n"));
        let old = first_of_kind(
            before.ast.as_ref().unwrap().root_node(),
            "binary_expression",
        )
        .unwrap();
        let new =
            first_of_kind(after.ast.as_ref().unwrap().root_node(), "binary_expression").unwrap();
        let [a, plus, b] = children_of(old)[..] else {
            panic!("`a + b` has three children");
        };
        let [new_a, new_plus, c] = children_of(new)[..] else {
            panic!("`a + c` has three children");
        };
        let mut mapping = without_binary_expressions(&before, &after);
        mapping
            .entries
            .push(entry(HumanOperation::Delete, Some(old), None));
        mapping
            .entries
            .push(entry(HumanOperation::Insert, None, Some(new)));
        mapping
            .entries
            .push(entry(HumanOperation::Identical, Some(a), Some(new_a)));
        mapping
            .entries
            .push(entry(HumanOperation::Identical, Some(plus), Some(new_plus)));
        mapping
            .entries
            .push(entry(HumanOperation::Delete, Some(b), None));
        mapping
            .entries
            .push(entry(HumanOperation::Insert, None, Some(c)));
        assert!(violations_of(28, &mapping, &before, &after).is_empty());
    }

    // ── Invariant 29 ────────────────────────────────────────────────────────────────────────

    /// `let v = a;` with its space before `a` doubled: columns 7..8 on the before side, 7..9
    /// after.
    fn widened_space() -> (Code, Code) {
        (rust("let v = a;\n"), rust("let v =  a;\n"))
    }

    #[test]
    fn whitespace_only_changes_are_told_from_token_changes() {
        let (before, after) = widened_space();
        assert!(is_whitespace_only_change(&before, &after));
        // Indentation and a comment's own spacing are whitespace too.
        assert!(is_whitespace_only_change(
            &rust("fn f() {\n    g();\n}\n"),
            &rust("fn f() {\n\tg();\n}\n")
        ));
        assert!(is_whitespace_only_change(
            &rust("// a  b\n"),
            &rust("// a b\n")
        ));
        // The same visible characters in different tokens is an edit.
        assert!(!is_whitespace_only_change(
            &rust("let v = new String;\n"),
            &rust("let v = newString;\n")
        ));
        assert!(!is_whitespace_only_change(&before, &before));
        assert!(!is_whitespace_only_change(
            &rust("let v = a;\n"),
            &rust("let v = b;\n")
        ));
        // Without a grammar, words stand in for tokens.
        let text = |source: &str| Code::from_string(source, &Language::Unknown);
        assert!(is_whitespace_only_change(&text("a  b\n"), &text("a b\n")));
        assert!(!is_whitespace_only_change(&text("a b\n"), &text("ab\n")));
    }

    /// Issue #147: `send('done')` dedented out of the `if` reads the same without whitespace but
    /// changed block, so `Minimal` paints its lost indentation and invariant 29 does not object.
    #[test]
    fn a_python_dedent_out_of_a_block_is_not_a_whitespace_only_change_for_29() {
        let before = python(
            "def f(a, send):\n    if a:\n        send(1)\n        send(2)\n    return None\n",
        );
        let after =
            python("def f(a, send):\n    if a:\n        send(1)\n    send(2)\n    return None\n");
        let lost = HumanTextEntry {
            operation: HumanTextOperation::Delete,
            before: vec![span(3, 0, 3, 4)],
            after: Vec::new(),
        };
        let mapping = painted(vec![
            ("Minimal", vec![lost.clone()]),
            ("Extended", vec![lost]),
        ]);
        assert!(violations_of(29, &mapping, &before, &after).is_empty());
    }

    /// A Python file re-indented with every block kept is still whitespace only: `Minimal` paints
    /// nothing.
    #[test]
    fn a_python_file_reindented_whole_is_still_held_to_29() {
        let before = python("def f(x):\n  if x:\n    return 1\n  return 2\n");
        let after = python("def f(x):\n    if x:\n        return 1\n    return 2\n");
        let claimed = HumanTextEntry {
            operation: HumanTextOperation::Insert,
            before: Vec::new(),
            after: vec![span(1, 0, 1, 2)],
        };
        let mapping = painted(vec![
            ("Minimal", vec![claimed.clone()]),
            ("Extended", vec![claimed]),
        ]);
        assert!(!violations_of(29, &mapping, &before, &after).is_empty());
    }

    #[test]
    fn a_whitespace_only_change_painted_empty_and_extended_passes() {
        let (before, after) = widened_space();
        let mapping = painted(vec![
            ("Minimal", vec![]),
            ("Extended", vec![inserted(8, 1)]),
        ]);
        assert!(violations_of(29, &mapping, &before, &after).is_empty());
        // Any placement and any label: the added space painted as part of a `Move` of both.
        let moved_pair = painted(vec![
            ("Minimal", vec![]),
            ("Extended", vec![matched((7, 8), (7, 9))]),
        ]);
        assert!(violations_of(29, &moved_pair, &before, &after).is_empty());
    }

    #[test]
    fn a_minimal_painting_of_a_whitespace_only_change_is_reported() {
        let (before, after) = widened_space();
        let mapping = painted(vec![
            ("Minimal", vec![inserted(8, 1)]),
            ("Extended", vec![inserted(8, 1)]),
        ]);
        assert_eq!(
            violations_of(29, &mapping, &before, &after),
            [
                "the files differ only in whitespace, and Minimal painting 'Minimal' paints 1 \
                 byte(s) - Minimal paints nothing here: remove them and mark it empty (Z)"
            ]
        );
    }

    #[test]
    fn a_full_painting_leaving_changed_whitespace_unpainted_is_reported() {
        let (before, after) = widened_space();
        let mapping = painted(vec![("Minimal", vec![]), ("Extended", vec![])]);
        assert_eq!(
            violations_of(29, &mapping, &before, &after),
            [
                "the files differ only in whitespace, and Extended painting 'Extended' leaves some \
                 of it unpainted: 1 changed whitespace run(s) under-painted, the first on after \
                 row 1 (0 of the 1 byte(s) it changed painted)"
            ]
        );
    }

    #[test]
    fn spaces_turned_into_a_tab_are_painted_on_both_sides() {
        let (before, after) = (
            rust("fn f() {\n    g();\n}\n"),
            rust("fn f() {\n\tg();\n}\n"),
        );
        let row_one = |side: usize, end: usize| HumanTextEntry {
            operation: if side == 0 {
                HumanTextOperation::Delete
            } else {
                HumanTextOperation::Insert
            },
            before: if side == 0 {
                vec![span(1, 0, 1, end)]
            } else {
                Vec::new()
            },
            after: if side == 1 {
                vec![span(1, 0, 1, end)]
            } else {
                Vec::new()
            },
        };
        let both = painted(vec![
            ("Minimal", vec![]),
            ("Extended", vec![row_one(0, 4), row_one(1, 1)]),
        ]);
        assert!(violations_of(29, &both, &before, &after).is_empty());
        let only_the_spaces = painted(vec![("Minimal", vec![]), ("Extended", vec![row_one(0, 4)])]);
        assert_eq!(
            violations_of(29, &only_the_spaces, &before, &after).len(),
            1
        );
    }

    #[test]
    fn a_lone_painting_of_a_whitespace_only_change_is_one_violation() {
        let (before, after) = widened_space();
        let painted_lone = painted(vec![("Only one solution", vec![inserted(8, 1)])]);
        let found = violations_of(29, &painted_lone, &before, &after);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("add an empty 'Minimal' (Z)"), "{found:?}");

        let empty_lone = painted(vec![("Only one solution", vec![])]);
        let found = violations_of(29, &empty_lone, &before, &after);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("add an 'Extended' painting"), "{found:?}");
    }

    /// A blank line added changes only line breaks, which no painting can colour.
    #[test]
    fn a_change_of_line_breaks_alone_asks_nothing_of_full() {
        let (before, after) = (rust("a();\nb();\n"), rust("a();\n\nb();\n"));
        let empty_lone = painted(vec![("Only one solution", vec![])]);
        assert!(violations_of(29, &empty_lone, &before, &after).is_empty());
    }

    #[test]
    fn a_change_to_a_token_is_not_judged() {
        let (before, after) = (rust("let v = a;\n"), rust("let v = b;\n"));
        let mapping = painted(vec![
            ("Minimal", vec![matched((8, 9), (8, 9))]),
            ("Extended", vec![]),
        ]);
        assert!(violations_of(29, &mapping, &before, &after).is_empty());
    }

    // ── Invariant 4: kept indentation of a wholly changed line ──────────────────────────────

    #[test]
    fn a_wholly_inserted_line_may_keep_the_indentation_it_shares_with_a_neighbour() {
        // Tab-indented: the inserted `\tint b;` keeps its `\t` from the deleted `\tint c;` beside
        // it (c-linux-small-bugfix: `\t\tif (omr.omr_hitm)` inserted whole, its `\t\t` identical
        // to the displaced row's).
        let before = rust("\tint a;\n\tint c;\n");
        let after = rust("\tint a;\n\tint b;\n");
        // `int b;` of after row 2 inserted, its `\t` left unpainted.
        let kept = extended_only(vec![HumanTextEntry {
            operation: HumanTextOperation::Insert,
            before: Vec::new(),
            after: vec![span(1, 1, 1, 7)],
        }]);
        assert!(
            violations_of(4, &kept, &before, &after).is_empty(),
            "the kept tab is accounted for on the other side: {:?}",
            violations_of(4, &kept, &before, &after)
        );
        // Control: indentation the other side does not have in the same stretch is still flagged.
        let before = rust("int a;\nint c;\n");
        let after = rust("int a;\n  int b;\n");
        let unshared = extended_only(vec![HumanTextEntry {
            operation: HumanTextOperation::Insert,
            before: Vec::new(),
            after: vec![span(1, 2, 1, 8)],
        }]);
        let found = violations_of(4, &unshared, &before, &after);
        assert_eq!(found.len(), 1, "got {found:?}");
        assert!(found[0].contains("columns 0..2"), "got {found:?}");
    }

    // ── Invariant 30 ────────────────────────────────────────────────────────────────────────

    /// An `Extended` painting beside an empty `Minimal`: rule 30 judges only paintings named
    /// `Extended`.
    fn extended_only(entries: Vec<HumanTextEntry>) -> HumanMapping {
        painted(vec![("Minimal", vec![]), ("Extended", entries)])
    }

    #[test]
    fn an_inserted_word_between_two_takes_the_space_before_it() {
        let (before, after) = (rust("pub fn f() {}\n"), rust("pub async fn f() {}\n"));
        // ` async`: the space before it, not the one after.
        assert!(
            violations_of(30, &extended_only(vec![inserted(3, 6)]), &before, &after).is_empty()
        );
        assert_eq!(
            violations_of(30, &extended_only(vec![inserted(4, 5)]), &before, &after),
            [
                "painting 'Extended' after row 1 holds the insert `async`, and the spacing at that \
                 point went from 1 to 2, so the 1 byte(s) of spacing next to it are painted \
                 insert - 1 byte(s) of it are not"
            ]
        );
        assert_eq!(
            violations_of(30, &extended_only(vec![inserted(4, 6)]), &before, &after).len(),
            1,
            "`async ` takes the space after it, not the one before"
        );
    }

    #[test]
    fn a_deleted_tail_takes_the_space_before_it() {
        let (before, after) = (rust("if (a && b) {}\n"), rust("if (a) {}\n"));
        assert!(violations_of(30, &extended_only(vec![deleted(5, 5)]), &before, &after).is_empty());
        assert_eq!(
            violations_of(30, &extended_only(vec![deleted(6, 4)]), &before, &after).len(),
            1
        );
    }

    #[test]
    fn a_replacement_leaves_the_unchanged_space_alone() {
        let (before, after) = (rust("let v = a;\n"), rust("let v = b;\n"));
        let replaced =
            |from: usize, count: usize| vec![deleted(from, count), inserted(from, count)];
        assert!(violations_of(30, &extended_only(replaced(8, 1)), &before, &after).is_empty());
        let found = violations_of(30, &extended_only(replaced(7, 2)), &before, &after);
        assert_eq!(found.len(), 2, "one per side: {found:?}");
        assert!(
            found[0].contains("so its spacing stays unpainted"),
            "{found:?}"
        );
    }

    /// The space before an edit belongs to what follows it, once a word added beside the edit
    /// changed the spacing: `let largest` -> `let mut biggest` (settings-example-rust).
    #[test]
    fn an_update_beside_an_added_word_may_take_the_space_before_it() {
        let (before, after) = (rust("let largest = 1;\n"), rust("let mut biggest = 1;\n"));
        let mapping = extended_only(vec![inserted(3, 4), matched((3, 11), (7, 15))]);
        assert!(violations_of(30, &mapping, &before, &after).is_empty());
        let bare = extended_only(vec![inserted(3, 4), matched((4, 11), (8, 15))]);
        assert!(violations_of(30, &bare, &before, &after).is_empty());
    }

    #[test]
    fn a_moved_token_may_take_its_space_along() {
        let (before, after) = (rust("let v = a + b;\n"), rust("let v = b + a;\n"));
        let moved_pair = |from: (usize, usize), to: (usize, usize)| matched(from, to);
        // `a` and `b` trade places; with or without the space before each, both pass.
        let bare = extended_only(vec![
            moved_pair((8, 9), (12, 13)),
            moved_pair((12, 13), (8, 9)),
        ]);
        assert!(violations_of(30, &bare, &before, &after).is_empty());
        let with_spaces = extended_only(vec![
            moved_pair((7, 9), (11, 13)),
            moved_pair((11, 13), (7, 9)),
        ]);
        assert!(violations_of(30, &with_spaces, &before, &after).is_empty());
    }

    #[test]
    fn a_count_changed_space_before_a_moved_token_may_be_painted_as_the_insertion_it_is() {
        // `let v=a;` -> `let v = a;`: the `=` survives as a move, and the new space before it
        // (0 -> 1) is painted `Insert` - the addition it is, not the move's label
        // (css-wordpress-reformat: the space before the moved `{` goes 0 -> 1).
        let (before, after) = (rust("let v=a;\n"), rust("let v = a;\n"));
        let mapping = extended_only(vec![
            matched((5, 6), (6, 7)), // `=`
            matched((6, 7), (8, 9)), // `a`
            inserted(5, 1),          // the space before `=`
            inserted(7, 1),          // the space after `=`
        ]);
        let found = violations_of(30, &mapping, &before, &after);
        assert!(
            found.is_empty(),
            "the count-changed space is painted as the insertion it is: {found:?}"
        );
        // Control: leaving the new space unpainted is still flagged.
        let missing = extended_only(vec![
            matched((5, 6), (6, 7)),
            matched((6, 7), (8, 9)),
            inserted(7, 1),
        ]);
        let found = violations_of(30, &missing, &before, &after);
        assert_eq!(found.len(), 1, "got {found:?}");
        assert!(found[0].contains("painted move or insert"), "{found:?}");
    }

    #[test]
    fn a_moved_token_may_take_its_space_along_even_when_the_whitespace_changes_kind() {
        // Tab-indented before, space-indented after (as in
        // gohugoio-hugo-enclose-table-with-div-and-add-thead-tbody): the indentation match is
        // tabs vs spaces, which resolves to `Update` and can never be `Move` - and the move
        // still carries its space.
        let (before, after) = (rust("\t\tfoo(); // keep\n"), rust("    foo(); // keep\n"));
        let moved = extended_only(vec![matched((0, 2), (0, 4)), matched((2, 8), (4, 10))]);
        assert!(
            violations_of(30, &moved, &before, &after).is_empty(),
            "{:?}",
            violations_of(30, &moved, &before, &after)
        );
        // Control: the same kind-changed indentation before a deleted token is still flagged.
        let (before2, after2) = (rust("\t\tfoo(); // keep\n"), rust("    bar(); // keep\n"));
        let replaced = extended_only(vec![matched((0, 2), (0, 4)), deleted(2, 6), inserted(4, 6)]);
        assert_eq!(
            violations_of(30, &replaced, &before2, &after2).len(),
            2,
            "one per side: {:?}",
            violations_of(30, &replaced, &before2, &after2)
        );
    }

    #[test]
    fn a_space_following_a_token_moved_in_on_the_other_side_is_painted_with_this_sides_label() {
        // `if !x {` loses `!x` while `y` moves up from the row below into the paired after row
        // `if y {`: the space follows the token after it - `Delete` on the before side, `Move` on
        // the after side - and the counts are 1 to 1, so only the move's shadow excuses the paint
        // (rust-rustdesk-rustdesk-actual-logic-change-in-io-loop-medium-sized-file).
        let (before, after) = (rust("if !x {\nlet y = 1;\n"), rust("if y {\nlet y = 1;\n"));
        let with_after_row = |entry: HumanTextEntry| {
            extended_only(vec![
                HumanTextEntry {
                    operation: HumanTextOperation::Delete,
                    before: vec![span(0, 2, 0, 5)],
                    after: Vec::new(),
                },
                entry,
            ])
        };
        // ` y` moves from the second before row to the first after row: byte-identical, `Move`.
        let moved = with_after_row(HumanTextEntry {
            operation: HumanTextOperation::Match,
            before: vec![span(1, 3, 1, 5)],
            after: vec![span(0, 2, 0, 4)],
        });
        assert!(
            violations_of(30, &moved, &before, &after).is_empty(),
            "{:?}",
            violations_of(30, &moved, &before, &after)
        );
        // Control: the same shape with a plain insert instead of a move on the after side is
        // still flagged, on both sides.
        let inserted = with_after_row(HumanTextEntry {
            operation: HumanTextOperation::Insert,
            before: Vec::new(),
            after: vec![span(0, 2, 0, 4)],
        });
        assert_eq!(
            violations_of(30, &inserted, &before, &after).len(),
            2,
            "one per side: {:?}",
            violations_of(30, &inserted, &before, &after)
        );
    }

    #[test]
    fn a_space_a_match_takes_elsewhere_on_the_row_is_not_counted_there() {
        // Ruby's `{ |d| f(d) }` -> `{ f(it) }`: ` f(` is matched to the space after `|d|`, so the
        // one after `{` is taken, and the space before `|d|` goes with the deletion.
        let (before, after) = (rust("m { |d| f(d) }\n"), rust("m { f(it) }\n"));
        let mapping = extended_only(vec![
            deleted(3, 4),
            matched((7, 10), (3, 6)),
            matched((10, 11), (6, 8)),
            matched((11, 12), (8, 9)),
        ]);
        assert!(
            violations_of(30, &mapping, &before, &after).is_empty(),
            "{:?}",
            violations_of(30, &mapping, &before, &after)
        );
    }

    #[test]
    fn unchanged_indentation_before_a_new_first_token_stays_unpainted() {
        let (before, after) = (rust("    f();\n"), rust("    await f();\n"));
        assert!(
            violations_of(30, &extended_only(vec![inserted(4, 6)]), &before, &after).is_empty()
        );
        assert_eq!(
            violations_of(30, &extended_only(vec![inserted(0, 10)]), &before, &after),
            [
                "painting 'Extended' after row 1 starts with the insert `await`, and the \
                 indentation went from 4 to 4, so its spacing stays unpainted - 4 byte(s) of it are not"
            ]
        );
    }

    /// On a tab-indented row the kept tabs may go with an inserted first token painted with its
    /// label: the painting differentiates the added spaces from the kept tabs, the byte count does
    /// not (c-linux-small-bugfix: `\t\telse ` painted `Insert` beside an unchanged 2-tab indent).
    #[test]
    fn a_tab_indented_rows_kept_tabs_may_go_with_an_inserted_first_token() {
        let (before, after) = (rust("\t\tf();\n"), rust("\t\tawait f();\n"));
        let with_tabs = extended_only(vec![inserted(0, 7)]);
        assert!(
            violations_of(30, &with_tabs, &before, &after).is_empty(),
            "{:?}",
            violations_of(30, &with_tabs, &before, &after)
        );
    }

    /// At the start of a row whose first edit is a move, the indentation painted with the side's
    /// own addition/removal label is the move's shadow: the moved token took one space of the
    /// indentation inside its span, the rest of the change is the addition/removal itself
    /// (cpp-mongodb-mongo-use-auto row 171: 12 -> 64 spaces, 2 `Delete` before, 4 `Insert` after).
    #[test]
    fn a_row_start_move_leaves_its_shadow_indentation_to_the_sides_own_labels() {
        let (before, after) = (rust("  f(a); // x\n"), rust("      f(a); // x\n"));
        let mapping = extended_only(vec![
            deleted(0, 2),
            inserted(0, 4),
            matched((2, 7), (6, 11)), // `f(a);` moved; `// x` survives unpainted
        ]);
        assert!(
            violations_of(30, &mapping, &before, &after).is_empty(),
            "{:?}",
            violations_of(30, &mapping, &before, &after)
        );
        // Control: the same shape with the first edit an update, not a move, is still flagged.
        let (before, after) = (rust("  f(a); // x\n"), rust("      g(a); // x\n"));
        let updated = extended_only(vec![
            deleted(0, 2),
            inserted(0, 4),
            matched((2, 3), (6, 7)), // `f` -> `g`, an update
            matched((3, 7), (7, 11)),
        ]);
        let found = violations_of(30, &updated, &before, &after);
        assert!(
            !found.is_empty(),
            "an update's row-start indentation is not a move shadow"
        );
    }

    #[test]
    fn grown_indentation_is_painted_from_the_start_of_the_row() {
        let (before, after) = (rust("  f();\n"), rust("    await f();\n"));
        let at_the_start = extended_only(vec![inserted(0, 2), inserted(4, 6)]);
        assert!(violations_of(30, &at_the_start, &before, &after).is_empty());
        let next_to_the_token = extended_only(vec![inserted(2, 8)]);
        assert_eq!(
            violations_of(30, &next_to_the_token, &before, &after).len(),
            1
        );
    }

    #[test]
    fn an_updated_first_token_carries_its_indentation_at_the_start_of_the_row() {
        // java-defects4j-jacksondatabind-17-objectmapper row 180: 24-space-indented `|| foo();`
        // becomes 32-space-indented `&& !foo();`. The 24 shared indent spaces are matched across
        // (painted `Move`), the 8 gained are `Insert` from column 0, and `||` -> `&&` is an
        // update. At the start of a row an `Update` carries its indentation like a `Move` does.
        let (before, after) = (
            rust("                        || foo();\n"),
            rust("                                && !foo();\n"),
        );
        let mapping = extended_only(vec![
            inserted(0, 8),              // the gained indentation, from column 0
            matched((0, 24), (8, 32)),   // the shared indentation
            matched((24, 26), (32, 34)), // `||` -> `&&`, an update
            matched((26, 27), (34, 35)), // the space after the operator
            inserted(35, 1),             // `!`
        ]);
        assert!(
            violations_of(30, &mapping, &before, &after).is_empty(),
            "{:?}",
            violations_of(30, &mapping, &before, &after)
        );
        // Control: the same re-indent with the gained spacing left unpainted is still flagged.
        let bare = extended_only(vec![
            matched((0, 24), (8, 32)),
            matched((24, 26), (32, 34)),
            matched((26, 27), (34, 35)),
            inserted(35, 1), // `!`
        ]);
        let found = violations_of(30, &bare, &before, &after);
        assert_eq!(found.len(), 1, "the after row's gained 8 spaces: {found:?}");
        assert!(found[0].contains("first 8 byte(s)"), "{found:?}");
        // Control: mid-row, an update does not carry its space - `Update` and `Move` are
        // compatible only at the start of a row.
        let (before2, after2) = (rust("foo( a);\n"), rust("foo( b);\n"));
        let mid_row = extended_only(vec![matched((4, 5), (4, 5)), matched((5, 6), (5, 6))]);
        let found = violations_of(30, &mid_row, &before2, &after2);
        assert_eq!(found.len(), 2, "one per side: {found:?}");
        assert!(found[0].contains("spacing stays unpainted"), "{found:?}");
    }

    #[test]
    fn a_lone_painting_is_not_held_to_the_rule() {
        let (before, after) = (rust("pub fn f() {}\n"), rust("pub async fn f() {}\n"));
        let lone = painted(vec![("Only one solution", vec![inserted(4, 5)])]);
        assert!(violations_of(30, &lone, &before, &after).is_empty());
    }

    // ── Invariant 31 ────────────────────────────────────────────────────────────────────────

    #[test]
    fn a_changed_version_part_is_painted_whole_and_no_further() {
        // `61516` is columns 13..18 on both sides.
        let (before, after) = (rust("// 7.0-alpha-61516\n"), rust("// 7.0-alpha-61517\n"));
        let whole = extended_only(vec![matched((13, 18), (13, 18))]);
        assert!(violations_of(31, &whole, &before, &after).is_empty());
        assert_eq!(
            violations_of(
                31,
                &extended_only(vec![matched((17, 18), (17, 18))]),
                &before,
                &after
            ),
            [
                "painting 'Extended' before row 1 leaves 4 of the 5 byte(s) of `61516` unpainted, \
                 which becomes `61517` - Extended paints a changed part whole",
                "painting 'Extended' after row 1 leaves 4 of the 5 byte(s) of `61517` unpainted, \
                 which becomes `61516` - Extended paints a changed part whole",
            ]
        );
        let found = violations_of(
            31,
            &extended_only(vec![matched((12, 18), (12, 18))]),
            &before,
            &after,
        );
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(
            found[0].contains("paints the unchanged `-` beside the changed `61516` update"),
            "{found:?}"
        );
    }

    #[test]
    fn a_separator_between_two_changed_parts_goes_with_the_right_hand_one() {
        // `1.0.2` -> `1.1.3`: `0` at 5, the dot at 6, `2` at 7.
        let (before, after) = (rust("// 1.0.2\n"), rust("// 1.1.3\n"));
        let right = extended_only(vec![matched((5, 6), (5, 6)), matched((6, 8), (6, 8))]);
        assert!(violations_of(31, &right, &before, &after).is_empty());
        let one_update = extended_only(vec![matched((5, 8), (5, 8))]);
        assert!(violations_of(31, &one_update, &before, &after).is_empty());
        let unpainted = extended_only(vec![matched((5, 6), (5, 6)), matched((7, 8), (7, 8))]);
        let found = violations_of(31, &unpainted, &before, &after);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(
            found[0].contains("between the changed `0` and `2` unpainted"),
            "{found:?}"
        );
        let moved_dot = extended_only(vec![
            matched((5, 6), (5, 6)),
            matched((6, 7), (6, 7)),
            matched((7, 8), (7, 8)),
        ]);
        assert_eq!(violations_of(31, &moved_dot, &before, &after).len(), 2);
    }

    #[test]
    fn a_date_or_time_separator_goes_with_the_number_on_its_right() {
        // `/04` is columns 7..10, `:07` 16..19; `2022` and `10` are unchanged.
        let (before, after) = (rust("// 2022/04/06 10:07\n"), rust("// 2022/09/06 10:08\n"));
        let attached = extended_only(vec![matched((7, 10), (7, 10)), matched((16, 19), (16, 19))]);
        assert!(violations_of(31, &attached, &before, &after).is_empty());
        let bare = extended_only(vec![matched((8, 10), (8, 10)), matched((17, 19), (17, 19))]);
        let found = violations_of(31, &bare, &before, &after);
        assert_eq!(found.len(), 4, "{found:?}");
        assert!(
            found[0].contains("paints the `/` before the changed `04` unpainted, but a date's"),
            "{found:?}"
        );
        // Not a date: a version's dot still stops beside the change.
        let (before, after) = (rust("// 2022.04\n"), rust("// 2022.09\n"));
        let dotted = extended_only(vec![matched((7, 10), (7, 10))]);
        assert_eq!(violations_of(31, &dotted, &before, &after).len(), 2);
    }

    #[test]
    fn a_month_name_dates_comma_goes_with_the_year() {
        // `May 20, 2024` -> `Jan 06, 2025`: the date is columns 16..28 on both rows, all three
        // parts change, and Extended paints it whole - the comma belongs to the date
        // (vimscript-neovim-neovim-add-two-functions-and-modify-a-few-lines' `Last Change` line).
        let (before, after) = (
            rust("// Last Change: May 20, 2024\n"),
            rust("// Last Change: Jan 06, 2025\n"),
        );
        assert!(
            violations_of(
                31,
                &extended_only(vec![matched((16, 28), (16, 28))]),
                &before,
                &after
            )
            .is_empty()
        );
        // Control: without a month name before the day (`v 20, 2024`), the comma is an ordinary
        // separator, and painting it beside the changed day is still flagged. `20` is columns
        // 5..7, the `,` 7, `2024` 9..13.
        let (before, after) = (rust("// v 20, 2024\n"), rust("// v 21, 2025\n"));
        let found = violations_of(
            31,
            &extended_only(vec![matched((5, 8), (5, 8)), matched((9, 13), (9, 13))]),
            &before,
            &after,
        );
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].contains("paints the unchanged `,`"), "{found:?}");
    }

    #[test]
    fn an_inserted_part_takes_the_separator_on_its_left() {
        let (before, after) = (rust("// 1.2\n"), rust("// 1.2.3\n"));
        assert!(
            violations_of(31, &extended_only(vec![inserted(6, 2)]), &before, &after).is_empty()
        );
        let found = violations_of(31, &extended_only(vec![inserted(7, 1)]), &before, &after);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("takes the separator on its left"),
            "{found:?}"
        );
    }

    #[test]
    fn a_part_inserted_at_the_start_takes_the_separator_on_its_right() {
        let (before, after) = (rust("// 2.3\n"), rust("// 1.2.3\n"));
        assert!(
            violations_of(31, &extended_only(vec![inserted(3, 2)]), &before, &after).is_empty()
        );
        let found = violations_of(31, &extended_only(vec![inserted(3, 1)]), &before, &after);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("takes the separator on its right"),
            "{found:?}"
        );
    }

    #[test]
    fn a_comma_after_a_parameter_expansions_closing_brace_is_an_ordinary_separator() {
        // shellscript-ansible-ansible-add-variable-and-string-expansion, after row 88:
        // `"a=${provider}"` gains `,powershell=${powershell}` (columns 16..41) before the closing
        // quote. The `}` of `${provider}` does not end the string's sequence, so the inserted run
        // takes the `,` on its left, and painting exactly that run passes.
        let (before, after) = (
            shell("t=\"a=${provider}\"\n"),
            shell("t=\"a=${provider},powershell=${powershell}\"\n"),
        );
        let whole = extended_only(vec![inserted(16, 25)]);
        assert!(
            violations_of(31, &whole, &before, &after).is_empty(),
            "{:?}",
            violations_of(31, &whole, &before, &after)
        );
        // Control: the run without its leading `,` (columns 17..41) still takes the separator
        // on its left.
        let found = violations_of(31, &extended_only(vec![inserted(17, 24)]), &before, &after);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("takes the separator on its left"),
            "{found:?}"
        );
    }

    #[test]
    fn an_inserted_run_is_not_slid_across_a_quote() {
        // swift-swiftlang-swift-comment-change, row 1: a JSON comment gains
        // `,"signatureNext":"Parser::parseListItem"` (columns 14..54) before its closing `"}`.
        // The `"` at column 13 pairs with an opening quote before it, so the run cannot slide
        // left over it - the run as inserted, taking the `,` on its left, is the only placement,
        // and painting exactly it passes.
        let (before, after) = (
            rust("// x \"a\":\"get\"}\n"),
            rust("// x \"a\":\"get\",\"signatureNext\":\"Parser::parseListItem\"}\n"),
        );
        let whole = extended_only(vec![inserted(14, 40)]);
        assert!(
            violations_of(31, &whole, &before, &after).is_empty(),
            "{:?}",
            violations_of(31, &whole, &before, &after)
        );
        // Control: the run without its leading `,` is still flagged as painted otherwise.
        let found = violations_of(31, &extended_only(vec![inserted(15, 39)]), &before, &after);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("painted otherwise"), "{found:?}");
    }

    #[test]
    fn an_inserted_part_may_be_painted_as_its_whole_sequence_updated() {
        // c-microsoft-terminal-change-import-path: `json.h` is columns 4..10, `json/json.h` 4..15.
        let (before, after) = (rust("// <json.h>\n"), rust("// <json/json.h>\n"));
        let whole = extended_only(vec![matched((4, 10), (4, 15))]);
        assert!(
            violations_of(31, &whole, &before, &after).is_empty(),
            "{:?}",
            violations_of(31, &whole, &before, &after)
        );
        // Control: an update of only part of the sequence is not the whole path replaced.
        let partial = extended_only(vec![matched((4, 8), (4, 13))]);
        let found = violations_of(31, &partial, &before, &after);
        assert!(
            found.iter().any(|v| v.contains("inside a sequence")),
            "{found:?}"
        );
    }

    #[test]
    fn an_escape_sequence_is_part_of_its_word() {
        // `\\0` is columns 9..12, `\\000` 9..14.
        let (before, after) = (rust("let s = \"\\\\0\";\n"), rust("let s = \"\\\\000\";\n"));
        let whole = extended_only(vec![matched((9, 12), (9, 14))]);
        assert!(violations_of(31, &whole, &before, &after).is_empty());
        let digits_only = extended_only(vec![matched((11, 12), (11, 14))]);
        assert_eq!(violations_of(31, &digits_only, &before, &after).len(), 2);
    }

    #[test]
    fn a_code_identifier_is_left_to_invariant_16() {
        let (before, after) = (rust("let v = alpha;\n"), rust("let v = alphb;\n"));
        let one_letter = extended_only(vec![matched((12, 13), (12, 13))]);
        assert!(violations_of(31, &one_letter, &before, &after).is_empty());
    }

    #[test]
    fn a_lone_painting_is_held_to_whole_parts() {
        let (before, after) = (rust("// 7.0-alpha-61516\n"), rust("// 7.0-alpha-61517\n"));
        let lone = painted(vec![(
            "Only one solution",
            vec![matched((17, 18), (17, 18))],
        )]);
        assert!(!violations_of(31, &lone, &before, &after).is_empty());
    }

    #[test]
    fn a_lone_minimal_painting_is_not_held_to_whole_parts() {
        let (before, after) = (rust("// 7.0-alpha-61516\n"), rust("// 7.0-alpha-61517\n"));
        let lone = painted(vec![("Minimal", vec![matched((17, 18), (17, 18))])]);
        assert!(violations_of(31, &lone, &before, &after).is_empty());
    }

    // ── Invariant 32 ────────────────────────────────────────────────────────────────────────

    fn reindent_entry(
        operation: HumanTextOperation,
        before: Vec<HumanTextSpan>,
        after: Vec<HumanTextSpan>,
    ) -> HumanTextEntry {
        HumanTextEntry {
            operation,
            before,
            after,
        }
    }

    /// `java-add-exception-handling`'s shape: a body wrapped in a new block, its lines four
    /// spaces deeper.
    fn wrapped() -> (Code, Code) {
        (
            rust("fn f() {\n    a();\n    b();\n}\n"),
            rust("fn f() {\n    if x {\n        a();\n        b();\n    }\n}\n"),
        )
    }

    /// The wrapper, painted as the paintings do: inserted lines from column 0.
    fn wrapper() -> Vec<HumanTextEntry> {
        vec![
            reindent_entry(HumanTextOperation::Insert, vec![], vec![span(1, 0, 1, 10)]),
            reindent_entry(HumanTextOperation::Insert, vec![], vec![span(4, 0, 4, 5)]),
        ]
    }

    #[test]
    fn a_reindented_line_painting_its_new_indentation_passes() {
        let (before, after) = wrapped();
        let mut entries = wrapper();
        for (b, a) in [(1, 2), (2, 3)] {
            entries.push(reindent_entry(
                HumanTextOperation::Insert,
                vec![],
                vec![span(a, 0, a, 4)],
            ));
            entries.push(reindent_entry(
                HumanTextOperation::Match,
                vec![span(b, 0, b, 8)],
                vec![span(a, 4, a, 12)],
            ));
        }
        let mapping = painted(vec![("Minimal", vec![]), ("Extended", entries)]);
        assert!(violations_of(32, &mapping, &before, &after).is_empty());
    }

    /// Moving the whole indentation with the code hides that the line went one level deeper. One
    /// violation for the block of two lines.
    #[test]
    fn a_reindented_block_painted_moved_whole_is_one_violation() {
        let (before, after) = wrapped();
        let mut entries = wrapper();
        for (b, a) in [(1, 2), (2, 3)] {
            entries.push(reindent_entry(
                HumanTextOperation::Match,
                vec![span(b, 0, b, 8)],
                vec![span(a, 0, a, 12)],
            ));
        }
        let mapping = painted(vec![("Minimal", vec![]), ("Extended", entries)]);
        let found = violations_of(32, &mapping, &before, &after);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(found[0].contains("keeps 2 line(s)"), "{found:?}");
        assert!(found[0].contains("gains 4 byte(s)"), "{found:?}");
    }

    /// Unpainted code does not excuse the indentation (`c-openssl-openssl-whitespace-only-2`
    /// paints only the change).
    #[test]
    fn a_reindented_line_left_unpainted_is_reported() {
        let (before, after) = wrapped();
        let mapping = painted(vec![("Minimal", vec![]), ("Extended", wrapper())]);
        assert_eq!(violations_of(32, &mapping, &before, &after).len(), 1);
    }

    /// Where indentation is syntax, `Minimal` must paint the change too.
    #[test]
    fn a_python_minimal_painting_must_paint_a_reindentation() {
        let (before, after) = python_wrapped();
        let unpainted = painted(vec![
            ("Minimal", python_wrapped_minimal()[..1].to_vec()),
            ("Extended", python_wrapped_minimal()),
        ]);
        let found = violations_of(32, &unpainted, &before, &after);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(found[0].contains("'Minimal'"), "{found:?}");

        let painted_both = painted(vec![
            ("Minimal", python_wrapped_minimal()),
            ("Extended", python_wrapped_minimal()),
        ]);
        assert!(violations_of(32, &painted_both, &before, &after).is_empty());
    }

    /// `settings-example-python` after row 37: an indented `if` wrapping a kept loop.
    fn python_nested_wrap() -> (Code, Code) {
        (
            python("def f():\n    for s in xs:\n        print(s)\n"),
            python("def f():\n    if d:\n        for s in xs:\n            print(s)\n"),
        )
    }

    fn python_nested_wrap_minimal(opener_from: usize) -> Vec<HumanTextEntry> {
        [(1, opener_from, 9), (2, 0, 4), (3, 0, 4)]
            .into_iter()
            .map(|(row, from, to)| HumanTextEntry {
                operation: HumanTextOperation::Insert,
                before: Vec::new(),
                after: vec![span(row, from, row, to)],
            })
            .collect()
    }

    #[test]
    fn a_block_opener_is_painted_from_column_0_under_minimal() {
        let (before, after) = python_nested_wrap();
        let whole = painted(vec![
            ("Minimal", python_nested_wrap_minimal(0)),
            ("Extended", python_nested_wrap_minimal(0)),
        ]);
        for rule in [6, 32, 36] {
            let found = violations_of(rule, &whole, &before, &after);
            assert!(found.is_empty(), "{rule}: {found:#?}");
        }

        let from_the_keyword = painted(vec![
            ("Minimal", python_nested_wrap_minimal(4)),
            ("Extended", python_nested_wrap_minimal(0)),
        ]);
        let found = violations_of(36, &from_the_keyword, &before, &after);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(found[0].contains("after row 2"), "{found:?}");
    }

    /// The mirror: a removed `if` the loop came out from under paints its indentation `Delete`.
    #[test]
    fn a_removed_block_opener_is_painted_from_column_0_under_minimal() {
        let (after, before) = python_nested_wrap();
        let entries = |opener_from: usize| -> Vec<HumanTextEntry> {
            [(1, opener_from, 9), (2, 0, 4), (3, 0, 4)]
                .into_iter()
                .map(|(row, from, to)| HumanTextEntry {
                    operation: HumanTextOperation::Delete,
                    before: vec![span(row, from, row, to)],
                    after: Vec::new(),
                })
                .collect()
        };
        let whole = painted(vec![("Minimal", entries(0)), ("Extended", entries(0))]);
        assert!(violations_of(36, &whole, &before, &after).is_empty());
        assert!(violations_of(6, &whole, &before, &after).is_empty());
        let short = painted(vec![("Minimal", entries(4)), ("Extended", entries(0))]);
        assert_eq!(violations_of(36, &short, &before, &after).len(), 1);
    }

    /// A continuation line's indentation is not syntax: list items that lost four spaces when
    /// their `[` joined the line above need no `Minimal` painting
    /// (`python-scrapy-scrapy-assert-to-assert`).
    #[test]
    fn a_python_continuation_line_is_not_held_to_its_indentation_under_minimal() {
        let before = python("check(\n    x,\n        [\n            1,\n        ],\n)\n");
        let after = python("check(\n    x,\n    [\n        1,\n    ],\n)\n");
        let mapping = painted(vec![("Minimal", vec![]), ("Extended", vec![])]);
        let minimal: Vec<String> = violations_of(32, &mapping, &before, &after)
            .into_iter()
            .filter(|found| found.contains("'Minimal'"))
            .collect();
        assert!(minimal.is_empty(), "{minimal:#?}");
        assert!(!violations_of(32, &mapping, &before, &after).is_empty());
    }

    /// A new line that wraps nothing keeps its indentation unpainted under `Minimal`, Python too.
    #[test]
    fn a_new_python_line_that_opens_no_block_leaves_its_indentation_alone() {
        let before = python("def f():\n    pass\n");
        let after = python("def f():\n    y = 2\n    pass\n");
        let entry = |from: usize| HumanTextEntry {
            operation: HumanTextOperation::Insert,
            before: Vec::new(),
            after: vec![span(1, from, 1, 9)],
        };
        let claimed = painted(vec![
            ("Minimal", vec![entry(0)]),
            ("Extended", vec![entry(0)]),
        ]);
        assert_eq!(violations_of(6, &claimed, &before, &after).len(), 1);
        let left = painted(vec![
            ("Minimal", vec![entry(4)]),
            ("Extended", vec![entry(0)]),
        ]);
        assert!(violations_of(6, &left, &before, &after).is_empty());
        assert!(violations_of(36, &left, &before, &after).is_empty());
    }

    /// Elsewhere it stays an `Extended` rule.
    #[test]
    fn a_rust_minimal_painting_need_not_paint_a_reindentation() {
        let (before, after) = wrapped();
        let mut entries = wrapper();
        for (b, a) in [(1, 2), (2, 3)] {
            entries.push(reindent_entry(
                HumanTextOperation::Insert,
                vec![],
                vec![span(a, 0, a, 4)],
            ));
            entries.push(reindent_entry(
                HumanTextOperation::Match,
                vec![span(b, 0, b, 8)],
                vec![span(a, 4, a, 12)],
            ));
        }
        let mapping = painted(vec![("Minimal", vec![]), ("Extended", entries)]);
        assert!(violations_of(32, &mapping, &before, &after).is_empty());
    }

    #[test]
    fn an_unwrapped_line_paints_the_indentation_it_lost() {
        let (after, before) = wrapped();
        let unwrapper = vec![
            reindent_entry(HumanTextOperation::Delete, vec![span(1, 0, 1, 10)], vec![]),
            reindent_entry(HumanTextOperation::Delete, vec![span(4, 0, 4, 5)], vec![]),
        ];
        let mut entries = unwrapper.clone();
        for b in [2, 3] {
            entries.push(reindent_entry(
                HumanTextOperation::Delete,
                vec![span(b, 0, b, 4)],
                vec![],
            ));
        }
        let mapping = painted(vec![("Minimal", vec![]), ("Extended", entries)]);
        assert!(violations_of(32, &mapping, &before, &after).is_empty());

        let mapping = painted(vec![("Minimal", vec![]), ("Extended", unwrapper)]);
        let found = violations_of(32, &mapping, &before, &after);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(found[0].contains("loses 4 byte(s)"), "{found:?}");
    }

    /// Tabs turned into spaces share no byte: both sides' indentation is the change.
    #[test]
    fn indentation_with_no_common_tail_is_changed_whole() {
        assert_eq!(
            indentation_change(b"\t", b"    "),
            [Some((1, TextLabel::Delete)), Some((4, TextLabel::Insert))]
        );
        assert_eq!(
            indentation_change(b"", b"  "),
            [None, Some((2, TextLabel::Insert))]
        );
        assert_eq!(
            indentation_change(b"\t\t", b"\t"),
            [Some((1, TextLabel::Delete)), None]
        );
    }

    /// A line whose code the painting inserts or deletes is not kept, whatever its text.
    #[test]
    fn a_line_painted_inserted_is_not_judged() {
        let (before, after) = (rust("a();\n"), rust("    a();\n"));
        let insert = vec![reindent_entry(
            HumanTextOperation::Insert,
            vec![],
            vec![span(0, 4, 0, 8)],
        )];
        let mapping = painted(vec![("Minimal", vec![]), ("Extended", insert)]);
        assert!(violations_of(32, &mapping, &before, &after).is_empty());
    }

    /// `java-add-exception-handling`: trimmed, every `}` reads the same, so a line diff over
    /// trimmed rows alone pairs the class's `}` with the method's. Rows that read the same with
    /// their indentation are lined up first.
    #[test]
    fn closing_brackets_line_up_with_their_own_indentation_first() {
        let before = rust("class C {\n    fn f() {\n        a();\n    }\n}\n");
        let after = rust(
            "class C {\n    fn f() {\n        if x {\n            a();\n        }\n    }\n}\n",
        );
        let entries = vec![
            reindent_entry(HumanTextOperation::Insert, vec![], vec![span(2, 0, 2, 14)]),
            reindent_entry(HumanTextOperation::Insert, vec![], vec![span(3, 0, 3, 4)]),
            reindent_entry(
                HumanTextOperation::Match,
                vec![span(2, 0, 2, 12)],
                vec![span(3, 4, 3, 16)],
            ),
            reindent_entry(HumanTextOperation::Insert, vec![], vec![span(4, 0, 4, 9)]),
        ];
        let mapping = painted(vec![("Minimal", vec![]), ("Extended", entries)]);
        let found = violations_of(32, &mapping, &before, &after);
        assert!(found.is_empty(), "{found:#?}");
    }

    #[test]
    fn a_lone_painting_is_exempt_from_rule_32() {
        let (before, after) = wrapped();
        let mapping = painted(vec![("Only one solution", wrapper())]);
        assert!(violations_of(32, &mapping, &before, &after).is_empty());
    }
}
