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

use crate::code::Language;

/// Returns the language for a given path.
pub fn language_for_path(path: &std::path::Path) -> Option<Language> {
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    if ext == "test" {
        // Fixtures are named `before.py.test`; opening one directly still detects Python.
        return language_for_path(std::path::Path::new(path.file_stem()?));
    }
    language_for_extension(ext.as_str())
}

/// Refines [`language_for_path`]'s extension-derived guess by peeking at `content`, for the one
/// collision where a content check is cheap, unambiguous, and worth it: `.ts` is TypeScript in the
/// overwhelming majority of cases, but Qt Linguist also uses `.ts` for its XML translation-source
/// files (`<?xml version="1.0"?><!DOCTYPE TS>...`) - a real, recurring collision (any Qt-based
/// project), not a one-off. Unlike a fuzzy content heuristic, this one is safe to apply
/// unconditionally: a file starting with an XML declaration cannot also be valid TypeScript, so
/// there is no genuine TypeScript source this could misclassify.
///
/// Every other extension collision this project has hit in practice (e.g. `.r` used by one
/// project's C runtime files instead of R) has been a one-off, single-repository convention rather
/// than a recurring pattern, so it's handled by rejecting that one corpus sample rather than by a
/// general content heuristic here - see `sample.csv`'s REJECTED rows and the "language detection"
/// discussion this function came out of.
///
/// Callers that already have the file's content in hand (e.g. [`crate::code::Code::from_file`],
/// which reads the whole file before determining its language anyway) should prefer this over
/// [`language_for_path`] - it can only ever be as good or better, never worse, and costs nothing
/// beyond a `starts_with` check. Callers that only have a path, or where reading content first would
/// add real I/O cost against a large corpus (e.g. `sample_test_diffs`'s commit-delta walk, which
/// checks extension before ever touching a blob), should keep using `language_for_path` alone.
///
/// The second check is the same kind, the other way round: an extension in
/// [`XML_FORMAT_EXTENSIONS`] (`.config`, `.props`, `.policy`) whose content does not open with markup
/// is not XML, whatever its name says, and is diffed as plain text rather than parsed into errors.
pub fn language_for_path_and_content(path: &std::path::Path, content: &str) -> Option<Language> {
    let guess = language_for_path(path)?;
    if guess == Language::TypeScript && looks_like_xml(content) {
        return Some(Language::XML);
    }
    if guess == Language::XML && is_xml_format(path) && !looks_like_markup(content) {
        return None;
    }
    Some(guess)
}

/// True if `path`'s extension is one of [`XML_FORMAT_EXTENSIONS`].
fn is_xml_format(path: &std::path::Path) -> bool {
    let path = match path.extension() {
        Some(ext) if ext.eq_ignore_ascii_case("test") => {
            std::path::Path::new(path.file_stem().unwrap_or_default())
        }
        _ => path,
    };
    path.extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .is_some_and(|ext| XML_FORMAT_EXTENSIONS.contains(&ext.as_str()))
}

/// True if `content` opens with markup - `<`, after a UTF-8 BOM and whitespace - as every XML
/// document does, declaration or not.
fn looks_like_markup(content: &str) -> bool {
    content
        .trim_start_matches('\u{feff}')
        .trim_start()
        .starts_with('<')
}

/// True if `content` opens with an XML declaration, ignoring a leading UTF-8 BOM and whitespace.
/// Not narrowed to Qt Linguist's `<!DOCTYPE TS>`: any XML named `.ts` is not TypeScript.
fn looks_like_xml(content: &str) -> bool {
    content
        .trim_start_matches('\u{feff}')
        .trim_start()
        .starts_with("<?xml")
}

/// XML vocabularies with an extension of their own, diffed with the XML grammar. Each is in the
/// change census (`research/data/corpus_stats/change_census.csv`: `.svg` alone is 137k changes in
/// 263 repositories, Qt `.ui` 163 repositories, `.vcxproj` 139) or a well-known XML format.
///
/// Only the grammar follows the extension. [`super::tip`] still files these by what they hold (an
/// SVG is an image, a `.vcxproj` a build file), not as code, and a file whose content is not markup
/// stays plain text (see [`language_for_path_and_content`]): `.config` and `.policy` are not always
/// XML.
pub const XML_FORMAT_EXTENSIONS: &[&str] = &[
    "svg",
    "glif",
    "plist",
    "ui",
    "qrc",
    "glade",
    "xib",
    "storyboard",
    "xaml",
    "vcxproj",
    "filters",
    "csproj",
    "fsproj",
    "vbproj",
    "props",
    "targets",
    "nuspec",
    "resx",
    "wxs",
    "iml",
    "manifest",
    "config",
    "policy",
    "xsd",
    "xsl",
    "xslt",
    "xlf",
    "xliff",
    "kml",
    "gpx",
    "rss",
    "atom",
    "graphml",
    "dae",
];

