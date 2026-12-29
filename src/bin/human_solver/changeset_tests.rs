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
//! The changeset session driven by keys, as a human drives it: [`Driver`] is the loop of
//! `changeset::run` and `run_case_session` without a terminal, drawing on a `TestBackend`.
//!
//! The `solve_*` functions at the end are the sessions that solved four handmade changesets,
//! kept as the record of how their truth was made: a test replays each on a scratch copy and
//! holds the result to the committed file, and the ignored `solve_the_handmade_changesets_in_place`
//! (`cargo test --all-features --bin human_solver solve_the_handmade -- --ignored`) writes the
//! truths and stubs into the repository again.

use super::*;
use crate::CaseOrigin;
use crate::events::{compute_frame_state, session_key};
use crossterm::event::{KeyEvent, KeyModifiers};
use omnidiff::test::helper::human_changeset::{
    ChangesetKind, assert_solved_fixture, changeset_samples_root, fixture_violations,
};
use ratatui::backend::TestBackend;

struct Driver {
    app: App,
    codes: Option<(Arc<Code>, Arc<Code>)>,
    /// The case a board key left the changeset session for (`o`, `O`, `}`, `{`).
    left: Option<OpenTarget>,
    /// Holds the copy the session works on, when it is not the repository's own directory.
    _scratch: Option<tempfile::TempDir>,
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

impl Driver {
    fn over(session: Session, scratch: Option<tempfile::TempDir>) -> Self {
        let mut app = App::new(
            session.name.clone(),
            CaseOrigin::Diffs,
            usize::MAX,
            usize::MAX,
            HumanMapping::default(),
        );
        app.changeset = Some(Box::new(session));
        Driver {
            app,
            codes: None,
            left: None,
            _scratch: scratch,
        }
    }

    /// A copy of the handmade changeset `name` in a scratch directory, as a sample
    /// (`samples/changesets/<name>`) or as a corpus changeset (`changesets/handmade/<name>`), with
    /// its truth removed unless `keep_truth`. Stubs and promotions land in the scratch directory.
    fn scratch(name: &str, keep_truth: bool, as_sample: bool) -> Self {
        let scratch = tempfile::tempdir().unwrap();
        let corpus = scratch.path().join("changesets");
        let dir = if as_sample {
            scratch.path().join("samples").join("changesets").join(name)
        } else {
            corpus.join("handmade").join(name)
        };
        copy_dir(&changeset_dir(name).unwrap(), &dir);
        if !keep_truth {
            let _ = fs::remove_file(dir.join(TRUTH_FILE_NAME));
        }
        let mut session = Session::open(&dir, as_sample).unwrap();
        session.corpus_root = corpus;
        session.fixtures_root = scratch.path().join("fixtures");
        Driver::over(session, Some(scratch))
    }

    fn session(&self) -> &Session {
        self.app.changeset.as_ref().unwrap()
    }

    fn open_pair(&mut self, mut request: PairRequest) {
        loop {
            match enter_pair(&mut self.app, &request) {
                Ok(codes) => self.codes = Some(codes),
                Err(error) => {
                    leave_pair(&mut self.app);
                    self.app.changeset.as_mut().unwrap().status =
                        format!("Cannot open the pair: {error:#}");
                    self.codes = None;
                    return;
                }
            }
            let mut next = None;
            while let Some(code) = take_queued_key(&mut self.app) {
                next = self.pair_press(code);
                if self.codes.is_none() {
                    break;
                }
            }
            match next {
                Some(following) => request = following,
                None => return,
            }
        }
    }

    /// One key in the open pair view. Returns the pair to open next, if the key asked for one.
    fn pair_press(&mut self, code: KeyCode) -> Option<PairRequest> {
        let (before, after) = self.codes.clone().unwrap();
        let target = {
            let frame = compute_frame_state(&before, &after, &self.app).unwrap();
            let key = KeyEvent::new(code, KeyModifiers::NONE);
            session_key(&mut self.app, key, &frame, &before, &after)
                .unwrap()
                .0
        };
        let target = target?;
        leave_pair(&mut self.app);
        self.codes = None;
        match route(&mut self.app, SessionEnd::Open(target)) {
            Next::Board => None,
            Next::Pair(request) => Some(request),
        }
    }

    fn press(&mut self, code: KeyCode) {
        if self.codes.is_some() {
            if let Some(request) = self.pair_press(code) {
                self.open_pair(request);
            }
            return;
        }
        match board_key(&mut self.app, code) {
            BoardEnd::Open(request) => self.open_pair(request),
            BoardEnd::Leave(target) => self.left = Some(target),
            BoardEnd::Stay | BoardEnd::Quit => {}
        }
    }

    /// Each character as a key; `\n` is Enter, `\t` Tab, `\x1b` Esc and `\x08` Backspace.
    fn keys(&mut self, keys: &str) {
        for key in keys.chars() {
            self.press(match key {
                '\n' => KeyCode::Enter,
                '\t' => KeyCode::Tab,
                '\x1b' => KeyCode::Esc,
                '\x08' => KeyCode::Backspace,
                other => KeyCode::Char(other),
            });
        }
    }

    fn status(&self) -> String {
        if self.codes.is_some() {
            self.app.status.clone().unwrap_or_default()
        } else {
            self.session().status.clone()
        }
    }

    fn screen(&mut self, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        match self.codes.clone() {
            None => {
                terminal
                    .draw(|frame| draw_board(frame, &mut self.app))
                    .unwrap();
            }
            Some((before, after)) => {
                let frame_state = compute_frame_state(&before, &after, &self.app).unwrap();
                let name = self.app.display_name();
                terminal
                    .draw(|frame| {
                        crate::render::draw_ui(
                            frame,
                            &mut self.app,
                            &frame_state.before_flat,
                            &frame_state.after_flat,
                            &frame_state.caches,
                            frame_state.before_src,
                            frame_state.after_src,
                            frame_state.before_unmarked,
                            frame_state.after_unmarked,
                            frame_state.before_mismatches,
                            frame_state.after_mismatches,
                            &name,
                            frame_state.roots().is_none(),
                        )
                    })
                    .unwrap();
            }
        }
        let buffer = terminal.backend().buffer().clone();
        let mut text = String::new();
        for row in 0..height {
            for column in 0..width {
                text.push_str(buffer[(column, row)].symbol());
            }
            text.push('\n');
        }
        text
    }

