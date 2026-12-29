// TEMPORARY (uncommitted): tests the settings-example painting rules against every other
// fixture. `cargo test --release --lib --features test-fixtures settings_rules_census --
// --ignored --nocapture`. Writes a TSV of every exception to $CENSUS_OUT if set.

#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]

use super::*;
use crate::diff::text::RenderOptions;
use crate::test::helper::human_mapping::invariants::{
    ground_truth_invariant_violations, painted_labels,
};
use std::collections::{BTreeMap, HashMap, HashSet};

type Labels = Vec<Option<TextLabel>>;

/// `case` -> set of (side, 0-based row) the review queue flags.
fn review_queue() -> HashMap<String, HashSet<(usize, usize)>> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("review_queue.tsv");
    let mut out: HashMap<String, HashSet<(usize, usize)>> = HashMap::new();
    let Ok(text) = fs::read_to_string(path) else {
        return out;
    };
    for line in text.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.splitn(3, '\t');
        let (Some(case), Some(sites)) = (fields.next(), fields.next()) else {
            continue;
        };
        let entry = out.entry(case.to_string()).or_default();
        for site in sites.split_whitespace() {
            let side = match site.as_bytes().first() {
                Some(b'b') => 0,
                Some(b'a') => 1,
                _ => continue,
            };
            // A site may qualify its file (`b3:queue/pop.go`); the census counts rows only.
            let row = site[1..].split(':').next().unwrap_or_default();
            if let Ok(row) = row.parse::<usize>() {
                entry.insert((side, row.saturating_sub(1)));
            }
        }
    }
    out
}

fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn row_starts(contents: &str) -> Vec<usize> {
    let mut starts = vec![0];
    for (i, b) in contents.bytes().enumerate() {
        if b == b'\n' {
            starts.push(i + 1);
        }
    }
    starts
}

fn row_of(starts: &[usize], offset: usize) -> usize {
    match starts.binary_search(&offset) {
        Ok(r) => r,
        Err(r) => r - 1,
    }
}

/// Whether `offset` sits in a node whose kind (or an ancestor's) names a string or a comment.
fn enclosing_kind(code: &Code, offset: usize, needle: &[&str]) -> bool {
    let Some(tree) = code.ast.as_ref() else {
        return false;
    };
    let Some(mut node) = tree
        .root_node()
        .descendant_for_byte_range(offset, offset + 1)
    else {
        return false;
    };
    loop {
        let kind = node.kind();
        if needle.iter().any(|n| kind.contains(n)) {
            return true;
        }
        match node.parent() {
            Some(parent) => node = parent,
            None => return false,
        }
    }
}

fn in_string(code: &Code, offset: usize) -> bool {
    enclosing_kind(
        code,
        offset,
        &[
            "string",
            "template",
            "heredoc",
            "interpolat",
            "char_data",
            "attribute_value",
        ],
    )
}

fn in_comment(code: &Code, offset: usize) -> bool {
    enclosing_kind(code, offset, &["comment"])
}

/// The label a side's own addition/removal carries.
fn own(side: usize) -> TextLabel {
    if side == 0 {
        TextLabel::Delete
    } else {
        TextLabel::Insert
    }
}

#[derive(Default)]
struct Census {
    /// (rule, bucket, outcome) -> count
    counts: BTreeMap<(String, &'static str, String), usize>,
    /// rule, bucket, outcome, fixture, side, row, text
    examples: Vec<(String, &'static str, String, String, usize, usize, String)>,
}

struct Ctx<'a> {
    name: &'a str,
    settings: bool,
    rq: Option<&'a HashSet<(usize, usize)>>,
}

impl Ctx<'_> {
    fn bucket(&self, side: usize, row: usize) -> &'static str {
        if self.settings {
            "settings"
        } else {
            match self.rq {
                None => "clean",
                Some(rows) if rows.contains(&(side, row)) => "rq-row",
                Some(_) => "rq-fixture",
            }
        }
    }
}