/// Every file extension OmniDiff recognises, lower-cased, and the language it means. The one
/// table behind [`language_for_extension`] and the language list in `docs/README.md`.
pub const EXTENSIONS: &[(&[&str], Language)] = &[
    (&["bash", "sh"], Language::ShellScript),
    (&["bazel"], Language::Bazel),
    (&["c", "h"], Language::C),
    (&["cc", "cpp", "cxx", "hpp", "hh", "hxx"], Language::CPP),
    (&["cs"], Language::CSharp),
    (&["css", "scss"], Language::CSS),
    (&["dart"], Language::Dart),
    (&["el"], Language::Lisp),
    (&["go"], Language::Go),
    (&["html", "htm"], Language::HTML),
    (&["java"], Language::Java),
    (&["js", "mjs", "cjs", "jsx"], Language::JavaScript),
    (&["json"], Language::JSON),
    (&["kt"], Language::Kotlin),
    (&["lua"], Language::LUA),
    (&["md", "markdown"], Language::MarkDown),
    (&["php"], Language::PHP),
    (&["pl", "pm"], Language::Perl),
    (&["proto"], Language::ProtoBuf),
    (&["py", "pyi", "pyw"], Language::Python),
    (&["r"], Language::R),
    (&["rb"], Language::Ruby),
    (&["rs"], Language::Rust),
    (&["scala"], Language::Scala),
    (&["sql"], Language::SQL),
    (&["swift"], Language::Swift),
    (&["ts", "mts", "cts"], Language::TypeScript),
    (&["tsx"], Language::TSX),
    (&["vim"], Language::Vimscript),
    (&["vue"], Language::Vue),
    (&["yaml", "yml"], Language::YAML),
    (&["xml", "xht", "xhtml"], Language::XML),
    (XML_FORMAT_EXTENSIONS, Language::XML),
];

/// The language `ext` (lower-cased, no dot) most likely means; some extensions are shared, so this
/// is the likeliest reading, not a certainty.
pub fn language_for_extension(ext: &str) -> Option<Language> {
    EXTENSIONS
        .iter()
        .find(|(extensions, _)| extensions.contains(&ext))
        .map(|(_, language)| *language)
}

/// The language's name in `--mode json` output, which editor integrations read, so it must not
/// change when a variant is renamed. These are the variant names as of 0.1.0, spelled out.
pub fn stable_name(language: Language) -> &'static str {
    match language {
        Language::Unknown => "Unknown",
        Language::Bazel => "Bazel",
        Language::C => "C",
        Language::CPP => "CPP",
        Language::CSS => "CSS",
        Language::CSharp => "CSharp",
        Language::Dart => "Dart",
        Language::Go => "Go",
        Language::HTML => "HTML",
        Language::JSON => "JSON",
        Language::Java => "Java",
        Language::JavaScript => "JavaScript",
        Language::Kotlin => "Kotlin",
        Language::LUA => "LUA",
        Language::Lisp => "Lisp",
        Language::MarkDown => "MarkDown",
        Language::PHP => "PHP",
        Language::Perl => "Perl",
        Language::ProtoBuf => "ProtoBuf",
        Language::Python => "Python",
        Language::R => "R",
        Language::Ruby => "Ruby",
        Language::Rust => "Rust",
        Language::SQL => "SQL",
        Language::Scala => "Scala",
        Language::ShellScript => "ShellScript",
        Language::Swift => "Swift",
        Language::TSX => "TSX",
        Language::TypeScript => "TypeScript",
        Language::Vimscript => "Vimscript",
        Language::Vue => "Vue",
        Language::XML => "XML",
        Language::YAML => "YAML",
    }
}

/// The language [`stable_name`] spells `name`, for files that store one (a human mapping's
/// embedded layers).
pub fn from_stable_name(name: &str) -> Option<Language> {
    use strum::IntoEnumIterator;
    Language::iter().find(|language| stable_name(*language) == name)
}