    /// Saves from the board, then loads what is on disk and checks it.
    fn saved(&mut self) -> (HumanChangeset, Vec<ChangesetViolation>) {
        assert!(self.codes.is_none(), "save from the board");
        self.keys("s");
        let session = self.session();
        let loaded = HumanChangeset::load(&session.dir, &session.trees)
            .unwrap()
            .expect("s writes the truth");
        let violations = validate(&loaded, &session.trees);
        (loaded, violations)
    }
}

/// The match entries between `before` and `after`, as a set.
fn entries_between(truth: &HumanChangeset, before: &str, after: &str) -> BTreeSet<String> {
    truth
        .entries
        .iter()
        .filter_map(|entry| {
            let (b, a) = (entry.before.as_ref()?, entry.after.as_ref()?);
            (b.file == before && a.file == after)
                .then(|| format!("{:?} {:?} {:?}", entry.operation, b.path, a.path))
        })
        .collect()
}

fn repository_truth(name: &str) -> (HumanChangeset, String) {
    let changeset = Changeset::load_by_name(name).unwrap();
    let json = fs::read_to_string(changeset.dir.join(TRUTH_FILE_NAME)).unwrap();
    (changeset.truth.unwrap(), json)
}

const BACKSPACES: &str = "\x08\x08\x08\x08\x08\x08\x08\x08\x08\x08\x08\x08\x08\x08\x08\x08";

// ─── The board ──────────────────────────────────────────────────────────────────────────────

#[test]
fn a_sample_without_a_truth_opens_unsolved_with_dim_proposals_that_are_not_saved() {
    let mut driver = Driver::scratch("python-function-moved-and-renamed", false, true);
    assert!(driver.session().truth.files.is_empty());
    assert_eq!(driver.session().proposals.len(), 2);
    let screen = driver.screen(200, 12);
    assert!(screen.contains("[changeset sample]"), "{screen}");
    assert!(screen.contains("? same (proposed)"), "{screen}");
    assert!(screen.contains("Python"), "{screen}");
    assert!(screen.contains("11 lines"), "{screen}");
    assert!(screen.contains("95 unmarked"), "{screen}");

    // Saving writes what is confirmed, which is nothing: a proposal is not truth.
    let (truth, violations) = driver.saved();
    assert!(truth.files.is_empty() && truth.entries.is_empty());
    assert!(violations.is_empty());
    assert!(driver.session().is_sample);
    assert!(
        driver.status().contains("not confirmed"),
        "{}",
        driver.status()
    );
    assert!(
        driver.status().contains("still a sample"),
        "{}",
        driver.status()
    );
}

#[test]
fn proposals_are_confirmed_changed_or_rejected() {
    let mut driver = Driver::scratch("typescript-file-renamed-unedited", false, false);
    // git's rename hint is proposed, dim; `c` confirms the focused file's.
    let screen = driver.screen(200, 8);
    assert!(
        screen.contains("? renamed -> src/format.ts (proposed)"),
        "{screen}"
    );
    driver.keys("c");
    assert_eq!(driver.session().truth.files.len(), 1);
    assert_eq!(
        driver.session().truth.files[0].relation,
        FileRelationKind::Renamed
    );
    assert_eq!(driver.session().proposals.len(), 1);
    // `u` rejects the other proposal; `p` pairs the files by hand, `same` because the paths agree.
    driver.keys("ju");
    assert!(driver.session().proposals.is_empty());
    driver.keys("\tjp");
    let listing = &driver.session().truth.files[1];
    assert_eq!(listing.relation, FileRelationKind::Same);
    assert_eq!(listing.before.as_deref(), Some("src/listing.ts"));
    // A file takes one counterpart through `p`.
    driver.keys("kp");
    assert!(
        driver.status().contains("already has a relation"),
        "{}",
        driver.status()
    );
    // `x` toggles `solved` on the relation between the two cursors.
    driver.keys("jx");
    assert!(driver.session().truth.files[1].solved);
    assert!(driver.screen(200, 12).contains("[x] same"));
    driver.keys("x");
    assert!(!driver.session().truth.files[1].solved);
    // `f` puts the other cursor on the counterpart.
    driver.keys("\tgf");
    assert_eq!(
        driver.session().selected(AFTER).as_deref(),
        Some("src/format.ts")
    );
}

#[test]
fn split_and_merged_are_marked_one_counterpart_at_a_time() {
    let mut driver = Driver::scratch("python-file-split", false, false);
    driver.keys("S");
    assert!(
        driver.status().contains("press the key again"),
        "{}",
        driver.status()
    );
    driver.keys("\tjS");
    let kinds = |driver: &Driver| -> Vec<(FileRelationKind, String)> {
        driver
            .session()
            .truth
            .files
            .iter()
            .map(|relation| (relation.relation, relation.after.clone().unwrap()))
            .collect()
    };
    assert_eq!(
        kinds(&driver),
        [
            (FileRelationKind::Split, "inventory.py".to_string()),
            (FileRelationKind::Split, "rendering.py".to_string())
        ]
    );
    assert!(
        driver.session().proposals.is_empty(),
        "S replaces the proposals"
    );
    driver.keys("V");
    assert!(driver.status().contains("validates"), "{}", driver.status());
    // Unpairing one counterpart leaves a plain pair.
    driver.keys("u");
    assert_eq!(
        kinds(&driver),
        [(FileRelationKind::Same, "inventory.py".to_string())]
    );
    // `a` marks the other file added.
    driver.keys("a");
    assert_eq!(
        driver.session().truth.files[1].relation,
        FileRelationKind::Added
    );

    let mut driver = Driver::scratch("go-files-merged", false, false);
    driver.keys("MjM");
    let merged: Vec<_> = driver
        .session()
        .truth
        .files
        .iter()
        .map(|relation| (relation.relation, relation.before.clone().unwrap()))
        .collect();
    assert_eq!(
        merged,
        [
            (FileRelationKind::Merged, "cache/get.go".to_string()),
            (FileRelationKind::Merged, "cache/put.go".to_string())
        ]
    );
    let (_, violations) = driver.saved();
    assert!(violations.is_empty(), "{violations:?}");
    // `d` on a related file is refused; unpaired first, it is marked removed.
    driver.keys("d");
    assert!(
        driver.status().contains("already has a relation"),
        "{}",
        driver.status()
    );
    driver.keys("\tud");
    assert!(
        driver
            .session()
            .truth
            .files
            .iter()
            .any(|relation| relation.relation == FileRelationKind::Removed)
    );
}

#[test]
fn a_pair_without_trees_takes_a_verdict() {
    let mut driver = Driver::scratch("python-asset-moved-with-code-change", false, false);
    // Unconfirmed, a pair has nothing to hang a verdict on.
    driver.keys("j\tj\n");
    assert!(
        driver.status().contains("pair them first"),
        "{}",
        driver.status()
    );
    driver.keys("C\n");
    assert!(matches!(
        driver.session().overlay,
        Some(Overlay::Verdict { .. })
    ));
    let screen = driver.screen(160, 30);
    assert!(
        screen.contains("site/img/logo.png -> site/static/logo.png"),
        "{screen}"
    );
    driver.keys("0x");
    let relation = &driver.session().truth.files[1];
    assert_eq!(
        relation.verdict,
        Some(Judgement::Verdict(Verdict::new(Level::ALL[0])))
    );
    assert!(relation.solved);
    let (_, violations) = driver.saved();
    assert!(violations.is_empty(), "{violations:?}");
    // Two files with trees take no verdict.
    driver.keys("k\tke");
    assert!(
        driver.status().contains("both files have trees"),
        "{}",
        driver.status()
    );
}

/// Two whole folders: thirty-odd files a side, nearly all untouched, and no VCS to hint at
/// anything - `source.json` is of kind `folders`, with a root and no `vcs_hints` key.
fn folders_fixture() -> Driver {
    let scratch = tempfile::tempdir().unwrap();
    let dir = scratch.path().join("samples/changesets/folders-example");
    let write = |side: &str, path: &str, bytes: &[u8]| {
        let file = dir.join(side).join(format!("{path}.test"));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    };
    let mut files = Vec::new();
    let mut both = |path: String, before: &[u8], after: &[u8]| {
        write("before", &path, before);
        write("after", &path, after);
        let untouched = if before == after {
            ", \"untouched\": true"
        } else {
            ""
        };
        files.push((
            path.clone(),
            format!("{{\"before\": \"{path}\", \"after\": \"{path}\"{untouched}}}"),
        ));
    };
    for index in 0..28 {
        let code = format!("pub fn f{index:02}() -> u32 {{\n    {index}\n}}\n");
        both(
            format!("src/m{index:02}.rs"),
            code.as_bytes(),
            code.as_bytes(),
        );
    }
    both(
        "assets/logo.bin".to_string(),
        &[0xff, 0xfe, 0, 1],
        &[0xff, 0xfe, 0, 1],
    );
    both(
        "src/edited.rs".to_string(),
        b"pub fn edited() -> u32 {\n    1\n}\n",
        b"pub fn edited() -> u32 {\n    2\n}\n",
    );
    let util = b"pub fn util(value: u32) -> u32 {\n    value + 1\n}\n";
    write("before", "src/old/util.rs", util);
    write("after", "src/new/util.rs", util);
    for (side, path) in [("before", "src/old/util.rs"), ("after", "src/new/util.rs")] {
        files.push((path.to_string(), format!("{{\"{side}\": \"{path}\"}}")));
    }
    // `files` is in path order.
    files.sort();
    let files: Vec<String> = files.into_iter().map(|(_, record)| record).collect();
    fs::write(
        dir.join(SOURCE_FILE_NAME),
        format!(
            "{{\"kind\": \"folders\", \"root\": \"project\", \"signals\": \
             [\"rename-unedited\"], \"dataset\": \"handmade\", \"status\": \"SAMPLED\", \
             \"files\": [{}]}}\n",
            files.join(", ")
        ),
    )
    .unwrap();
    fs::write(dir.join("README.md"), "# Two folders\n\nSynthetic.\n").unwrap();
    let mut session = Session::open(&dir, true).unwrap();
    session.corpus_root = scratch.path().join("changesets");
    session.fixtures_root = scratch.path().join("fixtures");
    Driver::over(session, Some(scratch))
}

#[test]
fn a_folder_fixture_without_hints_collapses_filters_and_confirms_its_untouched_files_at_once() {
    let mut driver = folders_fixture();
    // No hints at all: proposals come from equal paths and from the same bytes at another path.
    assert!(driver.session().source.vcs_hints.is_none());
    assert!(driver.session().truth.files.is_empty());
    let proposals = &driver.session().proposals;
    assert_eq!(proposals.len(), 31);
    assert!(proposals.iter().any(|relation| {
        relation.relation == FileRelationKind::Renamed
            && relation.before.as_deref() == Some("src/old/util.rs")
            && relation.after.as_deref() == Some("src/new/util.rs")
    }));

    // The 29 files nobody touched are one line, and the two that matter are the list.
    assert!(driver.session().collapsed);
    assert_eq!(
        driver.session().visible(BEFORE),
        ["src/edited.rs", "src/old/util.rs"]
    );
    assert_eq!(
        driver.session().visible(AFTER),
        ["src/edited.rs", "src/new/util.rs"]
    );
    let screen = driver.screen(220, 16);
    assert!(screen.contains("Before — 2 of 31 file(s)"), "{screen}");
    assert!(
        screen.contains("29 file(s) byte-identical at the same path are hidden"),
        "{screen}"
    );
    assert!(!screen.contains("src/m00.rs"), "{screen}");
    assert!(
        screen.contains("? renamed -> src/new/util.rs (proposed)"),
        "{screen}"
    );

    // `z` shows them, keeping the cursor on its file; a long list scrolls with the cursor.
    driver.keys("jz");
    assert_eq!(driver.session().visible(BEFORE).len(), 31);
    assert_eq!(
        driver.session().selected(BEFORE).as_deref(),
        Some("src/old/util.rs")
    );
    let screen = driver.screen(220, 16);
    assert!(screen.contains("> src/old/util.rs"), "{screen}");
    assert!(screen.contains("Before — 31 of 31 file(s)"), "{screen}");
    driver.keys("g");
    assert!(driver.screen(220, 16).contains("> assets/logo.bin"));

    // `/` filters both lists as it is typed; Esc clears it.
    driver.keys("/m1");
    assert_eq!(driver.session().visible(BEFORE).len(), 10);
    assert_eq!(driver.session().visible(AFTER).len(), 10);
    assert!(
        driver
            .screen(220, 16)
            .contains("10 of 31 file(s) containing 'm1'")
    );
    driver.keys("\x08\x083.rs\n");
    assert_eq!(
        driver.session().visible(AFTER),
        ["src/m03.rs", "src/m13.rs", "src/m23.rs"]
    );
    assert_eq!(
        driver.session().selected(BEFORE).as_deref(),
        Some("src/m03.rs")
    );
    driver.keys("/\x1bz");
    assert_eq!(driver.session().visible(BEFORE).len(), 2);

    // `I`: all 29 at once, `same` and solved, each tree matched to itself - and valid as saved.
    driver.keys("I");
    assert!(
        driver
            .status()
            .starts_with("Confirmed 29 byte-identical file(s)"),
        "{}",
        driver.status()
    );
    let session = driver.session();
    assert_eq!(session.truth.files.len(), 29);
    assert!(
        session
            .truth
            .files
            .iter()
            .all(|relation| { relation.solved && relation.relation == FileRelationKind::Same })
    );
    assert_eq!(
        session.proposals.len(),
        2,
        "the edited and the renamed file are still proposals"
    );
    assert_eq!(
        entries_between(&session.truth, "src/m07.rs", "src/m07.rs").len(),
        15
    );
    let (_, violations) = driver.saved();
    assert_eq!(violations, []);
    driver.keys("I");
    assert!(
        driver.status().contains("no byte-identical file"),
        "{}",
        driver.status()
    );

    // The two files that changed are solved as in any changeset, and the sample is promoted
    // as the folders it is: still without hints, and fit for the corpus's own checks.
    driver.keys("C\nSbxj\tj\nSbx");
    let (truth, violations) = driver.saved();
    assert_eq!(violations, [], "{}", driver.status());
    assert!(truth.is_solved(&driver.session().trees));
    assert!(driver.status().contains("promoted"), "{}", driver.status());
    // What the fixture's stub asserts holds of it where it now is.
    assert_solved_fixture(&driver.session().dir).unwrap();
    let source = fs::read_to_string(driver.session().dir.join(SOURCE_FILE_NAME)).unwrap();
    assert!(!source.contains("vcs_hints"), "{source}");
    let source = ChangesetSource::load(&driver.session().dir).unwrap();
    assert_eq!(source.kind, ChangesetKind::Folders);
    assert_eq!(source.root.as_deref(), Some("project"));
    assert_eq!(source.status, "PROMOTED");
    assert_eq!(
        source_violations(&source, &driver.session().trees),
        Vec::<String>::new()
    );
}

/// Both levels at once: the board says the file moved, and its pair view shows what stayed in
/// it beside what is matched in another file.
#[test]
fn a_renamed_file_shows_its_relation_on_the_board_and_both_kinds_of_match_in_its_pair() {
    let mut driver = Driver::scratch("typescript-directory-renamed", false, false);
    driver.keys("Cj\tj");
    let screen = driver.screen(200, 12);
    assert!(screen.contains("> lib/index.ts"), "{screen}");
    assert!(screen.contains("[ ] renamed -> math/index.ts"), "{screen}");
    assert!(screen.contains("[ ] renamed <- lib/index.ts"), "{screen}");

    // A renamed pair opens as any pair does, and seeds: it is one file.
    driver.keys("\nS");
    assert!(
        driver
            .app
            .display_name()
            .contains("before lib/index.ts -> after math/index.ts (renamed)"),
        "{}",
        driver.app.display_name()
    );
    assert!(driver.status().starts_with("Seeded"), "{}", driver.status());
    // One of its nodes also gets a partner in another file: `"./clamp"` in math/lerp.ts.
    driver.keys("/./clamp\nhbj\n/\nh\t/\nh+");
    assert!(driver.status().starts_with("Added"), "{}", driver.status());
    driver.keys("bk\n");
    let screen = driver.screen(200, 40);
    assert!(screen.contains("(renamed)"), "{screen}");
    assert!(
        screen.contains("M export_statement"),
        "within the file: {screen}"
    );
    assert!(
        screen.contains("+> math/lerp.ts:1"),
        "and across files: {screen}"
    );
    assert!(
        screen.contains("9 unmarked"),
        "the new export is still to decide: {screen}"
    );
}

// ─── The pickers ────────────────────────────────────────────────────────────────────────────

/// One key to the `o` or `O` picker open on a code session's app, as `handle_modal_key` routes it.
fn picker_press(app: &mut App, code: KeyCode) -> Option<OpenTarget> {
    match app.modal.take()? {
        Modal::OpenDiffPicker {
            options,
            selected,
            view,
            name_input,
        } => handle_open_diff_picker(app, code, options, selected, view, name_input),
        Modal::OpenSamplePicker {
            rows,
            selected,
            view,
            name_input,
        } => handle_open_sample_picker(app, code, rows, selected, view, name_input),
        Modal::ChooseFilterValue {
            picker,
            choices,
            selected,
        } => {
            handle_choose_filter_value(app, code, *picker, choices, selected);
            None
        }
        other => {
            app.modal = Some(other);
            None
        }
    }
}

fn picker_screen(app: &App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| draw_pickers(frame, frame.area(), app))
        .unwrap();
    let buffer = terminal.backend().buffer().clone();
    let mut text = String::new();
    for row in 0..height {
        for column in 0..width {
            text.push_str(buffer[(column, row)].symbol());
        }
        text.push('\n');
    }
    text
}