impl Census {
    #[allow(clippy::too_many_arguments)]
    fn record(
        &mut self,
        ctx: &Ctx,
        rule: &str,
        outcome: &str,
        expected: bool,
        side: usize,
        row: usize,
        line: &str,
    ) {
        let bucket = ctx.bucket(side, row);
        let tagged = format!("{} {outcome}", if expected { "OK " } else { "BAD" });
        *self
            .counts
            .entry((rule.to_string(), bucket, tagged.clone()))
            .or_default() += 1;
        if !expected || bucket == "settings" {
            self.examples.push((
                rule.to_string(),
                bucket,
                tagged,
                ctx.name.to_string(),
                side,
                row + 1,
                line.trim().chars().take(140).collect(),
            ));
        }
    }
}

/// Every check that reads one preset's painting on one side.
fn check_side(
    census: &mut Census,
    ctx: &Ctx,
    preset: &str,
    side: usize,
    code: &Code,
    labels: &Labels,
    other_code: &Code,
    other_labels: &Labels,
) {
    let text = code.contents.as_bytes();
    // Kept (unpainted, visible) bytes pair in order across the sides; `None` when the two
    // streams disagree, and pure-addition checks are skipped.
    let kept = |c: &Code, l: &Labels| -> Vec<usize> {
        let t = c.contents.as_bytes();
        (0..t.len().min(l.len()))
            .filter(|&k| l[k].is_none() && !t[k].is_ascii_whitespace())
            .collect()
    };
    let mine = kept(code, labels);
    let theirs = kept(other_code, other_labels);
    let other_text = other_code.contents.as_bytes();
    let aligned = mine.len() == theirs.len()
        && mine
            .iter()
            .zip(&theirs)
            .all(|(&a, &b)| text[a] == other_text[b]);
    // Whether the other side has a non-move edit between the partners of the kept bytes around
    // `start..end`: `Some(true)` a replacement, `Some(false)` a pure addition/removal.
    let replaced = |start: usize, end: usize| -> Option<u8> {
        if !aligned {
            return None;
        }
        let k = mine.partition_point(|&o| o < start);
        if k == 0 || mine.partition_point(|&o| o < end) != k {
            return None;
        }
        let lo = theirs[k - 1] + 1;
        let hi = theirs.get(k).copied().unwrap_or(other_text.len());
        let _ = hi;
        let first = (lo..other_labels.len().min(other_text.len()))
            .find(|&o| !other_text[o].is_ascii_whitespace());
        Some(match first.map(|o| other_labels[o]) {
            Some(l) if l == Some(own(1 - side)) => 1,
            Some(Some(TextLabel::Update)) => 2,
            Some(Some(TextLabel::Move)) => 3,
            _ => 0,
        })
    };
    let kind_of = |start: usize, end: usize| match replaced(start, end) {
        Some(0) => "",
        Some(1) => " [replacement]",
        Some(2) => " [beside update]",
        Some(_) => " [beside move]",
        None => " [unaligned]",
    };
    let starts = row_starts(&code.contents);
    let n = text.len().min(labels.len());
    let lab = |i: usize| if i < n { labels[i] } else { None };
    let line_of = |i: usize| {
        let r = row_of(&starts, i);
        let s = starts[r];
        let e = starts.get(r + 1).copied().unwrap_or(text.len());
        (r, String::from_utf8_lossy(&text[s..e]).into_owned())
    };
    let extended = preset == "Extended";

    for i in 0..n {
        let b = text[i];

        // 2.5: a format directive's `%` (`%d` -> `%ld`): Extended paints it with the word,
        // Minimal leaves it.
        if b == b'%' && i + 1 < n && i > 0 && lab(i - 1).is_none() {
            let mut j = i + 1;
            while j < n && (text[j] == b'-' || text[j] == b'.' || text[j].is_ascii_digit()) {
                j += 1;
            }
            let letters = j;
            while j < n && text[j].is_ascii_alphabetic() {
                j += 1;
            }
            if j > letters
                && j - letters <= 3
                && (j >= n || !is_word(text[j]))
                && (i + 1..j).any(|k| lab(k).is_some())
                && (i + 1..j).any(|k| lab(k).is_none())
                && in_string(code, i)
            {
                let (row, line) = line_of(i);
                let painted = lab(i).is_some();
                let outcome = if painted { "% painted" } else { "% kept" };
                census.record(
                    ctx,
                    &format!("2.5 {preset}"),
                    outcome,
                    painted == extended,
                    side,
                    row,
                    &line,
                );
            }
        }

        // 2.6: a colour's `#` is kept when only its digits change.
        if b == b'#' && i > 0 && lab(i - 1).is_none() {
            let mut j = i + 1;
            while j < n && text[j].is_ascii_hexdigit() {
                j += 1;
            }
            let digits = j - i - 1;
            if matches!(digits, 3 | 4 | 6 | 8)
                && (j >= n || !is_word(text[j]))
                && (i + 1..j).any(|k| lab(k).is_some())
                && !in_comment(code, i)
            {
                let (row, line) = line_of(i);
                let painted = lab(i).is_some();
                let outcome = if painted { "# painted" } else { "# kept" };
                census.record(
                    ctx,
                    &format!("2.6 {preset}"),
                    outcome,
                    !painted,
                    side,
                    row,
                    &line,
                );
            }
        }

        // 2.9: an interpolation keeps its delimiters while the name inside changes.
        if b == b'$' && i > 0 && lab(i - 1).is_none() && in_string(code, i) {
            if i + 1 < n && text[i + 1] == b'{' {
                let mut j = i + 2;
                while j < n && is_word(text[j]) {
                    j += 1;
                }
                if j > i + 2
                    && j < n
                    && text[j] == b'}'
                    && (i + 2..j).any(|k| lab(k).is_some())
                    && lab(j + 1).is_none()
                {
                    let (row, line) = line_of(i);
                    let painted = lab(i).is_some() || lab(i + 1).is_some() || lab(j).is_some();
                    let outcome = if painted { "${ } painted" } else { "${ } kept" };
                    census.record(
                        ctx,
                        &format!("2.9 {preset}"),
                        outcome,
                        !painted,
                        side,
                        row,
                        &line,
                    );
                }
            } else {
                let mut j = i + 1;
                while j < n && is_word(text[j]) {
                    j += 1;
                }
                if j > i + 1
                    && (i + 1..j).any(|k| lab(k).is_some())
                    && (i + 1..j).any(|k| lab(k).is_none())
                    && (j >= n || lab(j).is_none())
                {
                    let (row, line) = line_of(i);
                    let painted = lab(i).is_some();
                    let outcome = if painted {
                        "bare $ painted"
                    } else {
                        "bare $ kept"
                    };
                    census.record(
                        ctx,
                        &format!("2.9 {preset}"),
                        outcome,
                        !painted,
                        side,
                        row,
                        &line,
                    );
                }
            }
        }

        // 2.11: a doubled bracket gains its new bracket on the outside.
        if i + 1 < n && ((b == b'[' && text[i + 1] == b'[') || (b == b']' && text[i + 1] == b']')) {
            let first = lab(i) == Some(own(side));
            let second = lab(i + 1) == Some(own(side));
            let around_kept = (i == 0 || lab(i - 1).is_none()) && lab(i + 2).is_none();
            // `[[ ` and ` ]]`, not nested indexing (`range[1]]`).
            let spaced = if b == b'[' {
                text.get(i + 2) == Some(&b' ')
            } else {
                i > 0 && text[i - 1] == b' '
            };
            let around_kept = around_kept && spaced;
            if first != second && around_kept && !in_string(code, i) && !in_comment(code, i) {
                let (row, line) = line_of(i);
                let outer = if b == b'[' { first } else { second };
                let outcome = if outer {
                    "outer bracket"
                } else {
                    "inner bracket"
                };
                census.record(
                    ctx,
                    &format!("2.11 {preset}"),
                    outcome,
                    outer,
                    side,
                    row,
                    &line,
                );
            }
        }

        // 5.1 (Extended): a `.` right before an update joins it only when something earlier on
        // its row is painted.
        if extended
            && b == b'.'
            && i > 0
            && i + 1 < n
            && (is_word(text[i - 1]) || matches!(text[i - 1], b')' | b']'))
            && is_word(text[i + 1])
            && !(text[i - 1].is_ascii_digit() && text[i + 1].is_ascii_digit())
            && lab(i + 1) == Some(TextLabel::Update)
            && lab(i - 1).is_none()
            && !in_string(code, i)
            && !in_comment(code, i)
        {
            let (row, line) = line_of(i);
            let row_start = starts[row];
            let earlier =
                (row_start..i).any(|k| lab(k).is_some() && !text[k].is_ascii_whitespace());
            let joined = lab(i).is_some();
            let outcome = format!(
                "{} / {}",
                if earlier {
                    "earlier paint"
                } else {
                    "first on row"
                },
                if joined { "dot joined" } else { "dot left" }
            );
            census.record(
                ctx,
                &format!("5.1 {preset}"),
                &outcome,
                joined == earlier,
                side,
                row,
                &line,
            );
        }
    }

    // Run-based checks.
    let mut i = 0;
    while i < n {
        let Some(label) = lab(i) else {
            i += 1;
            continue;
        };
        let mut j = i;
        while j < n && lab(j) == Some(label) && text[j] != b'\n' {
            j += 1;
        }
        // The run is i..j on one row (trailing blanks inside it trimmed for the visible end).
        let mut vis_start = i;
        while vis_start < j && text[vis_start] == b' ' {
            vis_start += 1;
        }
        let mut vis_end = j;
        while vis_end > vis_start && text[vis_end - 1] == b' ' {
            vis_end -= 1;
        }
        if extended && label == own(side) && vis_start < vis_end {
            let (row, line) = line_of(vis_start);
            let row_start = starts[row];
            // 5.3 before: the visible start is preceded by one blank and kept visible text.
            if vis_start >= row_start + 2
                && text[vis_start - 1] == b' '
                && text[vis_start - 2] != b' '
                && text[vis_start - 2] != b'\t'
                && lab(vis_start - 2).is_none()
                && !(starts.contains(&vis_start))
                && (row_start..vis_start - 1).any(|k| !text[k].is_ascii_whitespace())
                && !in_string(code, vis_start)
                && !in_comment(code, vis_start)
            {
                let opens_bracket = matches!(text[vis_start], b'(' | b'[' | b'{');
                let wrapper = is_word(text[vis_start])
                    && text[vis_end - 1] == b'('
                    && !text[vis_start..vis_end].contains(&b' ');
                let kind = kind_of(vis_start, vis_end);
                let owns = lab(vis_start - 1) == Some(label);
                if opens_bracket {
                    let outcome = if owns {
                        "bracket piece took blank"
                    } else {
                        "bracket piece left blank"
                    };
                    census.record(
                        ctx,
                        &format!("5.3 Extended (bracket-led){kind}"),
                        outcome,
                        !owns,
                        side,
                        row,
                        &line,
                    );
                } else if !is_word(text[vis_start]) {
                    // a sigil or operator, not a word
                } else if vis_end < n
                    && vis_end == j
                    && (is_word(text[vis_end]) || matches!(text[vis_end - 1], b'.' | b':' | b'>'))
                    && lab(vis_end).is_none()
                {
                    let outcome = if owns {
                        "blank before taken"
                    } else {
                        "blank before left"
                    };
                    census.record(
                        ctx,
                        &format!("5.3 Extended (prefix glued to kept word){kind}"),
                        outcome,
                        owns,
                        side,
                        row,
                        &line,
                    );
                } else if wrapper {
                    let outcome = if owns {
                        "wrapper took blank"
                    } else {
                        "wrapper left blank"
                    };
                    census.record(
                        ctx,
                        &format!("5.3 Extended (added `name(` wrapper){kind}"),
                        outcome,
                        !owns,
                        side,
                        row,
                        &line,
                    );
                } else if text[vis_start - 2] == b',' {
                    let outcome = if owns {
                        "blank after , taken"
                    } else {
                        "blank after , left"
                    };
                    census.record(
                        ctx,
                        &format!("5.6 Extended (added item){kind}"),
                        outcome,
                        owns,
                        side,
                        row,
                        &line,
                    );
                } else {
                    let outcome = if owns {
                        "blank before taken"
                    } else {
                        "blank before left"
                    };
                    census.record(
                        ctx,
                        &format!("5.3 Extended (added word){kind}"),
                        outcome,
                        owns,
                        side,
                        row,
                        &line,
                    );
                }
            }
            // 5.3 after: the visible end is followed by one blank and kept visible text, and the
            // run also has a blank before it (so the before-blank question is settled).
            if vis_end + 2 < n
                && text[vis_end] == b' '
                && text[vis_end + 1] != b' '
                && text[vis_end + 1] != b'\n'
                && lab(vis_end + 1).is_none()
                && vis_start > row_start
                && text[vis_start - 1] == b' '
                && (row_start..vis_start - 1).any(|k| !text[k].is_ascii_whitespace())
                && is_word(text[vis_end - 1])
                && !in_string(code, vis_start)
                && !in_comment(code, vis_start)
            {
                let took = lab(vis_end) == Some(label);
                let outcome = if took {
                    "blank after taken"
                } else {
                    "blank after left"
                };
                let kind = kind_of(vis_start, vis_end);
                census.record(
                    ctx,
                    &format!("5.3 Extended (blank after added word){kind}"),
                    outcome,
                    !took,
                    side,
                    row,
                    &line,
                );
            }
            // 5.5: a list's new head, right after its opener, up to a `,` before kept text.
            if vis_start > row_start
                && matches!(text[vis_start - 1], b'[' | b'(' | b'{')
                && lab(vis_start - 1).is_none()
                && text[vis_end - 1] == b','
                && vis_end < n
                && text[vis_end] == b' '
                && vis_end + 1 < n
                && lab(vis_end + 1).is_none()
                && text[vis_end + 1] != b'\n'
            {
                let took = lab(vis_end) == Some(label);
                let outcome = if took {
                    "head took blank"
                } else {
                    "head left blank"
                };
                let kind = kind_of(vis_start, vis_end);
                census.record(
                    ctx,
                    &format!("5.5 Extended (list head){kind}"),
                    outcome,
                    took,
                    side,
                    row,
                    &line,
                );
            }
        }
        i = j.max(i + 1);
    }

    // 3.1 (Extended): kept text between two non-move painted pieces of one row is moved.
    if extended {
        for r in 0..starts.len() {
            let s = starts[r];
            let e = starts
                .get(r + 1)
                .map(|x| x - 1)
                .unwrap_or(text.len())
                .min(n);
            if e <= s || e - s > 120 {
                continue;
            }
            // Visible segments of one class: Some(edit), Move, or None (unpainted).
            let mut segments: Vec<(usize, usize, Option<TextLabel>)> = Vec::new();
            for k in s..e {
                if text[k].is_ascii_whitespace() {
                    continue;
                }
                let l = lab(k);
                match segments.last_mut() {
                    Some(last) if last.2 == l => last.1 = k + 1,
                    _ => segments.push((k, k + 1, l)),
                }
            }
            let is_edit = |l: Option<TextLabel>| {
                matches!(
                    l,
                    Some(TextLabel::Update | TextLabel::Insert | TextLabel::Delete)
                )
            };
            for w in 1..segments.len().saturating_sub(1) {
                let (a, b, l) = segments[w];
                if is_edit(l) {
                    continue;
                }
                let left = segments[..w]
                    .iter()
                    .rev()
                    .find(|x| x.2 != Some(TextLabel::Move) || is_edit(x.2));
                let right = segments[w + 1..]
                    .iter()
                    .find(|x| x.2 != Some(TextLabel::Move) || is_edit(x.2));
                let (Some(left), Some(right)) = (left, right) else {
                    continue;
                };
                if !is_edit(left.2) || !is_edit(right.2) {
                    continue;
                }
                if l.is_none() && in_comment(code, a) {
                    continue;
                }
                let line = String::from_utf8_lossy(&text[s..e]).into_owned();
                let moved = l == Some(TextLabel::Move);
                let outcome = if moved {
                    "between edits: moved"
                } else {
                    "between edits: unpainted"
                };
                let _ = b;
                census.record(
                    ctx,
                    "3.1 Extended (kept between edits)",
                    outcome,
                    moved,
                    side,
                    r,
                    &line,
                );
            }
        }
    }
}