/// The language's name as a person writes it, where the variant name is not that.
pub fn human_name(language: Language) -> String {
    match language {
        Language::CPP => "C++".into(),
        Language::CSharp => "C#".into(),
        Language::LUA => "Lua".into(),
        Language::MarkDown => "Markdown".into(),
        Language::ProtoBuf => "Protocol Buffers".into(),
        Language::ShellScript => "Shell (Bash)".into(),
        Language::Lisp => "Emacs Lisp".into(),
        other => other.to_string(),
    }
}

/// Whether a tree of `language` is only used when it parses without errors; otherwise the file is
/// diffed as plain text, as if there were no grammar.
///
/// SQL's dialects differ more than one grammar covers: of 7,055 corpus `.sql` files, the best grammar
/// (`tree-sitter-sequel`) parsed 37% without errors, and left about a third of the bytes inside
/// `ERROR` nodes, which tend to swallow the rest of a file. A diff over such a tree is worse than the
/// line diff it replaces, so a SQL file that does not parse cleanly keeps the line diff.
///
/// Vue (`tree-sitter-vue-next`) parsed all 20 of the corpus's `.vue` sides without errors, but 20
/// sides is too few to show how it recovers, and a Vue `ERROR` node can take a whole template with
/// it; until the corpus shows otherwise it is gated the same way, so a file it does not cover keeps
/// the line diff.
/// The other grammars parse nearly all of their corpus files and recover locally from the rest.
pub fn requires_clean_parse(language: Language) -> bool {
    language == Language::SQL || language == Language::Vue
}

/// Whether a line's indentation is part of the program's meaning: in Python, re-indenting a line
/// moves it into or out of a block, and in YAML into or out of a mapping or sequence. A change of
/// indentation there is a change of code, so even the `Minimal` reading shows it. Another
/// offside-rule language joins here once its paintings read it the same way.
pub fn indentation_is_syntax(language: Language) -> bool {
    matches!(language, Language::Python | Language::YAML)
}

/// The most nodes (root included, anonymous ones too) a side's tree may have and still be diffed
/// structurally; a bigger tree is dropped and the file diffed as plain text, as if there were no
/// grammar. Why this value is in the `code` module doc.
pub const MAX_AST_NODES: usize = 300_000;

/// The cap [`parse_tree`] applies, [`MAX_AST_NODES`] unless a tool that measures the engine
/// itself on huge inputs (a robustness run) raises it. Process-wide.
pub static AST_NODE_CAP: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(MAX_AST_NODES);

/// Whether `tree`'s root spans every byte of `contents` that is not whitespace (a leading byte-order
/// mark counts as whitespace).
///
/// A diff reads the tree, not the text: what lies outside the root belongs to no node, is never
/// compared, and every change there goes unreported. A grammar's scanner that loses its place
/// does this - tree-sitter-yaml 0.7.2 kept its row in an `int16_t`, so a document past 32,768
/// lines ended its tree at that row and a change below it gave an empty diff (issue #114). A tree
/// that does not cover its file is dropped, and the pair diffed as plain text.
pub fn covers_contents(tree: &tree_sitter::Tree, contents: &str) -> bool {
    let root = tree.root_node();
    let blank = |text: Option<&str>| {
        text.is_some_and(|text| text.trim_start_matches('\u{feff}').trim().is_empty())
    };
    blank(contents.get(..root.start_byte())) && blank(contents.get(root.end_byte()..))
}

/// `contents` parsed with `parser`, already set to `language`'s grammar; `None` when the parse fails,
/// [`requires_clean_parse`] rejects the tree, the tree does not [cover](covers_contents) the
/// contents, or it has more than [`AST_NODE_CAP`] nodes.
pub fn parse_tree(
    parser: &mut tree_sitter::Parser,
    contents: &str,
    language: Language,
) -> Option<tree_sitter::Tree> {
    let tree = parser.parse(contents, None)?;
    if requires_clean_parse(language) && tree.root_node().has_error() {
        return None;
    }
    if !covers_contents(&tree, contents) {
        return None;
    }
    // `descendant_count` is stored in the tree, so this costs nothing.
    if tree.root_node().descendant_count() > AST_NODE_CAP.load(std::sync::atomic::Ordering::Relaxed)
    {
        return None;
    }
    Some(tree)
}