fn code_session_app() -> App {
    App::new(
        "some-code-case".to_string(),
        CaseOrigin::Diffs,
        usize::MAX,
        usize::MAX,
        HumanMapping::default(),
    )
}

#[test]
fn o_in_a_code_session_lists_the_corpus_changesets_and_opens_one() {
    let mut app = code_session_app();
    open_diff_picker(&mut app, "some-code-case");
    let Some(Modal::OpenDiffPicker { options, .. }) = &app.modal else {
        panic!("o opens the picker: {:?}", app.status);
    };
    // Changesets are rows among the code cases and content fixtures, under their own dataset.
    assert!(options.contains(&("rust-function-moved-intact".to_string(), "cs/handmade")));
    assert!(options.iter().any(|(_, dataset)| *dataset == "handmade"));

    // Dataset's `f` popup offers the changeset datasets by the same names; picked, only they show.
    for key in [KeyCode::Char('l'), KeyCode::Char('f')] {
        picker_press(&mut app, key);
    }
    let Some(Modal::ChooseFilterValue { choices, .. }) = &app.modal else {
        panic!("f on Dataset opens the value popup");
    };
    let wanted = choices
        .iter()
        .position(|choice| choice.value.as_deref() == Some("cs/handmade"))
        .expect("the popup lists the changeset dataset");
    let at = choices
        .iter()
        .position(|choice| choice.value.is_none())
        .unwrap_or(0);
    for _ in at..wanted {
        picker_press(&mut app, KeyCode::Char('j'));
    }
    picker_press(&mut app, KeyCode::Enter);
    let screen = picker_screen(&app, 170, 30);
    println!("{screen}");
    assert!(screen.contains("cs/handmade"), "{screen}");
    // Solved ones say so; one nobody started is unsolved; Size is the file count.
    let row = |name: &str| -> String {
        screen
            .lines()
            .find(|line| line.contains(name))
            .unwrap_or_else(|| panic!("no row for {name}: {screen}"))
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let solved = row("rust-function-moved-intact");
    assert!(
        solved.contains("✓") && solved.ends_with("2f solved │"),
        "{solved}"
    );
    let unsolved = row("go-files-merged");
    assert!(
        unsolved.contains("•") && unsolved.ends_with("3f unsolved │"),
        "{unsolved}"
    );

    // Enter on a row opens the changeset session on it.
    picker_press(&mut app, KeyCode::Char('g'));
    let visible = {
        let Some(Modal::OpenDiffPicker { options, view, .. }) = &app.modal else {
            panic!("the picker is still open");
        };
        crate::visible_diff_options(options, view, DiffPickerData::from_app(&app))
    };
    assert_eq!(
        visible.len(),
        13,
        "the handmade changesets, and nothing else: {visible:?}"
    );
    let target = picker_press(&mut app, KeyCode::Enter).expect("Enter picks the row");
    assert_eq!(target.name(), visible[0]);
    let (dir, is_sample) = opened_by(&SessionEnd::Open(target)).expect("it is a changeset");
    assert!(!is_sample);
    let session = Session::open(&dir, is_sample).unwrap();
    assert_eq!(session.name, visible[0]);
    // A code case of the same listing is not a changeset.
    assert!(
        opened_by(&SessionEnd::Open(OpenTarget::Diffs(
            "rust-add-if".to_string()
        )))
        .is_none()
    );
}

/// A pilot-shaped sample in a scratch `samples/changesets/`, listed in a scratch changesets.csv.
fn pilot_sample(status: &str) -> (Driver, PathBuf) {
    let mut driver = Driver::scratch("python-function-moved-and-renamed", false, true);
    let csv = driver.session().corpus_root.with_extension("csv");
    let name = driver.session().name.clone();
    fs::write(
        &csv,
        format!(
            "name,kind,repository,commit,parent,root,signals,untouched_paths,files,changed_lines,\
             main_language,bucket,dataset,status,comment\n\
             other-sample,commit,repo,c,p,,copy,,3,40,Go,2-3,changeset-pilot,SAMPLED,\n\
             {name},commit,repo,c0ffee,dad,,block move;moved and edited,,2,17,Python,2-3,\
             changeset-pilot,{status},\n"
        ),
    )
    .unwrap();
    driver.app.changeset.as_mut().unwrap().source.status = status.to_string();
    (driver, csv)
}

#[test]
fn capital_o_lists_changeset_samples_from_changesets_csv_and_opens_one() {
    let (mut driver, csv) = pilot_sample("SAMPLED");
    let samples = driver.session().dir.parent().unwrap().to_path_buf();
    let name = driver.session().name.clone();
    let rows = crate::changeset_sample_rows(&samples, &csv);
    assert_eq!(
        rows.len(),
        1,
        "a row for each sample directory, joined to the list by name"
    );
    assert_eq!(rows[0].language, "Python");
    assert_eq!(rows[0].bucket.as_deref(), Some("2-3"));
    assert_eq!(rows[0].size, 17);
    assert_eq!(rows[0].detail, "commit: block move, moved and edited");
    assert_eq!(rows[0].status.label(), "sampled");

    let mut app = code_session_app();
    app.modal = Some(crate::open_sample_picker_modal(
        rows,
        "",
        Default::default(),
    ));
    let screen = picker_screen(&app, 150, 12);
    println!("{screen}");
    assert!(
        screen.contains("(commit: block move, moved and edited)"),
        "{screen}"
    );
    // The Name filter reads the signals too.
    picker_press(&mut app, KeyCode::Char('f'));
    for typed in "moved and".chars() {
        picker_press(&mut app, KeyCode::Char(typed));
    }
    picker_press(&mut app, KeyCode::Enter);
    let target = picker_press(&mut app, KeyCode::Enter).expect("the row survives the filter");
    assert!(matches!(&target, OpenTarget::Sample(picked) if *picked == name));

    // Opened, it is unsolved; saved half way and opened again, it has what was saved.
    assert!(driver.session().truth.files.is_empty());
    driver.keys("cs");
    let reopened = Session::open(&driver.session().dir, true).unwrap();
    assert_eq!(reopened.truth.files.len(), 1);
    assert_eq!(reopened.proposals.len(), 1);
}

#[test]
fn capital_r_on_the_board_rejects_a_sample_with_a_reason() {
    let (mut driver, csv) = pilot_sample("SAMPLED");
    let samples = driver.session().dir.parent().unwrap().to_path_buf();
    driver.keys("R\n");
    assert!(
        driver.status().contains("needs a reason"),
        "{}",
        driver.status()
    );
    // Typed text is the reason, not keys: `q` and `s` do nothing here.
    driver.keys("Rgenerated qs\n");
    assert!(
        driver.status().starts_with("Rejected"),
        "{}",
        driver.status()
    );
    let listed = fs::read_to_string(&csv).unwrap();
    assert!(
        listed.contains(",changeset-pilot,REJECTED,generated qs\n"),
        "{listed}"
    );
    assert!(
        listed
            .contains("other-sample,commit,repo,c,p,,copy,,3,40,Go,2-3,changeset-pilot,SAMPLED,\n")
    );
    let source = ChangesetSource::load(&driver.session().dir).unwrap();
    assert_eq!(source.status, "REJECTED");
    // The `O` picker still lists it, as it lists rejected single-file samples, and says so.
    let rows = crate::changeset_sample_rows(&samples, &csv);
    assert_eq!(rows[0].status.label(), "REJECTED");
    // A corpus changeset is not a sample to reject.
    let mut driver = Driver::scratch("go-files-merged", false, false);
    driver.keys("R");
    assert!(
        driver.status().contains("only a sample"),
        "{}",
        driver.status()
    );
}

#[test]
fn the_board_opens_the_pickers_and_steps_to_the_next_case() {
    let mut driver = Driver::scratch("go-files-merged", false, false);
    // `o`: the code session's picker, over the board, on this changeset's row.
    driver.keys("o");
    let Some(Modal::OpenDiffPicker {
        options,
        selected,
        view,
        ..
    }) = &driver.app.modal
    else {
        panic!("o opens the picker on the board: {}", driver.status());
    };
    let visible = crate::visible_diff_options(options, view, DiffPickerData::from_app(&driver.app));
    assert_eq!(visible[*selected], "go-files-merged");
    assert!(driver.screen(160, 30).contains("Open diff"));
    // Its keys are the picker's while it is up: `s` sorts, it does not save the changeset.
    driver.keys("s\x1b");
    assert!(driver.app.modal.is_none() && driver.left.is_none());
    assert!(!driver.session().dir.join(TRUTH_FILE_NAME).exists());
    driver.keys("O\x1b");
    assert!(driver.app.modal.is_none());

    // `}` and `{`: the neighbours in the `o` listing, here narrowed to the changesets.
    driver.app.diff_view.filters.dataset = Some("cs/handmade");
    driver.keys("}");
    assert!(
        matches!(&driver.left, Some(OpenTarget::Diffs(name)) if name == "go-function-moved-and-edited"),
        "{:?}",
        driver.left
    );
    driver.left = None;
    driver.keys("{");
    assert!(
        matches!(&driver.left, Some(OpenTarget::Diffs(name)) if name == "typescript-files-swapped"),
        "wrapping to the last: {:?}",
        driver.left
    );

    // Unsaved work is asked about first, as in the code session: cancel, discard, or save.
    driver.left = None;
    driver.keys("M}");
    assert!(driver.left.is_none());
    assert!(matches!(
        driver.app.modal,
        Some(Modal::ConfirmDiscardUnsaved { .. })
    ));
    assert!(
        driver
            .screen(160, 30)
            .contains("Save before opening 'go-function-moved-and-edited'?")
    );
    driver.keys("\x1b");
    assert!(driver.left.is_none() && driver.app.modal.is_none());
    driver.keys("}s");
    assert!(driver.left.is_some());
    assert!(
        driver.session().dir.join(TRUTH_FILE_NAME).is_file(),
        "s saved before leaving"
    );
    // The code case underneath was never the one being asked about.
    assert!(!driver.app.dirty);
}

// ─── The pair view ──────────────────────────────────────────────────────────────────────────

/// The spec's whole path, by hand: pair the files on the board, seed the two files' own pairs,
/// pin the function that left, match it across files with `Y`, paint, save, and load it back.
#[test]
fn a_function_is_pinned_matched_across_files_painted_saved_and_loaded_back() {
    let mut driver = Driver::scratch("python-function-moved-and-renamed", false, false);
    // codec.py with itself first: its own nodes from the engine, the new function left undecided.
    driver.keys("p\nSbj\tjp");
    assert_eq!(driver.session().truth.files.len(), 2);
    assert!(driver.session().proposals.is_empty());

    // handlers.py with itself: the engine's matches, then the function is pinned.
    driver.keys("\n");
    assert!(driver.status().contains("S seeds"), "{}", driver.status());
    assert!(
        driver
            .app
            .display_name()
            .contains("before app/handlers.py -> after app/handlers.py (same)"),
        "{}",
        driver.app.display_name()
    );
    driver.keys("S/parse_body\nhy");
    assert!(
        driver
            .status()
            .starts_with("Pinned before function_definition"),
        "{}",
        driver.status()
    );
    driver.keys("g]D\t]I");
    // Any before file beside any after file: handlers.py beside codec.py, which no relation pairs.
    driver.keys("bk\n");
    assert!(driver.app.display_name().contains("(no relation)"));
    assert!(
        driver
            .app
            .display_name()
            .contains("[pinned: before function_definition")
    );
    driver.keys("S");
    assert!(
        driver.status().contains("same or renamed pair only"),
        "{}",
        driver.status()
    );
    driver.keys(&format!("\t/{BACKSPACES}decode_body\nhY"));
    assert!(
        driver.status().starts_with("Matched 31 node pair(s)"),
        "{}",
        driver.status()
    );
    let cross = entries_between(&driver.session().truth, "app/handlers.py", "app/codec.py");
    assert_eq!(cross.len(), 31);

    // Painted between the two files: the name is an update by word, the rest moves.
    driver.keys("t:4\nvlll\t:8\nvlllm");
    driver.keys("lvlllll\tlvllllm");
    driver.keys("lv$\tlv$m");
    driver.keys("j^v$\tj^v$m\x1bb");
    // From inside handlers.py the function reads as gone, and is drawn as matched elsewhere.
    driver.keys("j\n");
    let screen = driver.screen(200, 30);
    assert!(
        screen.contains("~ function_definition  ~> app/codec.py:8"),
        "{screen}"
    );
    driver.keys("t:1\nv$d\t:1\nv$i");
    driver.keys("\t:9\n^wwuvllll\t:5\n^wwvlllllm\x1bb");
    driver.keys("xk\tkx");

    let (loaded, violations) = driver.saved();
    assert_eq!(violations, [], "{}", driver.status());
    let session = driver.session();
    assert!(loaded.is_solved(&session.trees));
    let on_disk = fs::read_to_string(session.dir.join(TRUTH_FILE_NAME)).unwrap();
    assert_eq!(
        on_disk,
        loaded.to_json(&session.trees).unwrap(),
        "saving is a fixed point"
    );
    assert_eq!(
        on_disk,
        session.truth.to_json(&session.trees).unwrap(),
        "what was saved is what is in memory"
    );
    let painted = &loaded.text_mappings[0];
    assert_eq!(painted.name, "Minimal");
    let between_files = painted
        .entries
        .iter()
        .filter(|entry| {
            entry
                .before
                .iter()
                .any(|span| span.file == "app/handlers.py")
                && entry.after.iter().any(|span| span.file == "app/codec.py")
        })
        .count();
    assert_eq!(between_files, 4);
    // Solved, so the stub is written beside the others (here: in the scratch directory).
    let stub = fs::read_to_string(session.stub_path()).unwrap();
    assert!(stub.contains("assert_solved_ground_truth(\"python-function-moved-and-renamed\")"));
    let mods = fs::read_to_string(session.fixtures_root.join("changesets.rs")).unwrap();
    assert!(
        mods.contains("mod python_function_moved_and_renamed;"),
        "{mods}"
    );

    // Unsolved again, the stub goes: only a solved changeset has one.
    driver.keys("xs");
    assert!(
        driver.status().contains("stub removed"),
        "{}",
        driver.status()
    );
    assert!(!driver.session().stub_path().exists());
}

#[test]
fn a_node_matched_in_another_file_gains_a_partner_only_through_plus() {
    let mut driver = Driver::scratch("rust-function-copied", false, false);
    // units.rs is untouched: its two sides match whole.
    driver.keys("Cj\tj\nMb");
    // Beside report.rs, `round_to` in units.rs is matched elsewhere, not unmatched.
    driver.keys("k\n/round_to\nh\t/\nh");
    let original = ["function_item:1".to_string()];
    let partners = |driver: &Driver| {
        driver
            .session()
            .partners_of(BEFORE, "src/units.rs", &original)
            .iter()
            .map(Partner::place)
            .collect::<Vec<_>>()
    };
    let screen = driver.screen(200, 30);
    assert!(
        screen.contains("~ function_item  ~> src/units.rs:1"),
        "{screen}"
    );
    assert_eq!(partners(&driver), ["src/units.rs:1"]);

    // `m`, the key that replaces a node's partner, changes nothing here; nor does a delete.
    for key in ["m", "M", "\td\t", "\tD\t"] {
        driver.keys(key);
        assert!(
            driver.status().contains("partner") || driver.status().contains("matched in another"),
            "{key}: {}",
            driver.status()
        );
        assert_eq!(partners(&driver), ["src/units.rs:1"], "after {key}");
    }
    assert!(entries_between(&driver.session().truth, "src/units.rs", "src/report.rs").is_empty());

    // `+` adds the copy as a second partner: the entries the hand-written truth has.
    driver.keys("+");
    assert!(driver.status().starts_with("Added"), "{}", driver.status());
    assert!(
        driver.status().contains("2 partner(s)"),
        "{}",
        driver.status()
    );
    assert_eq!(partners(&driver), ["src/report.rs:6", "src/units.rs:1"]);
    let (written, _) = repository_truth("rust-function-copied");
    assert_eq!(
        entries_between(&driver.session().truth, "src/units.rs", "src/report.rs"),
        entries_between(&written, "src/units.rs", "src/report.rs")
    );
    // Here the copy is the pair's match, and the original's own file is the further partner.
    driver.keys("\t/\nh");
    let screen = driver.screen(200, 30);
    assert!(
        screen.contains("M function_item  +> src/units.rs:1"),
        "{screen}"
    );
    driver.keys("+");
    assert!(
        driver.status().contains("already matched"),
        "{}",
        driver.status()
    );

    // `-` lists the partners and removes the selected one, with its subtree's entries.
    driver.keys("-");
    assert!(
        matches!(driver.app.modal, Some(Modal::Partners { ref partners, .. }) if partners.len() == 2)
    );
    let screen = driver.screen(200, 30);
    assert!(screen.contains("after src/report.rs:6"), "{screen}");
    driver.keys("-");
    assert!(
        driver
            .status()
            .starts_with("Removed the partner at src/report.rs:6"),
        "{}",
        driver.status()
    );
    assert_eq!(partners(&driver), ["src/units.rs:1"]);
    assert!(entries_between(&driver.session().truth, "src/units.rs", "src/report.rs").is_empty());
    // Enter in the list opens the pair view on the partner's file.
    driver.keys("-\n");
    assert!(
        driver
            .app
            .display_name()
            .contains("before src/units.rs -> after src/units.rs")
    );
}

#[test]
fn seeding_takes_the_engines_matches_and_leaves_the_rest_undecided() {
    let mut driver = Driver::scratch("python-function-moved-and-renamed", false, false);
    driver.keys("Cj\tj\nS");
    assert!(
        driver
            .status()
            .starts_with("Seeded 60 entr(ies) and 1 painted range(s)"),
        "{}",
        driver.status()
    );
    // What a single-file diff calls deleted may have moved to another file: it stays undecided.
    assert!(
        driver
            .session()
            .truth
            .entries
            .iter()
            .all(|entry| is_match(entry.operation))
    );
    let screen = driver.screen(200, 30);
    assert!(screen.contains("35 unmarked"), "{screen}");
    // A seed is a draft for an empty pair, never laid over work; `U` takes it back.
    driver.keys("S");
    assert!(
        driver.status().contains("already has entries"),
        "{}",
        driver.status()
    );
    driver.press(KeyCode::Char('U'));
    assert!(
        driver.session().truth.entries.is_empty(),
        "{}",
        driver.status()
    );
}

#[test]
fn plus_fills_a_changed_subtree_as_capital_m_would() {
    let mut driver = Driver::scratch("python-function-moved-and-renamed", false, false);
    driver.keys(&format!("j\n/parse_body\nh\t/{BACKSPACES}decode_body\nh+"));
    assert!(
        driver
            .status()
            .starts_with("Added 31 entr(ies) as MatchButNotIdentical"),
        "{}",
        driver.status()
    );
    let cross = entries_between(&driver.session().truth, "app/handlers.py", "app/codec.py");
    assert!(
        cross.iter().any(|entry| entry.starts_with("Update")),
        "{cross:#?}"
    );
    // Different kinds are a question `m` asks; `+` does not guess.
    driver.keys("j+");
    assert!(
        driver.status().contains("the kinds differ"),
        "{}",
        driver.status()
    );
}

// ─── The leftover pool ──────────────────────────────────────────────────────────────────────

#[test]
fn the_pool_pairs_hash_twins_across_files_and_accepting_one_is_the_written_truth() {
    let mut driver = Driver::scratch("rust-function-moved-intact", false, false);
    driver.keys("C\nSbj\tj\nSbL");
    let Some(Overlay::Pool { rows, .. }) = &driver.session().overlay else {
        panic!("L opens the pool");
    };
    assert_eq!(rows.len(), 1, "{rows:#?}");
    let (before, after) = (
        rows[0].before.as_ref().unwrap(),
        rows[0].after.as_ref().unwrap(),
    );
    assert_eq!((before.file.as_str(), before.line), ("src/geometry.rs", 10));
    assert_eq!((after.file.as_str(), after.line), ("src/measure.rs", 7));
    assert_eq!(before.kind, "function_item");
    let screen = driver.screen(220, 20);
    assert!(
        screen.contains("= before src/geometry.rs:10 function_item"),
        "{screen}"
    );
    assert!(screen.contains("<=>  after src/measure.rs:7"), "{screen}");
    // A candidate is a suggestion: nothing is matched until `a`.
    assert!(
        entries_between(&driver.session().truth, "src/geometry.rs", "src/measure.rs").is_empty()
    );

    driver.keys("a");
    assert!(
        driver
            .status()
            .starts_with("Matched before src/geometry.rs:10"),
        "{}",
        driver.status()
    );
    let (written, _) = repository_truth("rust-function-moved-intact");
    let accepted = entries_between(&driver.session().truth, "src/geometry.rs", "src/measure.rs");
    assert!(!accepted.is_empty());
    assert_eq!(
        accepted,
        entries_between(&written, "src/geometry.rs", "src/measure.rs")
    );
    // With the seeds, that is the whole of the hand-written node truth.
    let all = |truth: &HumanChangeset| -> BTreeSet<String> {
        truth
            .entries
            .iter()
            .map(|entry| format!("{entry:?}"))
            .collect()
    };
    assert_eq!(all(&driver.session().truth), all(&written));
    assert!(
        matches!(&driver.session().overlay, Some(Overlay::Pool { rows, .. }) if rows.is_empty())
    );
}

#[test]
fn the_pool_lists_outermost_leftovers_by_size_and_opens_two_of_them_side_by_side() {
    let mut driver = Driver::scratch("python-function-moved-and-renamed", false, false);
    driver.keys("C\nSbj\tj\nSbL");
    let lines = |driver: &Driver| -> Vec<String> {
        let Some(Overlay::Pool { rows, .. }) = &driver.session().overlay else {
            panic!("the pool is open");
        };
        rows.iter().map(pool_line).collect()
    };
    let by_size = lines(&driver);
    assert_eq!(by_size.len(), 4, "{by_size:#?}");
    assert!(
        by_size[0].contains("before app/handlers.py:4 function_definition 2L/31n [?]"),
        "{by_size:#?}"
    );
    assert!(
        by_size[1].contains("after app/codec.py:8 function_definition 2L/31n [?]"),
        "{by_size:#?}"
    );
    // Renamed, so no twin: the two are not offered as a candidate.
    assert!(by_size.iter().all(|line| !line.starts_with('=')));
    driver.keys("s");
    let by_file = lines(&driver);
    assert!(
        by_file[0].contains("before app/handlers.py:1 import_statement"),
        "{by_file:#?}"
    );
    // A deleted subtree is still a leftover, and says so.
    driver.keys("\x1b\n]D");
    driver.keys("bL");
    assert!(
        lines(&driver)
            .iter()
            .any(|line| line.contains("import_statement 1L/4n [-]"))
    );

    // `y` pins one subtree; Enter on one of the other side opens the two files at the two nodes.
    driver.keys("yj\n");
    assert!(
        driver
            .app
            .display_name()
            .contains("before app/handlers.py -> after app/codec.py")
    );
    driver.keys("M");
    assert!(
        driver.status().starts_with("Matched 31 node pair(s)"),
        "{}",
        driver.status()
    );
}

// ─── Saving, promotion, reopening ───────────────────────────────────────────────────────────

#[test]
fn a_solved_changeset_reopens_with_its_state_and_saves_byte_for_byte() {
    for name in ["rust-function-moved-intact", "rust-function-copied"] {
        let mut driver = Driver::scratch(name, true, false);
        let screen = driver.screen(200, 10);
        assert!(screen.contains("[x] same"), "{screen}");
        assert!(screen.contains("all marked"), "{screen}");
        assert!(
            screen.contains("2 relation(s), 2 solved, 0 proposed"),
            "{screen}"
        );
        let (_, violations) = driver.saved();
        assert!(violations.is_empty());
        // The tool's writer is the format's: an untouched truth is written back as it was.
        let (_, written) = repository_truth(name);
        let saved = fs::read_to_string(driver.session().dir.join(TRUTH_FILE_NAME)).unwrap();
        assert_eq!(saved, written, "{name}");
        assert!(driver.status().contains("solved"), "{}", driver.status());
    }

    let mut driver = Driver::scratch("rust-function-moved-intact", true, false);
    driver.keys("\n");
    let screen = driver.screen(200, 100);
    assert!(screen.contains("0 unmarked"), "{screen}");
    assert!(
        screen.contains("~ function_item  ~> src/measure.rs:7"),
        "{screen}"
    );
    // Moving onto it names the partner on the status line.
    driver.keys("G");
    assert!(
        driver.status().contains("matched to src/measure.rs:9"),
        "{}",
        driver.status()
    );
    // Its painting belongs to the pair geometry.rs -> measure.rs: here it is drawn, not edited.
    driver.keys("t");
    assert!(
        driver
            .app
            .mapping
            .text_mappings
            .iter()
            .all(|named| named.mapping.entries.is_empty())
    );
    let foreign = driver.app.layer_paint[0].for_solution("Minimal").unwrap();
    assert_eq!(foreign[BEFORE].len(), 3);
    assert!(
        foreign[BEFORE]
            .iter()
            .all(|(_, verdict)| *verdict == HumanTextVerdict::Move)
    );
    // In its own pair the same ranges are the painting.
    driver.keys("\x1bb\tj\nt");
    assert_eq!(driver.app.mapping.text_mappings[0].mapping.entries.len(), 3);
    // Nothing was edited by looking.
    assert!(!driver.session().dirty);
}

#[test]
fn saving_a_finished_sample_promotes_it_with_its_stub() {
    let mut driver = Driver::scratch("rust-function-moved-intact", true, true);
    let sample = driver.session().dir.clone();
    // A sample with no README cannot enter the corpus; the truth is saved all the same.
    fs::rename(sample.join("README.md"), sample.join("README.kept")).unwrap();
    driver.keys("s");
    assert!(
        driver.status().contains("no README.md"),
        "{}",
        driver.status()
    );
    assert!(sample.join(TRUTH_FILE_NAME).is_file());
    fs::rename(sample.join("README.kept"), sample.join("README.md")).unwrap();

    driver.keys("s");
    assert!(
        driver.status().contains("promoted to changesets/handmade"),
        "{}",
        driver.status()
    );
    let session = driver.session();
    assert!(!session.is_sample && !sample.exists());
    assert_eq!(
        session.dir,
        session.corpus_root.join("handmade").join(&session.name)
    );
    assert_solved_fixture(&session.dir).unwrap();
    for kept in [
        "README.md",
        SOURCE_FILE_NAME,
        TRUTH_FILE_NAME,
        "before/src/geometry.rs.test",
    ] {
        assert!(session.dir.join(kept).is_file(), "{kept}");
    }
    let repository_stub = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("src/test/fixtures/changesets/rust_function_moved_intact.rs");
    assert_eq!(
        fs::read_to_string(session.stub_path()).unwrap(),
        fs::read_to_string(repository_stub).unwrap(),
        "the generated stub is the one the format's author wrote"
    );
    let mods = fs::read_to_string(session.fixtures_root.join("changesets.rs")).unwrap();
    assert_eq!(mods, "#[cfg(test)]\nmod rust_function_moved_intact;\n");
}

#[test]
fn violations_are_listed_and_enter_opens_the_pair_one_names() {
    let mut driver = Driver::scratch("rust-function-moved-intact", true, false);
    // Unpainted, the function that left geometry.rs is a removed leaf nobody painted.
    driver.app.changeset.as_mut().unwrap().truth.text_mappings[0]
        .entries
        .clear();
    driver.keys("V");
    assert!(matches!(
        driver.session().overlay,
        Some(Overlay::Violations { selected: 0 })
    ));
    assert!(!driver.session().violations.is_empty());
    let screen = driver.screen(220, 30);
    assert!(
        screen.contains(
            "[single_file_invariants_hold_per_pair] src/geometry.rs -> src/geometry.rs: [11]"
        ),
        "{screen}"
    );
    driver.keys("jk\n");
    assert!(
        driver
            .app
            .display_name()
            .contains("before src/geometry.rs -> after src/geometry.rs")
    );
    let Some(Modal::TextView { state }) = &driver.app.modal else {
        panic!("the violation's place opens in the text view");
    };
    assert_eq!(state.cursor[BEFORE].0, 9, "the row the violation names");

    // A violation about files, not a pair, has nowhere to go; saving reports the count.
    let mut driver = Driver::scratch("python-function-moved-and-renamed", false, false);
    driver.keys("CxV\n");
    assert!(
        driver.status().contains("names no pair"),
        "{}",
        driver.status()
    );
    driver.keys("\x1bs");
    assert!(
        driver.status().contains("violation(s) - V lists them"),
        "{}",
        driver.status()
    );
    assert!(
        driver.status().contains("not solved"),
        "{}",
        driver.status()
    );
}

/// The board's `y`: the single-file list's equivalent for a changeset - what `validate` found
/// over every file, then the review-queue items. Enter opens the pair a row names, at the place.
#[test]
fn y_on_the_board_lists_the_violations_of_every_file() {
    let mut driver = Driver::scratch("rust-function-moved-intact", true, false);
    // Unpainted, the function that left geometry.rs is a removed leaf nobody painted.
    driver.app.changeset.as_mut().unwrap().truth.text_mappings[0]
        .entries
        .clear();
    driver.keys("y");
    assert!(
        matches!(
            driver.session().overlay,
            Some(Overlay::InvariantList { selected: 0, .. })
        ),
        "y should open the invariant list"
    );
    let screen = driver.screen(220, 30);
    assert!(
        screen
            .contains("[single_file_invariants_hold_per_pair] src/geometry.rs -> src/geometry.rs"),
        "{screen}"
    );
    // Esc closes the list back to the board, and y opens it again.
    driver.keys("\x1b");
    assert!(driver.session().overlay.is_none());
    driver.keys("y");
    driver.keys("\n");
    assert!(
        driver
            .app
            .display_name()
            .contains("before src/geometry.rs -> after src/geometry.rs")
    );
    let Some(Modal::TextView { state }) = &driver.app.modal else {
        panic!("the violation's place opens in the text view");
    };
    assert_eq!(state.cursor[BEFORE].0, 9, "the row the violation names");
}

/// A review item on the board's `y` list names the file its sites qualify, and Enter opens that
/// file's pair at the row; an item no site qualifies names no file, so Enter says so.
#[test]
fn y_review_items_name_their_file_and_enter_opens_its_pair() {
    let mut driver = Driver::scratch("rust-function-moved-intact", true, false);
    let items = crate::review::parse_queue(
        "rust-function-moved-intact\tb3:src/geometry.rs a3:src/geometry.rs\tlook here\n\
         rust-function-moved-intact\tb3 a3\tno file named\n\
         rust-function-moved-intact\tb2:src/nope.rs\tno such file\n\
         other-case\tb1:src/geometry.rs\tnot this changeset\n",
    );
    let entries = review_list_entries(driver.session(), &items);
    assert_eq!(entries.len(), 3, "{entries:?}");
    assert_eq!(
        entries[0].line,
        "R before src/geometry.rs:3, after src/geometry.rs:3 — look here"
    );
    let Some(request) = &entries[0].open else {
        panic!("a qualified item opens its pair: {entries:?}");
    };
    assert_eq!(request.before, "src/geometry.rs");
    assert_eq!(request.after, "src/geometry.rs");
    assert_eq!(request.sites.len(), 2, "{request:?}");
    assert_eq!(request.sites[0].0, BEFORE);
    assert_eq!(
        request.sites[0].1.start_row, 2,
        "1-based line 3, 0-based row 2"
    );
    assert_eq!(request.sites[1].0, AFTER);
    assert_eq!(request.sites[1].1.start_row, 2);
    assert_eq!(
        entries[1].line,
        "R before row 3 (no file named), after row 3 (no file named) — no file named"
    );
    assert!(entries[1].open.is_none(), "{entries:?}");
    assert!(entries[2].open.is_none(), "no relation names src/nope.rs");

    // Enter on the qualified row opens its pair at the row.
    driver.app.changeset.as_mut().unwrap().overlay = Some(Overlay::InvariantList {
        entries,
        selected: 0,
    });
    driver.keys("\n");
    assert!(
        driver
            .app
            .display_name()
            .contains("before src/geometry.rs -> after src/geometry.rs")
    );
    let Some(Modal::TextView { state }) = &driver.app.modal else {
        panic!("the item's place opens in the text view");
    };
    assert_eq!(state.cursor[BEFORE].0, 2);
    assert_eq!(state.cursor[AFTER].0, 2);

    // Enter on a row that names no file says so and stays on the board.
    driver.keys("\x1b\x1b");
    assert!(
        driver.codes.is_none(),
        "Esc closes the text view, then the pair"
    );
    let entries = review_list_entries(driver.session(), &items);
    driver.app.changeset.as_mut().unwrap().overlay = Some(Overlay::InvariantList {
        entries,
        selected: 1,
    });
    driver.keys("\n");
    assert!(driver.codes.is_none());
    assert!(
        driver.status().contains("names no file of this changeset"),
        "{}",
        driver.status()
    );
}

#[test]
fn the_pair_view_goes_back_to_the_board_and_saves_the_whole_changeset() {
    let mut driver = Driver::scratch("go-three-files-nothing-crossing", false, false);
    driver.keys("C\nS");
    assert!(driver.app.dirty && driver.session().dirty);
    driver.keys("s");
    assert!(
        driver.status().starts_with("Saved human_changeset.json"),
        "{}",
        driver.status()
    );
    assert!(!driver.app.dirty && !driver.session().dirty);
    assert!(driver.session().dir.join(TRUTH_FILE_NAME).is_file());
    for back in ["\x08", "b", "q", "\x1b"] {
        driver.keys(back);
        assert!(driver.codes.is_none(), "{back:?} goes back to the board");
        assert!(driver.session().pair.is_none());
        driver.keys("\n");
        assert!(driver.codes.is_some());
    }
    // Keys that belong to other sessions say so instead of leaving the changeset.
    for key in ["o", "x", "\n"] {
        driver.keys(key);
        assert!(driver.codes.is_some(), "{key:?}");
        assert!(driver.app.modal.is_none(), "{key:?}: {}", driver.status());
    }
    // The board's help is the one sheet, opened at the changeset's own keys.
    driver.keys("b?");
    let screen = driver.screen(160, 40);
    assert!(screen.contains("CHANGESETS"), "{screen}");
    assert!(screen.contains("The board"), "{screen}");
    driver.keys("?\n");
    // Quitting the board with unsaved work takes a second `q`.
    driver.keys("\t]Ib");
    assert!(matches!(
        board_key(&mut driver.app, KeyCode::Char('q')),
        BoardEnd::Stay
    ));
    assert!(
        driver.status().contains("Unsaved changes"),
        "{}",
        driver.status()
    );
    assert!(matches!(
        board_key(&mut driver.app, KeyCode::Char('q')),
        BoardEnd::Quit
    ));
}

// ─── The sessions that solved four handmade changesets ──────────────────────────────────────

/// `parse_body` leaves handlers.py for codec.py as `decode_body`.
fn solve_python_function_moved_and_renamed(driver: &mut Driver) {
    // Both files are themselves; each pair starts from the engine's matches.
    driver.keys("C\nSbj\tj\nS");
    // handlers.py: one import goes, another comes, and the call follows the new name - by word,
    // where the seed painted the whole identifier.
    driver.keys("]D\t]I\t");
    driver.keys("t:1\nv$d\t:1\nv$i");
    driver.keys("\t:9\n^wwuvllll\t:5\n^wwvlllllm\x1bb");
    // The pool has the function on both sides, but renamed, so not as a candidate: pin one,
    // open it beside the other, match with children.
    driver.keys("Lyj\nM");
    // Minimal: `def `, then the changed word, then the rest of the line, then the body.
    driver.keys("t:4\nvlll\t:8\nvlllm");
    driver.keys("lvlllll\tlvllllm");
    driver.keys("lv$\tlv$m");
    driver.keys("j^v$\tj^v$m");
    // Extended, branched for the whole changeset; its `def` line updates the whole identifier.
    driver.keys("sj\n");
    driver.keys(":4\nuwuwu0vlll\t:8\nvlllm");
    driver.keys("lve\tlvem");
    driver.keys("lv$\tlv$m\x1bb");
    driver.keys("xk\tkx");
}

/// helpers.ts becomes format.ts unedited; listing.ts imports it under the new name.
fn solve_typescript_file_renamed_unedited(driver: &mut Driver) {
    // git's rename is right here: confirmed, and the engine sees two identical files.
    driver.keys("C\nSb");
    driver.keys("j\tj\nS");
    driver.keys("tsj\n\x1bb");
    driver.keys("xk\tkx");
}

/// The control: three files edited, nothing crossing between them.
fn solve_go_three_files_nothing_crossing(driver: &mut Driver) {
    // len.go gains a comment, queue.go a field.
    driver.keys("C\nS\t]It:3\nv$i\x1bb");
    driver.keys("jj\tjj\nS\t]It:5\n^v$i\x1bb");
    // pop.go: a second result, an early return, and `true` on the old return. The seed paints
    // `string` as moved one column, which it is not.
    driver.keys("k\tk\nS\t]iiiiiIiIii");
    driver.keys("tg/(string\nvilu");
    driver.keys(&format!("/{BACKSPACES}, bool\nvlllllli"));
    driver.keys(":4\n^vjj$i");
    driver.keys(&format!("/{BACKSPACES}, true\nvllllli"));
    // Extended: the branch widens the inserted `(` over the blank before it, which was there
    // already.
    driver.keys("sj\n");
    driver.keys(&format!("g/{BACKSPACES}(string\nuvi\x1bb"));
    driver.keys("xj\tjxkk\tkkx");
}

impl Driver {
    /// The repository's own changeset `name`, for the `solve_*` sessions.
    fn in_place(name: &str) -> Self {
        let dir = changeset_dir(name).unwrap();
        let _ = fs::remove_file(dir.join(TRUTH_FILE_NAME));
        Driver::over(Session::open(&dir, false).unwrap(), None)
    }
}

/// `lib/` becomes `math/`: three renames, one of them edited.
fn solve_typescript_directory_renamed(driver: &mut Driver) {
    // git's three renames are right. Two files kept their bytes; the engine matches them whole.
    driver.keys("C\nSbj\tj\nS");
    // index.ts gains an export: marked and painted by hand, then branched to Extended.
    driver.keys("\t]It:3\nv$isj\n\x1bbx");
    driver.keys("j\tj\nSbx");
    driver.keys("kk\tkkx");
}

type Script = fn(&mut Driver);

const SOLVED_BY_SCRIPT: [(&str, Script); 4] = [
    (
        "typescript-directory-renamed",
        solve_typescript_directory_renamed,
    ),
    (
        "python-function-moved-and-renamed",
        solve_python_function_moved_and_renamed,
    ),
    (
        "typescript-file-renamed-unedited",
        solve_typescript_file_renamed_unedited,
    ),
    (
        "go-three-files-nothing-crossing",
        solve_go_three_files_nothing_crossing,
    ),
];

/// Each scripted session, on a scratch copy, ends solved and valid and writes the truth the
/// repository holds: the committed files are what the tool's keys produce, not hand-edited JSON.
#[test]
fn the_scripted_sessions_solve_their_changesets_as_committed() {
    for (name, script) in SOLVED_BY_SCRIPT {
        let mut driver = Driver::scratch(name, false, false);
        script(&mut driver);
        let (truth, violations) = driver.saved();
        assert_eq!(violations, [], "{name}");
        assert!(
            truth.is_solved(&driver.session().trees),
            "{name}: {}",
            driver.status()
        );
        assert!(driver.session().stub_path().is_file(), "{name}");
        let saved = fs::read_to_string(driver.session().dir.join(TRUTH_FILE_NAME)).unwrap();
        let (_, committed) = repository_truth(name);
        assert_eq!(saved, committed, "{name}");
    }
}

/// Writes the three truths and their stubs into the repository.
#[test]
#[ignore = "writes into src/test/data/changesets and src/test/fixtures/changesets"]
fn solve_the_handmade_changesets_in_place() {
    for (name, script) in SOLVED_BY_SCRIPT {
        let mut driver = Driver::in_place(name);
        script(&mut driver);
        let (_, violations) = driver.saved();
        assert_eq!(violations, [], "{name}");
        assert!(
            driver.status().contains("solved"),
            "{name}: {}",
            driver.status()
        );
        omnidiff::test::helper::human_changeset::assert_solved_ground_truth(name).unwrap();
    }
}

// ─── From a materialised sample to the corpus ───────────────────────────────────────────────

impl Driver {
    /// A copy of the pilot sample `name` (`materialize_test_diffs --changesets`) in a scratch
    /// directory, as the sample it is. Promotion and its stub land in the scratch directory.
    fn pilot_sample(name: &str) -> Self {
        let scratch = tempfile::tempdir().unwrap();
        let dir = scratch.path().join("samples").join("changesets").join(name);
        copy_dir(&changeset_samples_root().join(name), &dir);
        let mut session = Session::open(&dir, true).unwrap();
        session.corpus_root = scratch.path().join("changesets");
        session.fixtures_root = scratch.path().join("fixtures");
        // The sampler's list, beside the scratch corpus as it is beside the real one.
        fs::copy(
            changesets_root().with_extension("csv"),
            scratch.path().join("changesets.csv"),
        )
        .unwrap();
        Driver::over(session, Some(scratch))
    }
}

#[test]
fn a_promotion_is_recorded_in_the_samplers_list() {
    let scratch = tempfile::tempdir().unwrap();
    let path = scratch.path().join("changesets.csv");
    let rows = "name,kind,signals,status,comment\n\
                commit-x-a-1,commit,copy,SAMPLED,\n\
                folders-x-b-1-2,folders,block-move;copy,SAMPLED,\"a, b\"\n";
    fs::write(&path, rows).unwrap();
    assert!(!set_csv_status(&path, "commit-x-c-3", "PROMOTED").unwrap());
    assert_eq!(fs::read_to_string(&path).unwrap(), rows);
    assert!(set_csv_status(&path, "folders-x-b-1-2", "PROMOTED").unwrap());
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        rows.replace("copy,SAMPLED,\"a, b\"", "copy,PROMOTED,\"a, b\"")
    );
    // No list at all is a changeset nothing sampled.
    assert!(!set_csv_status(&scratch.path().join("none.csv"), "commit-x-a-1", "PROMOTED").unwrap());
}

