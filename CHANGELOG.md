# Changelog

All notable changes to OmniDiff.

The format follows [Keep a Changelog](https://keepachangelog.com/), and the version numbers follow
[Semantic Versioning](https://semver.org/).

## [0.8.0] - 2026-12-17

This is human written:

This release has a huge quality improvement. The diffs should be much better. Especially Python and
YAML diffs. Please use 'M' to open settings to see how you can make the diff fit your preferences.

This is AI generated:

### Removed

- The settings from before the rename to OmniDiff are no longer read: `$CODEDIFF_CONFIG`,
  `.codediff.toml`, and `~/.config/codediff/config.toml`, which was moved to
  `~/.config/omnidiff/config.toml` the first time it was needed. Rename any that are left.
- Library: `RenderOptions::FULL`, deprecated since 0.6.0. Use `RenderOptions::EXTENDED`.

### Fixed

- Python and YAML: a line moved into or out of a block by its indentation alone, such as a call
  dedented out of an `if`, was called "Whitespace changes only" and painted nothing in any mode.
  The indentation is what changed what the code does there, so every mode, Minimal included, now
  paints the indentation the line gained or lost, and a new line that opens the block (a new `if`,
  a new YAML key) paints its own indentation with it. A file re-indented as a whole, every block
  kept, is still whitespace only ([#147](https://github.com/ivankovic/omnidiff/issues/147)).
- Library: `DiffView::search` returned the position of the match the cursor is on, not how many
  matches there are.
- Library: a Rust file in `tests/`, `examples/`, `benches/` or `src/bin/` that is a module rather
  than a crate root, such as `tests/common/mod.rs`, was named as a crate root: `crate::new`
  instead of `crate::common::new`. Only the roots Cargo discovers (`<name>.rs` and
  `<name>/main.rs`) start a crate of their own now
  ([#141](https://github.com/ivankovic/omnidiff/issues/141)).
- Library: in a git change set, the `tests/` and `build.rs` of a crate at the repository's root
  got no `crate` prefix at all.

## [0.7.0] - 2026-12-07

This is human written.

This release changes the way diffs are painted. It's part of ongoing work on improving the quality
of diffs. You can expect the next few releases to visibly improve. Pressing 'M' every now and then
is a good idea to see what options are available to you.

The second big thing is the start of the official API for devs who want to use OmniDiff in their
projects. The API is not stable yet, but real initial users are starting to use it, so if this is
something you are interested in, you can start doing it too and file issues to make sure the API
fits your needs.

This part is auto-generated:

### Added

- A highlighting option, "Changed words whole" in the `M` panel and `--whole-words` on the
  command line: a changed word or number in a comment or string, or a changed number in code, is
  colored entirely (`initialise` -> `Initialise`, `1.4.7` -> `1.4.10` colors `7` and `10`) instead
  of only the characters that differ. The Extended preset turns it on; Minimal keeps the narrow
  reading.
- A `Definition` in the library now knows its two enclosing paths: `namespace()` is the qualified
  path of the innermost module-like scope around it (a Rust `mod`, a C# or C++ `namespace`, a
  TypeScript `namespace`, a Ruby `module`; `crate` for `src/lib.rs`, a Python package path, a Java
  package, a Go import path; empty for languages without namespaces when the diff has no file
  path), and `scope()` the path of the definition directly around it (a method's type, a nested
  function's outer function). Types and impl blocks are not namespaces, so
  `crate::parser::Parser::parse` has namespace `crate::parser` and scope
  `crate::parser::Parser`. Both are also on `DefinitionChange`.

### Changed

- The Extended preset no longer colors a block as moved when only its first line shifted and the
  rest of it stayed as it was: an `if` whose three-line condition became one line, so its `{`
  joined the condition's line, or a closure pushed down by a line added above it.

- The fuller highlighting preset is now called Extended instead of Maximal: `--extended` on the
  command line, `2 Extended` in the `M` panel, and `RenderOptions::EXTENDED` in the library.
  `--maximal` and `--full` still work, and `RenderOptions::MAXIMAL` and `RenderOptions::FULL` are
  kept as deprecated aliases.

### Fixed

- A YAML file longer than 32,768 lines no longer shows an empty diff when the change is past that
  line: the YAML grammar (tree-sitter-yaml 0.7.2) lost its place there and ended its tree, so
  nothing below was compared. OmniDiff now builds the grammar with that fix, and with a second one
  for YAML nested about 250 levels deep, which made the grammar end the whole program
  ([#114](https://github.com/ivankovic/omnidiff/issues/114)).
- A file in any language whose tree does not reach its end is diffed line by line instead of
  showing no changes past where the tree stops.
- A very long line of code is no longer slow to highlight: a 16,000-element list on one line took
  6 to 18 seconds, and now takes a tenth of a second.
- Deeply nested code is no longer slow in headless and JSON output: finding the enclosing
  declaration of each change took time quadratic in the nesting depth, 4 seconds for 4,096 nested
  blocks, now 0.2.

## [0.6.0] - 2026-11-24

A library API for other Rust crates (changed definitions, git revisions, an embeddable viewer),
Vue parsed as code, and the Maximal preset.

### Added

- A library API for other Rust crates: `omnidiff::Diff::files(before, after)` or
  `omnidiff::Diff::new(before, after, language)`, then `changed_functions()`, `changed_types()`,
  `changed_modules()`, `changed_top_level_definitions()` and `changed_definitions()`: what
  happened to each function, method, type, module and impl block (added, removed, modified, moved,
  renamed, and whether only comments or whitespace changed), each named the way the language's
  imports name it (`crate::parser::Parser::parse`, `com.acme.Parser.parse`,
  `Acme\Parser::parse`), in 20 languages. `ranges(side, preset)` gives the changed text as byte
  ranges and positions, and `enclosing_definition` the definition around a byte, like git's hunk
  header. Use the crate with `default-features = false` to leave out the terminal viewer
  ([#109](https://github.com/ivankovic/omnidiff/issues/109)).
- The `git` feature adds `omnidiff::git`: `Repository::open(path)`, then `commit("HEAD")`,
  `range("main", "HEAD")`, `staged()` or `unstaged()` (untracked files included), each changed
  file an `omnidiff::Diff` read lazily from the object store, and
  `changed_definitions()` across all of them. Qualified names are read from the revision's own
  `go.mod` and `__init__.py`. Built on gix: pure Rust, no network, no C.
- `omnidiff::Diff::from_texts(before, after, before_path, after_path)` diffs two texts named by
  paths that need not exist, each side in the language its name and contents say.
  `line_operations(side, preset)` says what happened to each line, and `stats(preset)` how big the
  diff is in inserted, deleted, updated and moved lines (`omnidiff::Stats`, which adds up across
  files).
- `omnidiff::tui::embed::DiffView`: one file's diff as the viewer draws it, for another ratatui
  application to host in a `Rect` of its own, driven by the keys the host passes on and handing
  back the ones it has no use for.
- A new highlighting option, "Highlight changed spaces at the end of a line" in the `M` panel
  (`changed_trailing_whitespace`): spaces or tabs added, removed or changed after the last
  character of a line that otherwise stayed the same are highlighted, and so is a blank line of
  spaces that was added or removed. A file that differs only in whitespace at line ends now shows
  where. On in `--maximal`, off in `--minimal`, which never highlights trailing whitespace.
- Vue single-file components (`.vue`) are diffed as code, with the tree-sitter-grammars Vue
  grammar, when a file parses without errors; other Vue files keep the line diff
  ([#117](https://github.com/ivankovic/omnidiff/issues/117)).
- A one-line installer: `curl -fsSL https://ivankovic.github.io/omnidiff/install.sh | sh` installs
  through Homebrew where you have it, the signed apt repository on Debian and Ubuntu (it asks
  before adding the key), and otherwise the prebuilt binary under `~/.local`, checked against
  the release's `SHA256SUMS.txt`.

### Deprecated

- `omnidiff::diff_strings`: its node ids pointed into syntax trees it had already dropped. Use
  `omnidiff::Diff::new`.

### Changed

- The fuller highlighting preset is now called Maximal instead of Full: `--maximal` on the
  command line, `2 Maximal` in the `M` panel, and `RenderOptions::MAXIMAL` in the library.
  `--full` and `RenderOptions::FULL` (deprecated) still work.
- In a file without a grammar, a line that changed only in its trailing whitespace counts as the
  same line: `--minimal` shows it unchanged, `--maximal` highlights just the whitespace.

### Security

- `libz-sys` 1.1.33, for RUSTSEC-2026-0544, and `zip` 9.7.3, for RUSTSEC-2026-0548.

## [0.5.0] - 2026-11-13

Side-by-side output outside the viewer, lazygit integration, SQL parsed as code, and a diff that
holds up against huge or hostile input.

### Added

- Headless output can be shown side by side: `--layout auto|stacked|side-by-side` and
  `--width N`. Stacked stays the default and its output is unchanged. `auto` uses two columns
  when the terminal is wide enough and most lines fit without wrapping. Rows are paired by
  omnidiff's own matching, so a moved line names where it went (`→ N`, `← N`).
- `omnidiff git configure` asks which layout plain `git diff` should use (auto, stacked or side
  by side) and writes it into `diff.external`.
- lazygit support: as an `extDiff` renderer (`git.diffRenderers`), omnidiff tags each row with
  the patch line it stands for (OSC 1717 v1), so lazygit can stage, navigate and open lines of
  omnidiff's rendering. Without lazygit asking for it, the output is unchanged.
- SQL is diffed as code, with the tree-sitter grammar nvim-treesitter uses, when a file parses
  without errors. Other SQL files keep the line diff and the `[plain text]` label.

### Changed

- Matching and highlighting follow the hand-made ground truth more closely: zero visible
  mismatches on 1,475 of 1,760 fixtures (from 1,462). The matching runs 42% fewer instructions.
- A file whose syntax tree has more than 300,000 nodes on a side is diffed as plain text, so a
  huge generated file finishes in seconds instead of minutes and gigabytes.
- A PDF with a page inserted or removed in the middle shows one added or removed page, not every
  later page as changed.
- Opening a large diff no longer stalls the viewer: syntax highlighting runs in the background
  (a 13,000-line pair: 800 ms of UI time to under 2 ms).

### Fixed

- As git's external diff, omnidiff never makes git abandon a multi-file diff. A file named like
  a flag (`-x.rs`, `--help`) is diffed as a file, and a file omnidiff cannot diff prints one
  `omnidiff: could not diff PATH` line instead of failing. `git configure` and `jj configure` now
  write `--` before the two paths.
- git's external-diff form (`git --no-pager diff`, lazygit) runs headless instead of opening the
  full-screen viewer and blocking; `--mode tui` still opens it. `git difftool` is unchanged.
- Files from an untrusted commit are handled safely: a path with `..` can no longer write outside
  the review workspace, control and bidi characters in file names are shown escaped, and a file
  name starting with `+` is not read as an editor command.
- Archives, PDFs, pictures, fonts and catalogs are decoded within fixed size and time budgets,
  and a crash inside a decoder is reported as an error instead of ending the program.
- Drawing PDF pages in parallel no longer marks an unchanged page as edited now and then.

### Library

- With `default-features = false` the library no longer pulls in clap, serde_json or libc: 185
  crates instead of 200.
- `tui::headless::run` takes a `Pair` (`Pair::read(before, after)`) instead of two paths, plus
  `record_file` (OSC 1717) and `layout`; `tui::json_output::run` takes a `Pair` too.
- `diff::content::archive::Zip::new` takes `&[u8]`. New: `code::language::MAX_AST_NODES` and
  `requires_clean_parse`, `diff::content::Budget` and `contained`, and each decoder's `MAX_*`
  limits.

## [0.4.0] - 2026-11-08

One settings menu, two panels from 160 columns, text you can select and copy, and a viewer that
stays idle when nothing changes.

### Added

- Drag the mouse in a panel to select text, and let go to copy it to the clipboard (#71). The
  selection stays in that panel's code: the line numbers, the other panel and the minimap are
  never included. Dragging above or below the panel scrolls it. The copy is sent as an OSC 52
  escape code, so it works on Wayland and over SSH with no clipboard tool. In tmux this needs
  `set-clipboard on`. Shift-drag still uses the terminal's own selection.
- One settings menu with three tabs, switched with Tab and Shift-Tab: Highlighting, Layout and
  Colors. `c` opens it on Colors and `M` on Highlighting. Changes take effect and are saved
  immediately; Enter and Esc only close the menu.
- The Highlighting tab names each option in plain words and shows a live before/after example in
  the language of the open file (25 languages and plain text). It marks the text the selected
  option changes, and says when an option has no effect.
- The width from which two panels are shown side by side can be set: on the Layout tab, as
  `wide_columns` in the config file, or with `OMNIDIFF_WIDE_COLUMNS` for one run (#70).

### Changed

- Two panels are shown from 160 columns, down from 200 (#70).
- The theme editor no longer reverts on Esc; only a hex color being typed can still be cancelled.
- The node highlight (`H`) and syntax highlighting (`S`) are rows in the settings menu too; the
  keys still work.

### Fixed

- An idle viewer no longer uses CPU (#72). It used to redraw 60 times a second whether or not
  anything had changed, which kept a GPU terminal repainting. Now it draws only after input or a
  change, and is silent after the first frame. Idle CPU went from 2-22% to about 0.5%. Each frame
  is also faster on files with many changes: 14 ms to 0.8 ms for 20,000 changes.
- As git's external diff, `omnidiff --headless` titles each side with the file's path instead of
  git's temporary file. A renamed file shows its old and new paths, and an added or deleted file
  shows `/dev/null` on the missing side (#59).
- The project site, showcase and apt repository are published again: the Pages build had been
  failing on every push to main.

### Library

- `headless::run` takes an extra `titles` argument; pass `None` to keep the file paths as titles.
- `Action`: `ThemeSelected`, `ThemePreviewed`, `SyntaxThemePreviewed` and `RenderOptionsAccepted`
  are replaced by `ThemeChanged`, `SyntaxThemeChanged`, `SyntaxHighlightingChanged`,
  `NodeHighlightChanged`, `PanelLayoutChanged`, `WideColumnsChanged`, `SettingsClosed` and
  `CopyToClipboard`.
- `SINGLE_PANEL_THRESHOLD` is now 160. New: `diff::text::OPTION_INFO`, `tui::clipboard`,
  `tui::positional::display_names`, `tui::theme::WIDE_COLUMNS_ENV`.

## [0.3.0] - 2026-11-01

Code held in strings is diffed as code, class lists class by class, the highlighting follows the
hand-painted ground truth more closely, and big diffs are a fifth to two fifths faster.

### Added

- Code of another language held in a string is diffed as a file of its own: TSX in a JSON
  `"content"` next to a `"path"` naming a `.tsx` file, shell in a YAML `run:`/`script:` block, CSS
  and HTML in `css`/`styled.*`/`html` template literals, C header lists in shell `'...'` strings,
  and YAML in an Ansible module's `DOCUMENTATION`, `EXAMPLES` and `RETURN`. The string is read as
  its language means it - escapes resolved, a YAML block's indentation and a C# raw string's
  closing indentation removed, `${...}` and `${{ ... }}` interpolations held in place - and each
  edit inside it is highlighted where it is, instead of one span from the first change to the
  last. A changed string with no language of its own is diffed line by line, or word by word when
  it is one line holding several separate edits.
- CSS class lists are diffed class by class: a JSX `className`/`class` value, or a string
  argument of `cn`, `clsx`, `classnames`, `cx`, `twMerge`, `twJoin`, `cva` or `tw`. A class is
  added, removed or moved whole, never split at its `:`, `-` or `/`.
- A new highlighting option, "Whitespace between differently painted ranges" in the `M` panel:
  the blank between two highlighted ranges on one row is highlighted too, so one edit does not
  read as two. On in `--full`, off in `--minimal`.

### Changed

- Highlighting follows the hand-painted ground truth more closely: `--full` leaves a token that
  an edit beside it only pushed down a row unhighlighted, `--minimal` keeps inserted and deleted
  punctuation, and a one-sided change inside a node shows as an insertion or deletion rather than
  an update. Over the 1,419 hand-painted test cases, 987 (69.6%) are now highlighted exactly as a
  human would under `--minimal` and 851 under `--full`.
- Matching: a statement whose value moved into a new statement stays paired with it; a changed
  function, type or class inside a large flat container is found by its name in Rust, Go, Python,
  Kotlin, JavaScript/TypeScript, Scala, PHP and C#; a Java built-in type replaced by another keeps
  its declaration; if-chain clauses that swapped places, members of JS/TS classes, JSON pairs,
  `#define`s and identical twins in a list are matched by what they are rather than where.
- Faster: a diff takes 22% less time on average and 23% less at the 99th percentile; on big files,
  from the command line, 22% to 43% less. The two sides are parsed on two threads, the syntax
  trees' metadata is built with fewer allocations, and the tree edit distance prices its table
  without string comparisons.
- Library: `ASTDiff` has a public `embedded` field (the embedded layers, `diff::embedded`) and
  `RenderOptions` an `interior_whitespace` field, so a struct literal of either needs updating.
  New: `Code::parse_only`, `code::build_sides`.

### Security

- `zip` 9, for RUSTSEC-2026-0367, -0368 and -0369, and `libz-sys` 1.1.31, for RUSTSEC-2026-0418.

## [0.2.1] - 2026-10-12

A large number of improvements to non-code diffs, and adding more robust tests for non-code content.

### Added

- Pictures (PNG, JPEG, GIF, WebP, BMP, ICO, TIFF) are diffed instead of reported as "Binary file
  differs": what each side is (format, size, color type), how much of it changed and where, as
  rectangles of changed pixels. Pixels compare perceptually, so re-encoding noise is not a change.
  Headless and `git diff` print this as a short report and `--mode json` adds a `picture` object.
  The TUI shows the two pictures with the changed regions outlined, and `t` cycles to a
  difference, blend and swipe view; it draws real pixels where the terminal speaks the kitty,
  sixel or iTerm2 graphics protocol and Unicode half blocks everywhere else.
- Animated GIF, PNG and WebP pictures are compared frame by frame, the frames aligned the way
  lines are: the report says which frames changed, which were added or removed, and whether the
  same frames now show for different times. In the TUI, `,` and `.` step through the frames and
  space plays the animation.
- `+` and `-` zoom into the same part of both pictures, up to 32x, and Shift+`h`/`j`/`k`/`l` pans:
  for a large screenshot whose change is a few pixels.
- Inside tmux, the TUI draws pictures with the graphics protocol of the terminal in front of the
  pane, as tmux knows it, rather than whichever attached client answered the query: a kitty on a
  desk no longer makes a phone's terminal attached to the same session show crossed-out boxes.
  `b` switches every picture to half blocks and back, and `OMNIDIFF_GRAPHICS=halfblocks` (or
  `kitty`, `sixel`, `iterm2`) overrides the detection.
- Archives, fonts, cursor themes, message catalogs and PDFs are diffed by what they hold, member
  by member: a zip's or tar's files (jars, Office documents and EPUBs are zips; gzip, xz and
  bzip2 streams are opened too), a font's glyphs and names (TrueType, OpenType, WOFF, WOFF2,
  EOT), a cursor's sizes and frames (Windows `.cur` and `.ani`, X cursors, Hyprland `.hlc`), a
  gettext `.mo` or Qt `.qm` catalog's messages, a PDF's pages. Members match by name and only
  the changed ones are opened: each is diffed by what it is - a picture as a picture, text by
  lines, a nested archive as an archive. The report lists the members that changed, were added or
  were removed; `--mode json` adds a `content` object, which a picture pair carries too. In the
  TUI the members are listed beside the selected one, `a` shows the unchanged ones as well, `g`
  shows every changed glyph or picture at once, and `Enter` opens an archive inside an archive.
  A text member is diffed by OmniDiff in its own language, its long lines wrapped and cut to the
  changes (`J`/`K` step through them), and `Enter` opens it in the full diff view; a Java class
  file in a jar is diffed as a listing of its fields, its methods and what each method calls,
  reads and loads.
- What happened to a picture or a member is said in one of six levels, by how hard it is to see
  and what the after side is: invisible (only bytes differ), imperceptible (seen only once
  highlighted), artifacts (what compression, resampling or a formatter leaves behind), edited,
  redrawn (the same thing made anew) and replaced; with tags for a picture resized, cropped,
  retimed or given frames, and for a container given members. Pictures of one aspect ratio and
  different sizes are compared at the smaller size; `--mode json` reports, per comparison, the
  pixels that differ at all and the clearly changed ones beside those that changed.
- Text in UTF-16 or UTF-32 (announced by a byte order mark) is read as text and diffed like any
  other file instead of reported as binary; `--mode json` names its `encoding`.

### Changed

- XML formats with an extension of their own are diffed with the XML grammar instead of line by
  line: `.svg`, `.plist`, Qt `.ui`/`.qrc`, MSBuild `.vcxproj`/`.csproj`/`.props`/`.targets`, `.xib`,
  `.storyboard`, `.xaml`, `.resx`, `.xsd`/`.xsl`, `.xlf`, `.kml`, `.gpx` and more (see the README's
  language list). A file under one of these names whose content is not markup is still diffed as
  plain text.
- Building OmniDiff needs Rust 1.92 or later (was 1.88): the picture view's graphics library
  needs 1.90, and the PDF renderer 1.92.
- The TUI shows the two files side by side from 200 terminal columns (was 220); narrower
  terminals still show one panel at a time.

## [0.2.0] - 2026-10-01

**CodeDiff is now OmniDiff.** The old name is a registered trademark, so everything was renamed.

### Changed

- **Renamed from CodeDiff to OmniDiff.** The crate, binary, packages, editor extensions and
  repositories are all `omnidiff` now: install `omnidiff` (`cargo install --locked omnidiff`, the
  `omnidiff` deb from `https://ivankovic.github.io/omnidiff/apt`, `brew install
  ivankovic/omnidiff/omnidiff`, the `ivankovic.omnidiff` VS Code extension, `omnidiff.nvim`),
  then rerun `omnidiff git configure` and `omnidiff jj configure`, since a configuration that
  names `codediff` points at a binary that no longer updates. The apt repository moved with the
  GitHub Pages site: replace `ivankovic.github.io/codediff/apt` and the
  `codediff-archive-keyring.gpg` key file in your apt sources with the `omnidiff` ones (see the
  README). The `codediff` crate and the `codediff` packages stay available for now and are
  retired in a later release.
- The config moved to `.omnidiff.toml`, `$OMNIDIFF_CONFIG` and `~/.config/omnidiff/config.toml`.
  For this release the old names are still read, and `~/.config/codediff/config.toml` is moved to
  the new place the first time it is needed.
- Code copied to several places is shown as such: when a statement or declaration of some size
  appears once before and twice after (or the reverse) in two branches of one `if`, every copy
  paints as a move of the original instead of one being matched and the rest inserted.
- A comment of three or more words that moves inside a function, class or other construct that
  survives the change is shown as moved, instead of deleted and re-inserted.
- A run of comments or small statements that changes length is aligned by similarity, so the
  entries that stayed are matched instead of the whole run being deleted and re-inserted.
- A leaf renamed across two different constructs (one identifier of a replaced expression reused
  in the new one) is shown as deleted and inserted rather than as an in-place update.
- Library: `ASTDiff` records N:M groups next to its one-partner node maps (`add_group`), and its
  node maps can no longer disagree about a pair (`is_valid` checks it).

## [0.1.1] - 2026-09-27

Responding to initial user reports for v0.1.0.

Note the removal of "--web" and sending users to CodeReview instead.

### Changed

- Tabs display at tab stops, in the TUI and in headless output, instead of as one space.
- The TUI uses the nearest 256 colors when the terminal does not advertise 24-bit color (macOS
  Terminal.app).
- `--minimal`, `--full`, `--whole-updates` and `--paint-reindent-moves` apply in the TUI too, for
  that run only.
- `--review` rejects a BEFORE/AFTER pair and `--mode`, and `--headless` rejects `--mode`, instead
  of ignoring one flag.
- `codediff git configure` writes the resolved path of the running binary to `diff.external`.
- `change N/M` counts changes in the order `n` walks them.
- The render-options badge names what differs from `--full`.
- Panel titles name languages as people write them (C++, Lua, Markdown). The JSON `language`
  values are unchanged.
- Library: the `diff::solve_*` pass modules are crate-private, `ASTDiff::is_valid` has no `after`
  parameter, and `NodeCache` takes a lifetime (see Fixed). **Breaking** for library users, against
  the policy above; the library API was never meant to be relied on (see the crate docs).

### Fixed

- The TUI cursor lands on the right column on lines with non-ASCII text.
- Ctrl-C quits from every screen, and Ctrl-E scrolls instead of opening `$EDITOR`.
- The theme dialog opens on the syntax theme in use, and accepting a preset keeps the saved Custom
  palette.
- Home and End move the cursor, not only the view.
- `$VISUAL`/`$EDITOR` may carry arguments (`code -w`, `emacsclient -t`).
- Omitting `--whole-updates` no longer switches a saved "Whole-pair updates" setting off.
- The TUI exits when its input stream closes.
- A block whose children were all deleted no longer takes its whole subtree with it: code matched
  inside it (a body moved from an `if` into an `unless`) is shown as matched, not deleted and
  inserted.
- Library: `NodeCache` borrows the `Code` it was built from, so a cache that outlives its `Code`
  no longer compiles; before, safe code could read freed memory through it.

### Removed

- The browser front end (`codediff-web`) and the `web` Cargo feature. **Breaking** for anyone who
  installed with `cargo install codediff --features web`; for reviewing changes in a browser, use
  [codereview](https://github.com/ivankovic/codereview). The GitHub Pages showcase is unaffected.

## [0.1.0] - 2026-09-25

The first release ready for users!

Ready for:

-  Daily usage as a `git difftool` tool!
-  Daily usage in an IDE!
-  Integration into batch pipelines and LLM agents!

Things that you can do, but expect changes:

-  Integration as a library into other products. The API is not fixed and might change.

### Metrics:

-  Speed: p50 7.6ms, p90 78.7ms, p99 347ms, slowest 1,355ms. 100ms is the 92.7th percentile
-  Robust: 99.95%
-  Accurate: 70.6% perfect, 88.6% <= 1% off

## [0.0.14] and earlier

Pre-releases; see the [GitHub releases](https://github.com/ivankovic/codediff/releases).