/// The languages in the "Supported content" section of `docs/README.md`, generated so they
/// cannot drift from this file: one table of the languages with a grammar, and the extensions that are recognised
/// but diffed as plain text because no grammar is compiled in.
pub fn supported_languages_markdown() -> String {
    use strum::IntoEnumIterator;

    let extensions_of = |language: Language| -> String {
        EXTENSIONS
            .iter()
            .filter(|(_, candidate)| *candidate == language)
            .flat_map(|(extensions, _)| extensions.iter())
            .map(|extension| format!("`.{extension}`"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut with_grammar: Vec<Language> = Vec::new();
    let mut plain_text: Vec<Language> = Vec::new();
    for language in Language::iter().filter(|language| *language != Language::Unknown) {
        if to_treesitter(&language).is_some() {
            with_grammar.push(language);
        } else {
            plain_text.push(language);
        }
    }
    with_grammar.sort_by_key(|language| human_name(*language).to_lowercase());
    plain_text.sort_by_key(|language| human_name(*language).to_lowercase());

    let mut out = String::new();
    out.push_str(&format!(
        "{} languages are parsed with a tree-sitter grammar and diffed structurally:\n\n",
        with_grammar.len()
    ));
    out.push_str("| Language | File extensions |\n|---|---|\n");
    for language in &with_grammar {
        out.push_str(&format!(
            "| {} | {} |\n",
            human_name(*language),
            extensions_of(*language)
        ));
    }
    out.push_str(
        "\nRecognised by extension but diffed as plain text, since no grammar is compiled in: ",
    );
    out.push_str(
        &plain_text
            .iter()
            .map(|language| format!("{} ({})", human_name(*language), extensions_of(*language)))
            .collect::<Vec<_>>()
            .join(", "),
    );
    out.push_str(".\n");
    out
}

pub fn to_treesitter(language: &Language) -> Option<tree_sitter::Language> {
    match language {
        // alphabetically sorted
        Language::C => Some(tree_sitter_c::LANGUAGE.into()),
        Language::CPP => Some(tree_sitter_cpp::LANGUAGE.into()),
        Language::CSS => Some(tree_sitter_css::LANGUAGE.into()),
        Language::CSharp => Some(tree_sitter_c_sharp::LANGUAGE.into()),
        Language::Go => Some(tree_sitter_go::LANGUAGE.into()),
        Language::HTML => Some(tree_sitter_html::LANGUAGE.into()),
        Language::JSON => Some(tree_sitter_json::LANGUAGE.into()),
        Language::Java => Some(tree_sitter_java::LANGUAGE.into()),
        Language::JavaScript => Some(tree_sitter_javascript::LANGUAGE.into()),
        Language::Kotlin => Some(tree_sitter_kotlin_ng::LANGUAGE.into()),
        Language::LUA => Some(tree_sitter_lua::LANGUAGE.into()),
        Language::PHP => Some(tree_sitter_php::LANGUAGE_PHP.into()),
        Language::Perl => Some(ts_parser_perl::LANGUAGE.into()),
        Language::Python => Some(tree_sitter_python::LANGUAGE.into()),
        Language::R => Some(tree_sitter_r::LANGUAGE.into()),
        Language::Ruby => Some(tree_sitter_ruby::LANGUAGE.into()),
        Language::Rust => Some(tree_sitter_rust::LANGUAGE.into()),
        Language::Scala => Some(tree_sitter_scala::LANGUAGE.into()),
        Language::SQL => Some(tree_sitter_sequel::LANGUAGE.into()),
        Language::ShellScript => Some(tree_sitter_bash::LANGUAGE.into()),
        Language::Swift => Some(tree_sitter_swift::LANGUAGE.into()),
        Language::TSX => Some(tree_sitter_typescript::LANGUAGE_TSX.into()),
        Language::TypeScript => Some(tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()),
        Language::Vimscript => Some(tree_sitter_vim::language()),
        Language::Vue => Some(tree_sitter_vue_next::LANGUAGE.into()),
        Language::YAML => Some(crate::code::yaml::LANGUAGE.into()),
        Language::XML => Some(tree_sitter_xml::LANGUAGE_XML.into()),
        // Bazel, Dart, MarkDown, ProtoBuf and Lisp are not supported at this time.
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_for_invalid_extensions() {
        assert!(language_for_extension("").is_none());
        assert!(language_for_extension("invalid_extension_for_test").is_none());
    }

    #[test]
    fn language_for_valid_extensions() {
        // C and C++ share header file extensions. We default to C.
        assert_eq!(language_for_extension("h"), Some(Language::C));
        assert_eq!(language_for_extension("hpp"), Some(Language::CPP));
    }

    #[test]
    fn language_for_path_strips_test_suffix() {
        assert_eq!(
            language_for_path(std::path::Path::new("before.py.test")),
            Some(Language::Python)
        );
        assert_eq!(
            language_for_path(std::path::Path::new("foo.rs.test")),
            Some(Language::Rust)
        );
        // No inner extension to fall back to.
        assert_eq!(language_for_path(std::path::Path::new("foo.test")), None);
    }

    #[test]
    fn xml_formats_are_diffed_with_the_xml_grammar() {
        for name in [
            "logo.svg",
            "App.vcxproj",
            "Info.plist",
            "dialog.ui",
            "a.glif",
            "before.svg.test",
        ] {
            assert_eq!(
                language_for_path_and_content(std::path::Path::new(name), "\u{feff}\n  <root/>"),
                Some(Language::XML),
                "{name}"
            );
        }
    }

    #[test]
    fn an_xml_format_whose_content_is_not_markup_stays_plain_text() {
        // `.config` and `.policy` name non-XML files too; their content decides.
        assert_eq!(
            language_for_path_and_content(std::path::Path::new("app.config"), "key = value\n"),
            None
        );
        assert_eq!(
            language_for_path_and_content(std::path::Path::new("app.config"), "<configuration/>"),
            Some(Language::XML)
        );
        // Plain `.xml` keeps no such check: it is XML by name, and a broken one is still XML.
        assert_eq!(
            language_for_path_and_content(std::path::Path::new("a.xml"), "not markup"),
            Some(Language::XML)
        );
    }

    #[test]
    fn ts_extension_with_xml_content_is_qt_linguist_not_typescript() {
        let qt_linguist = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE TS>\n<TS version=\"2.1\">\n</TS>\n";
        assert_eq!(
            language_for_path_and_content(
                std::path::Path::new("translations/app_de.ts"),
                qt_linguist
            ),
            Some(Language::XML)
        );
        // A leading UTF-8 BOM or whitespace before the declaration shouldn't defeat the sniff.
        assert_eq!(
            language_for_path_and_content(
                std::path::Path::new("app.ts"),
                "\u{feff}  \n<?xml version=\"1.0\"?><TS></TS>"
            ),
            Some(Language::XML)
        );
    }

    #[test]
    fn ts_extension_with_ts_content_is_still_typescript() {
        assert_eq!(
            language_for_path_and_content(
                std::path::Path::new("app.ts"),
                "export function greet(name: string): string {\n    return `hi ${name}`;\n}\n"
            ),
            Some(Language::TypeScript)
        );
        assert_eq!(
            language_for_path_and_content(std::path::Path::new("app.ts"), ""),
            Some(Language::TypeScript)
        );
    }

    #[test]
    fn a_tree_must_cover_every_non_blank_byte() {
        let parse = |text: &str| {
            let mut parser = tree_sitter::Parser::new();
            parser
                .set_language(&to_treesitter(&Language::Rust).unwrap())
                .unwrap();
            parser.parse(text, None).unwrap()
        };
        let text = "\u{feff}\n  fn main() {}\n\n";
        assert!(covers_contents(&parse(text), text));
        // The same tree held against more text than it was parsed from: the tail is in no node.
        let tree = parse("fn main() {}\n");
        assert!(covers_contents(&tree, "fn main() {}\n   \n"));
        assert!(!covers_contents(&tree, "fn main() {}\nfn lost() {}\n"));
        assert!(!covers_contents(&tree, "fn"));
    }

    /// tree-sitter-yaml 0.7.2 kept its row in an `int16_t`: past row 32,767 it lost its place, the
    /// tree ended there, and a change below it went unreported (issue #114). The vendored scanner
    /// (`build.rs`) keeps rows in an `int32_t`. 33,000 one-line mappings stay under the node cap,
    /// so the tree is the one a diff reads.
    #[test]
    fn a_yaml_document_past_32768_rows_parses_to_its_end() {
        let text: String = (0..33_000).map(|i| format!("k{i}: {i}\n")).collect();
        let tree = crate::code::Code::from_string(&text, &Language::YAML)
            .ast
            .expect("kept: clean, covering, under the node cap");
        assert!(!tree.root_node().has_error());
        assert_eq!(tree.root_node().end_position().row, 33_000);
    }

    /// tree-sitter-yaml 0.7.2 wrote past tree-sitter's 1,024-byte scanner state at about 250 nested
    /// mappings, which aborts the process on tree-sitter's own assertion: this test dies rather
    /// than fails if it comes back.
    #[test]
    fn deeply_nested_yaml_parses_without_aborting() {
        let depth = 400;
        let mut text: String = (0..depth)
            .map(|i| format!("{}k{i}:\n", " ".repeat(i)))
            .collect();
        text.push_str(&format!("{}v: 1\n", " ".repeat(depth)));
        assert!(
            crate::code::Code::from_string(&text, &Language::YAML)
                .ast
                .is_some()
        );
    }

    #[test]
    fn a_sql_tree_is_kept_only_when_it_parses_cleanly() {
        let parsed = |text: &str| crate::code::Code::from_string(text, &Language::SQL).ast;
        let tree = parsed("CREATE VIEW adults AS SELECT id FROM users WHERE age >= 18;\n")
            .expect("a clean parse keeps its tree");
        assert_eq!(tree.root_node().kind(), "program");
        assert!(parsed("SELEC id FROM users;\n").is_none());
        // Every other grammar keeps its tree with errors in it.
        assert!(
            crate::code::Code::from_string("fn main( {\n", &Language::Rust)
                .ast
                .is_some_and(|tree| tree.root_node().has_error())
        );
    }

    #[test]
    fn xml_content_sniff_is_scoped_to_ts_extension() {
        // Qt Linguist only uses `.ts`, so the sniff must not touch `.tsx`.
        assert_eq!(
            language_for_path_and_content(
                std::path::Path::new("app.tsx"),
                "<?xml version=\"1.0\"?>"
            ),
            Some(Language::TSX)
        );
        assert_eq!(
            language_for_path_and_content(
                std::path::Path::new("app.rs"),
                "<?xml version=\"1.0\"?>"
            ),
            Some(Language::Rust)
        );
    }

    /// The language section of `docs/README.md` is this file's output between two HTML comment
    /// markers, so adding a grammar or an extension without updating it fails here, with the
    /// text to paste.
    #[test]
    fn the_readme_lists_exactly_the_supported_languages() {
        let readme = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/README.md"),
        )
        .expect("docs/README.md in the repository")
        // git's Windows autocrlf default checks the README out with CRLF.
        .replace("\r\n", "\n");
        let start = "<!-- languages:start -->\n";
        let end = "<!-- languages:end -->";
        let from = readme
            .find(start)
            .expect("README has the languages:start marker")
            + start.len();
        let to = readme[from..]
            .find(end)
            .expect("README has the languages:end marker")
            + from;
        let expected = supported_languages_markdown();
        assert_eq!(
            readme[from..to].trim_end(),
            expected.trim_end(),
            "docs/README.md's language section is stale; paste this between the markers:\n\n{expected}"
        );
    }

    /// `--mode json`'s `language` values are a published contract; this pins every one, so a
    /// variant rename cannot change the output.
    #[test]
    fn the_json_language_names_are_the_0_1_0_spellings() {
        use strum::IntoEnumIterator;
        let names: Vec<&str> = Language::iter().map(stable_name).collect();
        assert_eq!(
            names,
            [
                "Unknown",
                "Bazel",
                "C",
                "CPP",
                "CSS",
                "CSharp",
                "Dart",
                "Go",
                "HTML",
                "JSON",
                "Java",
                "JavaScript",
                "Kotlin",
                "LUA",
                "Lisp",
                "MarkDown",
                "PHP",
                "Perl",
                "ProtoBuf",
                "Python",
                "R",
                "Ruby",
                "Rust",
                "SQL",
                "Scala",
                "ShellScript",
                "Swift",
                "TSX",
                "TypeScript",
                "Vimscript",
                "Vue",
                "XML",
                "YAML",
            ]
        );
    }

    #[test]
    fn every_extension_maps_to_exactly_one_language() {
        let mut seen = std::collections::HashSet::new();
        for (extensions, _) in EXTENSIONS {
            for extension in *extensions {
                assert!(
                    seen.insert(*extension),
                    "extension {extension} is listed twice"
                );
                assert_eq!(*extension, extension.to_ascii_lowercase(), "{extension}");
            }
        }
    }
}