/// What a promotion leaves: the fixture under its dataset in the corpus, the sample gone, a
/// `source.json` that says so, and the stub the corpus test demands - which passes, since what
/// it asserts ([`assert_solved_fixture`]) holds of the directory.
fn assert_promoted(driver: &Driver, sample: &Path, kind: ChangesetKind) {
    let session = driver.session();
    let dataset = session.source.dataset.clone();
    assert!(
        driver.status().contains(&format!(
            "promoted to changesets/{dataset}/{}",
            session.name
        )),
        "{}",
        driver.status()
    );
    assert!(!session.is_sample && !sample.exists());
    assert_eq!(
        session.dir,
        session.corpus_root.join(&dataset).join(&session.name)
    );
    let source = ChangesetSource::load(&session.dir).unwrap();
    assert_eq!((source.kind, source.status.as_str()), (kind, "PROMOTED"));
    assert_eq!(
        fixture_violations(&session.dir).unwrap(),
        Vec::<String>::new()
    );
    assert_solved_fixture(&session.dir).unwrap();
    // The sampler's list says so too, and no other row changed.
    let csv_path = session.corpus_root.with_extension("csv");
    let rows = fs::read_to_string(&csv_path).unwrap();
    let promoted: Vec<&str> = rows
        .lines()
        .filter(|row| row.contains(",PROMOTED,"))
        .collect();
    assert_eq!(promoted.len(), 1, "{rows}");
    assert!(promoted[0].starts_with(&format!("{},", session.name)));
    assert_eq!(
        fs::read_to_string(session.stub_path()).unwrap(),
        stub_contents(&session.name)
    );
    let mods = fs::read_to_string(session.fixtures_root.join("changesets.rs")).unwrap();
    assert_eq!(
        mods,
        format!("#[cfg(test)]\nmod {};\n", module_name(&session.name))
    );
}