#[test]
#[ignore]
fn settings_rules_census() -> Result<()> {
    let rq = review_queue();
    let diffs_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("test")
        .join("data")
        .join("diffs");
    let mut names: Vec<String> = Vec::new();
    for dataset in crate::test::helper::DIFF_DATASETS {
        let dir = diffs_dir.join(dataset);
        if !dir.is_dir() {
            continue;
        }
        for entry in fs::read_dir(&dir)?.filter_map(|entry| entry.ok()) {
            if entry.path().join("human_mapping.json").exists() {
                names.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
    }
    names.sort();

    let mut census = Census::default();
    // invariant -> bucket -> (fixtures, violations)
    let mut invariants: BTreeMap<u8, BTreeMap<&'static str, (HashSet<String>, usize)>> =
        BTreeMap::new();
    let mut fixture_buckets: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut lone = 0usize;
    let mut painted = 0usize;

    for name in &names {
        let Ok(pair) = crate::test::helper::handmade_test_code_pair(name) else {
            continue;
        };
        let (before, after) = &*pair;
        let Ok(mapping) = load(name) else { continue };
        if mapping.text_mappings.is_empty() {
            continue;
        }
        painted += 1;
        let ctx = Ctx {
            name,
            settings: name.starts_with("settings-example-"),
            rq: rq.get(name.as_str()),
        };
        let fb = if ctx.settings {
            "settings"
        } else if ctx.rq.is_some() {
            "rq-fixture"
        } else {
            "clean"
        };
        *fixture_buckets.entry(fb).or_default() += 1;

        let checked = ground_truth_invariant_violations(name);
        if checked.is_err() {
            eprintln!("invariants failed to run: {name}");
        }
        if let Ok(violations) = checked {
            for v in &violations {
                if v.invariant >= 40 {
                    eprintln!("NEW {name}: {v}");
                }
                let bucket = if ctx.settings {
                    "settings"
                } else {
                    match ctx.rq {
                        None => "clean",
                        Some(rows) => {
                            let flagged = v.sites.iter().any(|s| {
                                (s.span.start_row..=s.span.end_row)
                                    .any(|r| rows.contains(&(s.side, r)))
                            });
                            if flagged { "rq-row" } else { "rq-fixture" }
                        }
                    }
                };
                let e = invariants
                    .entry(v.invariant)
                    .or_default()
                    .entry(bucket)
                    .or_default();
                e.0.insert(name.clone());
                e.1 += 1;
            }
        }

        if mapping.text_mappings.len() == 1 {
            lone += 1;
            continue;
        }
        for (preset, options) in [
            ("Minimal", RenderOptions::MINIMAL),
            ("Extended", RenderOptions::EXTENDED),
        ] {
            let Ok(paintings) = paintings_for_mode(&mapping, options) else {
                continue;
            };
            let Some(named) = paintings.first() else {
                continue;
            };
            let Ok(labels) = painted_labels(named, before, after) else {
                continue;
            };
            check_side(
                &mut census,
                &ctx,
                preset,
                0,
                before,
                &labels[0],
                after,
                &labels[1],
            );
            check_side(
                &mut census,
                &ctx,
                preset,
                1,
                after,
                &labels[1],
                before,
                &labels[0],
            );
        }
    }

    eprintln!(
        "fixtures with a painting: {painted} ({lone} lone, skipped for preset rules); by bucket: {fixture_buckets:?}"
    );
    eprintln!("\n== invariants: violations (fixtures) per bucket ==");
    for (inv, buckets) in &invariants {
        let cells: Vec<String> = ["settings", "clean", "rq-fixture", "rq-row"]
            .iter()
            .map(|b| {
                buckets
                    .get(b)
                    .map(|(f, v)| format!("{b}={v}({})", f.len()))
                    .unwrap_or_else(|| format!("{b}=0"))
            })
            .collect();
        eprintln!("inv {inv:>2}: {}", cells.join("  "));
    }
    eprintln!("\n== rule checks ==");
    for ((rule, bucket, outcome), count) in &census.counts {
        eprintln!("{rule}\t{bucket}\t{outcome}\t{count}");
    }
    if let Ok(out) = std::env::var("CENSUS_OUT") {
        let mut s = String::new();
        for (rule, bucket, outcome, fixture, side, row, line) in &census.examples {
            s.push_str(&format!(
                "{rule}\t{bucket}\t{outcome}\t{fixture}\t{}{row}\t{line}\n",
                if *side == 0 { "b" } else { "a" }
            ));
        }
        fs::write(out, s)?;
    }
    Ok(())
}

#[test]
#[ignore]
fn census_debug_invariants() -> Result<()> {
    let names = std::env::var("FIXTURES").unwrap_or_default();
    for name in names.split(',').filter(|s| !s.is_empty()) {
        let v = ground_truth_invariant_violations(name)?;
        eprintln!("{name}: {} violations", v.len());
        for x in v {
            eprintln!("  {x}");
        }
    }
    Ok(())
}
