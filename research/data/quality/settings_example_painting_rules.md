# The settings examples' painting rules

**Authored, not generated.** The `settings-example-*` fixtures (`src/test/data/diffs/handmade/`,
one small edit per language, the same examples the TUI's settings page shows) are the painting
standard: where an older fixture paints a shape differently, the settings examples win. This file
lists the conventions they set, as the matcher and the renderer implement them. Each rule names the
example it comes from and the code that carries it; the code's doc comment is the authority, and
this table is the index to it. Rulings Marko made on conflicts between the examples are marked
*(ruling)*.

**Presets.** `Minimal` turns every option off, and `Extended` turns every one on but "Changed text
whole" (`RenderOptions::MINIMAL`, `RenderOptions::EXTENDED`). A rule tied to an option is
therefore an `Extended` rule, and "both" means it holds with every option off as well.

Operations: **U** update, **M** move, **I** insert, **D** delete; **—** means the rule is not
applied in that preset. Code paths are under `src/diff/`.

## 1. Which nodes pair (the node mapping)

These shape the node mapping, so both presets see them.

| # | Rule | Example | Code |
|---|------|---------|------|
| 1.1 | A list that changed its brackets keeps them as the same brackets, changed (`(` U `[`). A tuple that became a new call's argument list keeps both parentheses. | `(3, 4)` -> `[3, 4]` (rust, python, csharp); `(180, 240)` -> `[180, 240]` (perl); `{ low: 0, high: 8 }` -> `[0, 8]` (tsx); `(3, 4)` -> `Vector(3, 4)` (scala) | `solve_rebracketed_lists.rs` |
| 1.2 | Several declarators merged into one form a group. The kept `=` is not a move; the values are. | `int width = 3, height = 4;` -> `int size[] = {3, 4};` (c) | `solve_merged_declarators.rs`, `text.rs` |
| 1.3 | A type keyword re-spelled as a wrapper pairs with the keyword inside it. C#'s `var` groups with its wrapper; `auto` pairs one to one. | `int` -> `long` (c), `var` -> `int` (csharp), `auto` -> `int` (cpp) | `solve_wrapped_leaf_groups.rs`, `solve_replaced_atoms.rs`, `nodes.rs` |
| 1.4 | A sigil added in front of a kept name is an insertion, not a rename. | `@lengths` -> `@$lengths` (perl) | `solve_sigiled_leaves.rs` |
| 1.5 | A replaced type keeps the part that survives: a dictionary's value type, a generic's type argument. | `[String: Any]` -> `Reading` pairs `Any` (swift); `List<Integer>` -> `int[]` pairs `Integer` with `int` (java) | `apted/common/prematch.rs` |
| 1.6 | A rename follows into the uses of the name, even in a call that also gained an argument. | `largest` -> `heaviest` in `fmt.Println(len(shelves), heaviest)` (go, python, r); Kotlin's `$name` in a template (kotlin) | `solve_consistent_renames.rs` |
| 1.7 | Two keyed entries that swapped places and changed values pair by key. | `font-size: 1.25rem; font-weight: bold;` swapped and edited (css) | `solve_keyed_swaps.rs` |
| 1.8 | An element that changed keeps its pairing when a look-alike is inserted in front of it. | `new Rectangle(1, 1)` before the edited `new Rectangle(..)` (java); `Rectangle { .. }` in a macro (rust); `return { ... }` -> `return setmetatable({ ... }, Item)` (lua) | `solve_lookalike_siblings.rs`, `solve_group_heads.rs` |
| 1.9 | A factory call replaced by a constructor keeps its arguments. | `Map.of(name, age)` -> `new Person(name, age)` (java); `Tuple.Create(..)` (csharp) | `solve_factory_constructors.rs` |
| 1.10 | The separator between two surviving values survives with them. | `List.of(3, 4)` -> `{3, 4}` keeps the `,` (java) | `solve_kept_separators.rs` |
| 1.11 | A dictionary entry that became an argument pairs its value. The key, its `:` and the `,` are removed and the label added. The same text under different kinds is a match, not identical. | `["city": city, ..]` -> `Reading(city: city, ..)` (swift) | `solve_entries_as_arguments.rs` |
| 1.12 | An argument that drops its name keeps its value. | `record(name = name, ..)` -> `item(name, ..)` (r) | `solve_renamed_twins.rs` |
| 1.13 | A one-child wrapper follows its child into a new construct. | `for ..` into a new `if cfg!(..) { .. }` (rust); `list(..)` -> `structure(list(..), ..)` (r) | `solve_statement_wrappers.rs` |
| 1.14 | An unchanged piece stays in its own construct when a new construct holds a copy of it. | `struct rect` of `describe` vs. a new `perimeter` (c) | `solve_strayed_copies.rs` |
| 1.15 | An operator stays with the expression whose operand it kept, when a chain grows in the middle. | `std::cout << largest << '\n'` -> `.. << shapes.size() << ' ' << biggest << ..` (cpp) | `solve_kept_operators.rs` |
| 1.16 | A leaf whose only change is whitespace is an update, and its ancestors match but are not identical. | re-indented `CharData` (xml) | `nodes.rs`, `apted/common.rs`, `hash_tree_matching.rs` |
| 1.17 | `[ .. ]` -> `[[ .. ]]` is the same test. | (bash) | `nodes.rs` |

## 2. How much of a changed token is painted

| # | Rule | Minimal | Extended | Example | Code |
|---|------|---------|----------|---------|------|
| 2.1 | A word only lengthened adds the new letters under `Minimal` and replaces the word under `Extended`. | `bold` -> `bold`**`er`** I | `bolder` U whole | `bold` -> `bolder` (css) | `text.rs` `renamed_name` |
| 2.2 | A CSS property and a YAML key are one name, hyphens included (except a vendor prefix). | narrowed | whole U | `background` -> `background-image` (css), `node` -> `node-version` (yaml) | `text.rs` `narrowing`, `is_mapping_key` |
| 2.3 | A digit run that changes length is replaced whole; a run of the same length keeps its shared digits. | `25` U `5`, `0` U `0` | the run whole | `1.25rem` -> `1.5rem`, `0.15` -> `0.2` (css); `100` -> `120`, `'2024-01-01'` -> `'2025-..'` (sql) | `text.rs` |
| 2.4 | A word replaced by another word that shares letters. | another word, unless one letter is re-spelled | replaced whole | `Saturday` -> `Sunday` (html, vue) *(ruling)*; `today` -> `all day` (vue) | `text.rs` |
| 2.5 | A format directive's `%` belongs to its word. | `l` I | `%ld` U | `%d` -> `%ld` (c) | `text.rs` |
| 2.6 | A colour's `#` is kept; only the digits are replaced. | `444` U | `444` U | `#444` -> `#333` (css) | `text.rs` |
| 2.7 | Text only added, or only removed, inside a string keeps everything else. | `first: ` I, `l` I | same | `"%d\n"` -> `"first: %ld\n"` (c) | `plain_text_diff.rs` |
| 2.8 | Two edits in one string are two: an added piece with a blank of its own is a word of its own. | `_area` I, `units` U | same, words whole | `"{label}: {total} square units"` -> `"{label}: {total_area} square metres"` (rust); `{largest:?}` -> `{} {biggest:?}` (rust) | `plain_text_diff.rs`, `text.rs` |
| 2.9 | An interpolation keeps its delimiters; the name inside is renamed. A bare `$` is kept *(ruling)*. | `${`, `}` kept | same | `${total}` -> `${totalArea}` (javascript); `$total` -> `$total_area` (bash) | `text.rs` |
| 2.10 | A piece the tree adds that the text reads as part of a word. | `no` I | `expandtab` -> `noexpandtab` U | `set expandtab` -> `set noexpandtab` (vim) | `text/glued_words.rs` |
| 2.11 | A bracket doubled or halved gains or loses a bracket on the outside: in front for an opener, behind for a closer. | `[`**`[`**, `]`**`]`** | same | `[ $# -gt 0 ]` -> `[[ $# -gt 0 ]]` (bash) | `text.rs` `intra_node_update_ranges` |
| 2.12 | A bracket changed into another is painted as an edit under `Minimal`. A doubled bracket is not, see 2.11. | `(` U `[` | same | `(3, 4)` -> `[3, 4]` (rust) | `text/render_options.rs` |

## 3. What counts as moved

| # | Rule | Minimal | Extended | Example | Code |
|---|------|---------|----------|---------|------|
| 3.1 | Kept text between two painted pieces of one row is moved, because it no longer sits beside what it sat beside. That includes template text kept between two edits *(ruling)*. A bracket or quote so painted takes its partner on the row along. | unpainted | M | `largest = std::max(largest, ..)` -> `biggest = std::max<long>(biggest, ..)` (cpp); `} square ` between two updates (rust); `} #{currency} still ` (ruby); `milk (` and `)` (text) | `render_options.rs` `moves_between_painted`, `text/plain_text_diff.rs` |
| 3.2 | A value that lost its key in place is moved. | unpainted | M | `{ w = 3, d = 4 }` -> `{ 3, 4 }` (lua) | `text.rs` `sole_survivor` |
| 3.3 | Two neighbouring constructs that swapped places paint their rows moved. | M | M | `font-size` / `font-weight` (css) | `text.rs` `crossed_as_a_row` |
| 3.4 | A construct wrapped where it stood is not moved under `Minimal`. | unpainted | M | `return { ... }` -> `return setmetatable({ ... }, Item)` (lua) | `text.rs` `wrapped_in_place` |
| 3.5 | A kept value in a merged group moves; the kept `=` does not. | M / unpainted | M / unpainted | `3`, `4` of `int size[] = {3, 4}` (c) | `text.rs` |
| 3.6 | A row moved deeper takes its indentation along: the shared columns move, the extra ones are added. | — | shared M, extra I/D | `os: [..]` under a new `matrix:` (yaml); `<shelf>` under a new parent (xml); a query wrapped in `WITH` (sql) | `render_options.rs` `moved_indentation`, `text/reindented_moves.rs` |
| 3.7 | A re-indented block paints the added indentation from column 0 and the shared indentation as moved, on the first row too. | — | I + M | `for shelf in shelves:` under a new `if __debug__:` (python, and 13 of the first 16 examples) | `text/reindented_moves.rs` |

## 4. Brackets and terminators

| # | Rule | Minimal | Extended | Example | Code |
|---|------|---------|----------|---------|------|
| 4.1 | A bracket pair shares its fate: both ends painted, or neither. A moved closing bracket moves its opening one too. | both or neither | M both | `{total}` -> `{totalCount}` (tsx); a tag and its closing tag (html, vue, xml) | `text.rs` `opening_bracket_moved`, `render_options.rs` `openers_follow_moved_closers`, `row_partners` |
| 4.2 | A fold's closing bracket stays where its construct is when its opening bracket did. Seen from the before side, this holds only for a fold, not a split. | — | unpainted | `VALUES (\n  7,\n);` -> `VALUES (7, ..);` (sql) | `text.rs` `opening_bracket_kept` |
| 4.3 | A `;` that ends its statement on both sides stays: at the top of the file, or ending a paired one-row statement at the same column. Inside a statement that changed shape, it moves with the statement. | unpainted | unpainted | `GROUP BY c.name;` (sql); `List<Integer> size = List.of(3, 4);` -> `int[] size = {3, 4};` (java) | `text.rs` `terminates_its_statement` |

## 5. Blanks and separators (`Extended`)

| # | Rule | Example | Code |
|---|------|---------|------|
| 5.1 | A `.` or blank right before an update joins it only when something earlier on its row is painted *(ruling)*. Before a word, a move counts too; before a bracket, only an update does. Not before a number, and not inside a string. A blank right after a painted word stays that word's; a blank after a `,` joins only when its partner also follows a `,`. | `SELECT c.name` -> `c.full_name` paints `.name` (sql); `, total` -> `, totalWeight` paints ` total` (go); `s.Label()` -> `s.Name()` leaves the `.` (go); `const range = {` keeps the blank before `[` (typescript) | `render_options.rs` `separators_join_updates` |
| 5.2 | A blank after a `,` joins an update only when its partner blank also follows a `,`. | `int width = 3, height = 4;` leaves the blank before `height` (c) | `separators_join_updates` |
| 5.3 | A word added or removed mid-row owns the blank before it. The blank after it goes to an update that follows. A piece that opens with a bracket owns no blank. | `let largest` -> `let mut biggest` paints ` mut` and ` biggest` (rust); `local -i biggest` (bash); `[String: Any]` -> `Reading` (swift) | `render_options.rs` `fill_whitespace_between_painted`, `text.rs` `updates_beside_added_words` |
| 5.4 | A blank between two painted pieces of different kinds: beside an update, the other piece takes it; between a move and an insert or delete, the right-hand piece takes it; after a `,`, the comma keeps it. | `ROUND(total * 1.10, 2) WHERE` gives the blank to the moved `WHERE` (sql) | `fill_whitespace_between_painted` |
| 5.5 | A list's new head carries the blank after its `,`. All 12 examples that grow a list at its head agree. | `[main, dev]` -> `[release, main, dev]` paints `release, ` (yaml, vim, json, tsx, go, js, lua, python, r, scala, swift, typescript) | `render_options.rs` `new_list_heads` |
| 5.6 | An item added between kept ones leads with its blank and leaves the blank after it to the next kept item. This holds only for a pure addition; a replacement keeps 5.4. | ` 'ada@example.com',` I and ` 'active'` M (sql); the blank before an added `email` (sql) | `render_options.rs` `blanks_lead_added_items` |
| 5.7 | A blank moves on both sides or on neither: a moved blank needs a blank beside the neighbour's partner. Otherwise it is deleted or inserted, and each partner blank is claimed once. | `{ w: 3, d: 4 }` -> `[3, 4]` moves ` 4` and deletes the blank after `3,` (javascript); `"name" to name,` (kotlin); `local boxes` -> `local -a boxes` (bash); the blank before `strftime` (vim) | `render_options.rs` `blanks_without_partners`, `moved_blanks_mirrored` |
| 5.8 | The one blank before a moved operator goes with it, when unpainted text precedes it and the partner has a blank too. | ` <<` (cpp), ` =` (typescript) | `render_options.rs` `blanks_moved_ahead` |
| 5.9 | Blanks between two moves whose partners stand the same distance apart are moved. | `[ $# -gt 0 ]` -> `[[ $# -gt 0 ]]` (bash); `' words'` -> `' words, '` (vim) | `render_options.rs` `blanks_between_moves` |

## 6. Indentation, folds and line continuations

| # | Rule | Minimal | Extended | Example | Code |
|---|------|---------|----------|---------|------|
| 6.1 | Where indentation is syntax, the new line that opens a block over kept lines paints its own indentation from column 0 *(ruling)*. Other new lines do not. | I from col 0 | I from col 0 | `if __debug__:` over a kept loop (python); `matrix:` (yaml) | invariant 36 |
| 6.2 | Where indentation is syntax, a kept line that only changed its indentation is painted in every preset. | I/D indentation | same | (python, yaml) | `text/syntax_indentation.rs` |
| 6.3 | A fold deletes each joined row's indentation except the blank that now separates the pieces, which moves. After an opening bracket no blank is left. A `{` keeps its blank. | — | D + one M | `sub name {` body joined (perl); `VALUES (` / `  7,` -> `VALUES (7,` (sql); `{ return city }` (swift) | `render_options.rs` `fold_indentation_deleted`, `folded_rows_indentation` |
| 6.4 | A folded function body paints moved *(ruling)*. The indentation becomes the blank: a tab is updated into a space. | — | M, indentation U | `func (s Shelf) Label() string {` / `\treturn ..` (go) | `render_options.rs` `folded_line_breaks` |
| 6.5 | Rows joined after their first token was removed delete their indentation. A row that continues a join follows it. | — | D | `hash_map(` / `"name", name,` -> `Person(name, age)` (rust); `linear-gradient(` rows (css); `);` joined (java) | `text/new_line_breaks.rs` |
| 6.6 | A line continuation whose rows were joined is an edit. | `\` D | `\` and its blanks D | `record \` / `name "$1" \` -> `item "$1" "$2"` (bash); `\ 'title', ..` (vim) | `render_options.rs` `joined_continuations` |
| 6.7 | A first row moved with its block paints its indentation too. | — | M | `<h2>` moved into a new `<section>` (html) | `render_options.rs` `indentation_of_a_moved_block` |

## Which rules the ground-truth invariants check

The invariants (`src/test/helper/human_mapping/invariants.rs`, numbered in its module doc) check
each fixture's human data against itself. Where a rule holds across the corpus closely enough to
be checked, it is an invariant, and fixtures painted before this standard record their breaks as
known violations in their stubs. As of 2026-12-22, 40-42 added 2026-12-28 (counts over every fixture with a painting;
"old" means not a settings example):

| Rule | Invariant | Status |
|---|---|---|
| 3.1, 3.4 (`Extended`) | **37** `kept_text_between_edits_is_moved` | New. Holds in every settings example. 17 old fixtures break it 51 times; rows wider than 120 bytes are not judged, since the renderer stops there too (`MAX_ROW_FOR_MOVES_BETWEEN`). The changeset `go-three-files-nothing-crossing` breaks it once (`Pop() string` -> `Pop() (string, bool)` leaves `string` unpainted) and has no known-violation count. |
| 2.3 | **38** `digit_runs_are_painted_whole` | New. A run that changed length is painted whole in every painting (19 of 19 in the corpus). Under `Minimal`, a run of the same length keeps the digits both sides share at an end: 4 of 4 settings cases. Old fixtures break it 6 times in 4 fixtures (`2021` -> `2023`, `13` -> `16`, `216` -> `208`, `88` -> `80`, `04` -> `09`, `23333` -> `20000`). |
| 5.5 (`Extended`) | **39** `list_heads_take_their_blank` | New. 11 of 11 in settings, 2 of 4 in old fixtures. Under `Minimal` the blank stays unpainted (12 and 17), which 30 already holds. |
| 5.3, blank after (`Extended`) | **40** `blanks_after_added_words_stay` | New (2026-12-28). Holds in every painting: 0 violations in the corpus. Literals and comments are left to 31 (rule 2.8). |
| 5.1, first-on-row half (`Extended`) | **41** `member_dots_wait_for_earlier_paint` | New (2026-12-28). 114 of 118 corpus cases; 4 known violations in 2 old fixtures (`rust-tursodatabase-turso-unwrap-to-expect`, `swift-swiftlang-swift-actual-logic-change`). |
| 2.6, 2.9 | **42** `sigils_stay_when_their_names_change` | New (2026-12-28). `#` and `${`/`}` are read from the painting's entries (an update whose spans are a colour, or an interpolation, on both sides), so a value replaced by a colour is not judged. 1 known violation (`css-wordpress-wordpress-change-simple-values-to-vars`); no corpus case of 2.9 outside the settings examples. |
| 4.1 | 3 `delimiter_pairs_agree` | Covered. |
| 4.3 | 25, 26 (terminators) | Covered. |
| 2.1, 2.2, 2.4, 2.5, 2.7, 2.8, 2.10, 2.11 (`Extended`) | 31 `changed_parts_are_painted_whole`, 16 (identifier updates by preset), 19 (tokens whole) | Covered for identifiers (16) and for words in comments and literals (31); 31 does not judge other code tokens, which is why 2.6 and 2.9 got 42. |
| 2.12 | 12 `edited_leaves_are_painted` | Partly: 12 asks for paint on one side, the rule says which. |
| 5.2-5.4, 5.6 (`Extended`) | 5 (no unpainted whitespace between painted pieces), 30 (spaces before edits follow their count) | Covered. Lone paintings are exempt. 30 lines rows up by a line diff, so a row whose identical twin anchors elsewhere is not judged (`java-defects4j-cli-22-posixparser` before row 146 leaves the blank before a deleted ` if (..)`). 30 allows both answers where the other side has a move in the slot; the settings take the blank (3 of 3), old fixtures mostly leave it (16 of 22). |
| 5.7 | Structural: a `Match` pairs whole spans. | Nothing to check. |
| 6.1 | 36 `block_openers_paint_their_indentation` | Covered. |
| 6.2, 3.6, 3.7 | 32 `reindented_lines_paint_their_indentation_change` | Covered. |
| 6.3-6.5, `Minimal` side | 6 (`Minimal` never paints leading whitespace) | Covered. |
| 5.1, rest | None | The `.` joining after earlier paint has 4 corpus cases (all agree), too few to check. The blank part depends on what the earlier paint is and on the partner's side, which needs the tree. |
| 6.3-6.5, `Extended` side | None | Folded rows paint their indentation in all 68 settings cases, but finding a fold needs an alignment the human data does not give byte for byte. In old fixtures the heuristic splits 27/25, mostly on reflowed comments that are not folds. |
| 6.6 | None | 4 of 4 settings and 5 of 6 old cases paint the `\`; too few to judge. |
| 1.x | None | Node pairing. The invariants read the mapping only where the painting depends on it (14, 15, 33). |

## Open conflicts

These are cases where the settings examples paint the same shape two ways, or a rule is not
implemented yet. As of 2026-12-22:

- **Blank before a changed bracket after a move.** `my @lengths = (` -> `my $lengths = [` gives
  the blank to the move (perl, after the 2026-12-22 repaint), consistent with `const range = {` ->
  `.. = [` (typescript).
- **`to read` -> `unread`** (python). The human deletes `to` and inserts `un` (`Minimal`), or
  deletes ` to` and updates ` read` (`Extended`). omnidiff updates `to` -> `un`, and needs a
  word-aligned split inside one changed string piece.
- **css node mapping**: `entries` store five changed values (and one declaration) as `identical`,
  from an older solver. The painting says update, which is right.