/// The pilot, end to end: a sample as `materialize_test_diffs --changesets` wrote it is opened,
/// solved and promoted, one of each kind. The samples are git-ignored, so this runs where they
/// have been materialised: `cargo test --all-features --bin human_solver
/// materialised_pilot_samples -- --ignored`. Nothing is written outside a scratch directory.
#[test]
#[ignore = "reads the git-ignored src/test/data/samples/changesets/"]
fn materialised_pilot_samples_are_opened_solved_and_promoted_with_a_passing_stub() {
    // A commit: two C files, `unsigned int` become `size_t` in a definition and its
    // declaration. Git's hints propose both pairs; the seed matches everything but the two
    // words of the old type, which are deleted.
    let mut driver = Driver::pilot_sample("commit-x-htop-5f17f255");
    let sample = driver.session().dir.clone();
    assert_eq!(driver.session().source.kind, ChangesetKind::Commit);
    assert_eq!(driver.session().proposals.len(), 2);
    driver.keys("C\nS]d]d]d]dbx");
    driver.keys("j\tj\nS]d]dbx");
    driver.keys("s");
    assert_promoted(&driver, &sample, ChangesetKind::Commit);

    // Folders: ten files a side with no hints. Seven did not change (`I`); a picture and an
    // SVG were renamed with their bytes, proposed from those; a script went and a picture came.
    let mut driver = Driver::pilot_sample("folders-x-scrcpy-f91fa565-740460d0");
    let sample = driver.session().dir.clone();
    assert_eq!(driver.session().source.kind, ChangesetKind::Folders);
    assert!(driver.session().source.vcs_hints.is_none());
    driver.keys("IC");
    // The picture has no tree; the SVG's is matched to itself by the seed.
    driver.keys("xjf\nSbx");
    driver.keys("jdx\tgax");
    driver.keys("s");
    assert_promoted(&driver, &sample, ChangesetKind::Folders);
}

/// How long the session takes at the size a folders fixture may have: the largest pilot sample,
/// some 200 files a side. Prints the timings; asserts nothing a slow machine would fail.
/// `cargo test --profile ci --all-features --bin human_solver folder_scale -- --ignored
/// --nocapture`.
#[test]
#[ignore = "reads the git-ignored src/test/data/samples/changesets/, and is a measurement"]
fn folder_scale_timings() {
    let name = std::env::var("PILOT")
        .unwrap_or_else(|_| "folders-x-prettier-cd100bb1-b023f316".to_string());
    let timed = |label: &str, started: std::time::Instant| {
        println!(
            "{label:<44} {:>8.1} ms",
            started.elapsed().as_secs_f64() * 1e3
        );
    };
    let started = std::time::Instant::now();
    let mut driver = Driver::pilot_sample(&name);
    timed("copy + open (load, parse, propose)", started);
    let files = [BEFORE, AFTER].map(|side| driver.session().side(side).len());
    println!("{name}: {} before, {} after file(s)", files[0], files[1]);

    let started = std::time::Instant::now();
    driver.screen(200, 50);
    timed("board, first draw (file stats)", started);
    let started = std::time::Instant::now();
    driver.screen(200, 50);
    timed("board, redraw", started);
    let started = std::time::Instant::now();
    driver.keys("j");
    driver.screen(200, 50);
    timed("board, j + draw", started);

    let started = std::time::Instant::now();
    driver.keys("I");
    timed("I (bulk confirm)", started);
    println!("  {}", driver.status());
    println!(
        "  {} entries in memory",
        driver.session().truth.entries.len()
    );
    let started = std::time::Instant::now();
    driver.screen(200, 50);
    timed("board, draw after I", started);

    let started = std::time::Instant::now();
    driver.keys("Cz");
    timed("C (confirm proposals)", started);
    // The largest file that changed, and the largest of all (which did not): a pair view edit
    // writes the pair back into the changeset and projects it again.
    let pairs = std::env::var("PAIRS").unwrap_or_else(|_| "print/class.js,print/jsx.js".into());
    for file in pairs.split(',') {
        println!("{file}:");
        driver.keys(&format!("/{file}\n"));
        let started = std::time::Instant::now();
        driver.keys("\n");
        timed("  Enter (open the pair)", started);
        assert!(driver.codes.is_some(), "{}", driver.status());
        let started = std::time::Instant::now();
        driver.screen(200, 50);
        timed("  pair, first draw", started);
        let started = std::time::Instant::now();
        driver.keys("j");
        driver.screen(200, 50);
        timed("  pair, j + draw", started);
        let started = std::time::Instant::now();
        driver.keys("S");
        timed("  pair, S (seed)", started);
        println!("    {}", driver.status());
        for key in ["u", "m", "d", "u", "M"] {
            let started = std::time::Instant::now();
            driver.keys(key);
            let pressed = started.elapsed().as_secs_f64() * 1e3;
            driver.screen(200, 50);
            println!(
                "  pair, {key}: {pressed:>6.1} ms the key, {:>6.1} ms with the draw   ({})",
                started.elapsed().as_secs_f64() * 1e3,
                driver.status()
            );
        }
        let started = std::time::Instant::now();
        driver.keys("b");
        driver.screen(200, 50);
        timed("  b (back to the board) + draw", started);
        driver.keys("/\x1b");
    }
    let started = std::time::Instant::now();
    driver.keys("s");
    timed("s (save + validate)", started);
    println!("  {}", driver.status());
}
