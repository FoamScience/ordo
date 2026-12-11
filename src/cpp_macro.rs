//! Attribute macros before a qualified c++ return type
//! (`KOKKOS_FUNCTION std::size_t f()`). tree-sitter-cpp reads such a macro as
//! the return type and `std::size_t f` as one name; in a class body its
//! recovery swallows the rest of the file. `lang::parse` reparses a c++ file
//! with errors once with these macros blanked, byte offsets kept. anagnosis
//! units/cpp_macros.py applies the same rule, and both suites check it against
//! the shared tests/fixtures/cpp_macro_blank.json.
//!
//! A macro exporting a class (`class API Foo final : public B { … }`) makes
//! tree-sitter read a function `Foo` returning `class API`, or a declaration
//! with errors; a head `#ifdef` splits in two reads as ERRORs that can take
//! the rest of the file. A macro standing alone before an access specifier
//! (`Q_OBJECT` then `public:`) makes it read a member `public`. `lang::parse`
//! reparses such a file with those macros blanked, and a split head with its
//! `#else` alternative and the directives blanked too.

use crate::cpp_code;
use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::OnceLock;
use tree_sitter::{Node, Tree};

/// anagnosis units/cpp_macros.py's `_CPP_MACRO` behind the `(?-u)` byte-mode
/// flag. Group 1 is the macro, groups 2 and 3 the last segment of a
/// qualified type before and after its `<…>`, group 4 the declared name,
/// group 5 the name of a constructor with an initializer list; a destructor
/// has neither.
const CPP_MACRO: &str = concat!(
    r"(?-u)([A-Z][A-Z0-9_]{1,63}|[A-Z][A-Za-z0-9_]{0,62}_[A-Z0-9_]{0,62}[A-Z0-9])[ \t\r\n]+",
    r"(?:(?:static|inline|constexpr|consteval|constinit|const|volatile|virtual|explicit|friend|extern|mutable|typename|__host__|__device__|__forceinline__)[ \t\r\n]+)*",
    r"(?:(?:(?:::)?[A-Za-z_][A-Za-z0-9_]*(?:[ \t\r\n]*::[ \t\r\n]*([A-Za-z_][A-Za-z0-9_]*))+",
    r"(?:[ \t\r\n]*<[^;{}]{0,256}>(?:[ \t\r\n]*::[ \t\r\n]*([A-Za-z_][A-Za-z0-9_]*))*)?",
    r"|(?:(?:signed|unsigned|short|long)[ \t\r\n]+)*(?:void|bool|char|char8_t|char16_t|char32_t|wchar_t|short|int|long|float|double|auto|signed|unsigned))",
    r"(?:[ \t\r\n*&]+(?:const|volatile))*[ \t\r\n*&]+([A-Za-z_][A-Za-z0-9_]*)",
    r"|~[ \t\r\n]*[A-Za-z_][A-Za-z0-9_]*[ \t\r\n]*\(",
    r"|([A-Za-z_][A-Za-z0-9_]*)[ \t\r\n]*\([^;{}?]{0,256}?\)[ \t\r\n]*(?:noexcept[ \t\r\n]*)?:[ \t\r\n]*[A-Za-z_])",
);

/// A name in group 4 that only qualifies a member: `UINT C::f const;`
/// declares no function.
const NOT_A_NAME: &[&[u8]] = &[b"const", b"volatile", b"noexcept", b"override", b"final"];

/// The tree to keep for a c++ file whose first parse has errors: a parse of
/// it with `blank` applied, unless nothing was blanked, that parse fails, or
/// it has more ERROR and MISSING nodes than `first`.
pub(crate) fn reparse(
    first: Tree,
    content: &str,
    parse: impl FnOnce(&str) -> Option<Tree>,
) -> Tree {
    match blank(content).and_then(|b| parse(&b)) {
        Some(second) if error_count(&second) <= error_count(&first) => second,
        _ => first,
    }
}

/// The tree to keep for a c++ file, and the text it parsed: `first`, unless
/// it misreads a class through a macro (see `export_macros`); then a parse with
/// those macros blanked, unless that parse fails or has more ERROR and
/// MISSING nodes.
pub(crate) fn unexport<'c>(
    first: Tree,
    content: &'c str,
    parse: impl FnOnce(&str) -> Option<Tree>,
) -> (Tree, Cow<'c, str>) {
    let mut macros = export_macros(first.root_node(), content.as_bytes());
    if first.root_node().has_error() {
        macros.extend(split_heads(first.root_node(), content));
    }
    if macros.is_empty() {
        return (first, Cow::Borrowed(content));
    }
    let mut out = content.as_bytes().to_vec();
    for m in macros {
        // line breaks stay, so every row after a blanked range keeps its number
        out[m]
            .iter_mut()
            .filter(|b| !matches!(b, b'\n' | b'\r'))
            .for_each(|b| *b = b' ');
    }
    let Ok(blanked) = String::from_utf8(out) else {
        return (first, Cow::Borrowed(content));
    };
    // a tie takes the reparse: `class API Foo { … }` misreads with no error
    match parse(&blanked) {
        Some(second) if error_count(&second) <= error_count(&first) => {
            (second, Cow::Owned(blanked))
        }
        _ => (first, Cow::Borrowed(content)),
    }
}

/// Where a class can be defined: the walk for exported classes descends
/// only through these, and through the body of an exported class read as a
/// function, never a real function's.
const HOLDERS: &[&str] = &[
    "translation_unit",
    "namespace_definition",
    "declaration_list",
    "linkage_specification",
    "template_declaration",
    "class_specifier",
    "struct_specifier",
    "union_specifier",
    "field_declaration_list",
    "preproc_if",
    "preproc_ifdef",
    "preproc_else",
    "preproc_elif",
    "preproc_elifdef",
];

/// The byte ranges of the macros in `class API Foo …` under `root`, and of
/// a `Q_OBJECT` read as the type of a member `public`. A class with an empty
/// body or none (`class API Foo;`) reads like a variable (`struct POINT p;`),
/// so its macro is blanked only when the file exports another class through
/// it, or when it is spelled like an export macro (`API`, `GEO_API`,
/// `FOAM_EXPORT`, `MY_DLL`).
fn export_macros(root: Node, src: &[u8]) -> Vec<std::ops::Range<usize>> {
    let mut sure = vec![];
    let mut maybe = vec![];
    let mut todo = vec![root];
    while let Some(n) = todo.pop() {
        let mut cur = n.walk();
        for c in n.named_children(&mut cur) {
            sure.extend(access_macro(c, src).map(|m| m.byte_range()));
            match export_macro(c) {
                Some((m, true)) => {
                    sure.push(m.byte_range());
                    todo.extend(c.child_by_field_name("body"));
                }
                Some((m, false)) => maybe.push(m.byte_range()),
                None => {}
            }
            if HOLDERS.contains(&c.kind()) {
                todo.push(c);
            }
        }
    }
    let seen: HashSet<&[u8]> = sure.iter().map(|r| &src[r.clone()]).collect();
    sure.extend(
        maybe
            .into_iter()
            .filter(|r| seen.contains(&src[r.clone()]) || export_spelling(&src[r.clone()])),
    );
    sure
}

/// `API` when `n` is how tree-sitter reads `class API Foo …`, a body-less
/// `class API` typing `Foo`, and whether only an exported class reads so:
/// - a function `Foo` (`Foo<T>` after a template's bases) with the class
///   body for its own; `struct stat f() { … }` has a function declarator;
/// - a declaration or member of `Foo` braced by the class body, with an
///   ERROR or a bitfield where `final` or the bases stand, which no
///   variable has (`struct X y int z;` and `struct X y = 3 +;` are not
///   braced);
/// - not only: the same with an empty body and nothing between, or no body
///   at all, as `struct timespec t{};` and `struct stat s;` read. The walk
///   never enters a function's body.
fn export_macro(n: Node) -> Option<(Node, bool)> {
    let ty = n.child_by_field_name("type").filter(|t| {
        matches!(
            t.kind(),
            "class_specifier" | "struct_specifier" | "union_specifier"
        ) && t.child_by_field_name("body").is_none()
    })?;
    let name = ty
        .child_by_field_name("name")
        .filter(|m| m.kind() == "type_identifier")?;
    let decl = n.child_by_field_name("declarator")?;
    let mut cur = n.walk();
    let bitfield = n.children(&mut cur).any(|c| c.kind() == "bitfield_clause");
    let error = n.children(&mut cur).any(|c| c.is_error());
    let sure = match n.kind() {
        "function_definition" => matches!(
            decl.kind(),
            "identifier" | "field_identifier" | "template_function"
        )
        .then_some(true),
        "declaration" | "field_declaration" if bitfield => Some(true),
        "declaration" | "field_declaration" => match braced(n) {
            Some(_) if error => Some(true),
            Some(body) => (body.named_child_count() == 0).then_some(false),
            None => (!error
                && matches!(decl.kind(), "identifier" | "field_identifier")
                && n.named_child_count() == 2)
                .then_some(false),
        },
        _ => None,
    };
    sure.map(|s| (name, s))
}

/// The bytes to blank so an exported class head `#ifdef` splits reads as
/// its first branch's head: the `#if` line, the macro in that head, and the
/// lines from `#else` through `#endif`. Only a head on one line, each branch
/// one head of the same class, the macro between the keyword and the name:
///
/// ```text
/// #ifdef X
/// class API Foo : public B {
/// #else
/// class API Foo : public C {
/// #endif
/// ```
fn split_heads<'c>(root: Node, content: &'c str) -> Vec<std::ops::Range<usize>> {
    static RES: OnceLock<(regex::Regex, regex::Regex)> = OnceLock::new();
    let (directive, head) = RES.get_or_init(|| {
        (
            regex::Regex::new(r"^[ \t]*#[ \t]*(if|ifdef|ifndef|else|elif|elifdef|elifndef|endif)\b")
                .expect("valid pattern"),
            regex::Regex::new(
                r"^[ \t]*(?:class|struct|union)[ \t]+([A-Za-z_][A-Za-z0-9_]*)[ \t]+([A-Za-z_][A-Za-z0-9_]*)\b[^;{}]*\{[ \t]*\r?$",
            )
            .expect("valid pattern"),
        )
    });
    let mut at = 0;
    let lines: Vec<(usize, &str)> = content
        .split('\n')
        .map(|l| {
            let start = at;
            at += l.len() + 1;
            (start, l)
        })
        .collect();
    let kind = |l: &'c str| {
        directive
            .captures(l.strip_suffix('\r').unwrap_or(l))
            .map(|c| c.get(1).expect("group 1").as_str())
    };
    // a block in a comment or a string literal is text, not a directive
    let quoted = |at: usize| {
        let mut n = root.descendant_for_byte_range(at, at);
        while let Some(m) = n {
            if m.kind().contains("comment") || m.kind().contains("string") {
                return true;
            }
            n = m.parent();
        }
        false
    };
    let mut out = vec![];
    for w in lines.windows(5) {
        let [(if_at, if_line), (_, first), (else_at, else_line), (_, second), (end_at, end_line)] =
            w
        else {
            continue;
        };
        let opens = matches!(kind(if_line), Some("if" | "ifdef" | "ifndef"));
        let splits = matches!(
            kind(else_line),
            Some("else" | "elif" | "elifdef" | "elifndef")
        );
        if !opens || !splits || kind(end_line) != Some("endif") {
            continue;
        }
        let (Some(a), Some(b)) = (head.captures(first), head.captures(second)) else {
            continue;
        };
        let (an, bn) = (a.get(2).map(|m| m.as_str()), b.get(2).map(|m| m.as_str()));
        if an != bn || an == Some("final") || [*if_at, *else_at, *end_at].into_iter().any(quoted) {
            continue;
        }
        let mac = a.get(1).expect("group 1");
        let first_at = if_at + if_line.len() + 1;
        out.push(*if_at..if_at + if_line.len());
        out.push(first_at + mac.start()..first_at + mac.end());
        out.push(*else_at..end_at + end_line.len());
    }
    out
}

/// `Q_OBJECT` when `n` is how tree-sitter reads a macro standing alone in a
/// class body before `public:`, `protected:` or `private:`: a member named
/// for the access specifier, typed by the macro, with the `:` after it
/// (`public slots:` included).
fn access_macro<'t>(n: Node<'t>, src: &[u8]) -> Option<Node<'t>> {
    if !matches!(n.kind(), "field_declaration" | "function_definition")
        || n.parent()?.kind() != "field_declaration_list"
    {
        return None;
    }
    let access = n.child_by_field_name("declarator").filter(|d| {
        d.kind() == "field_identifier"
            && matches!(d.utf8_text(src), Ok("public" | "protected" | "private"))
    })?;
    let past = src[access.end_byte()..].trim_ascii_start();
    let past = [b"slots".as_slice(), b"Q_SLOTS"]
        .iter()
        .find_map(|w| past.strip_prefix(*w))
        .map_or(past, <[u8]>::trim_ascii_start);
    (past.starts_with(b":") && !past.starts_with(b"::")).then_some(())?;
    n.child_by_field_name("type")
        .filter(|t| t.kind() == "type_identifier")
}

/// The `{…}` that closes a declaration or a member: its last declarator's
/// initializer, or its default value.
fn braced(n: Node) -> Option<Node> {
    let mut cur = n.walk();
    let last = n.children_by_field_name("declarator", &mut cur).last();
    last.and_then(|d| d.child_by_field_name("value"))
        .or_else(|| n.child_by_field_name("default_value"))
        .filter(|v| v.kind() == "initializer_list")
}

fn export_spelling(m: &[u8]) -> bool {
    m.iter()
        .all(|&b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        && (m == b"API"
            || m.ends_with(b"_API")
            || m.ends_with(b"_DLL")
            || m.windows(6).any(|w| w == b"EXPORT"))
}

/// `content` with every macro turned into spaces; `None` when there is none.
/// A macro is group 1 of a `CPP_MACRO` match in `cpp_code::code(content)`. Group 1 is 2
/// to 64 bytes of A-Z 0-9 _ starting with A-Z, or an A-Z then letters, digits
/// and `_` with lowercase letters only before an `_` that upper case follows
/// to the end (`MyKokkos_FUNCTION`). After it come blanks, specifiers like
/// `static`/`typename`/`__host__`, and then either a type and a name, a
/// destructor (`~Foo(`) or a constructor with an initializer list
/// (`Foo(int n) : a(n)`, only where `cpp_code::starts_declaration`). The type is a `::`-qualified name with an optional
/// `<…>` of at most 256 bytes without `;{}` and `::` members after it, or
/// builtin words (`unsigned long`, `double`); then optional
/// `const`/`volatile`, blanks or `*`/`&`, and the name. Nothing is blanked
/// when the macro is preceded by an identifier byte, `:` or a non-ASCII byte,
/// the qualified name ends in `operator` (`LPVOID C::operator new(size_t)`),
/// the name is in `NOT_A_NAME` (`UINT C::f const;`), or its line, or the line
/// a `\` continues it from, starts with `#` past ` \t\v\f\r`. So not
/// `BOOL C::f()`, `T x::y = 0`, `ns::T C::operator bool()`,
/// `#define M std::size_t n` or `// KOKKOS_FUNCTION double f()`.
pub(crate) fn blank(content: &str) -> Option<String> {
    static MACRO: OnceLock<regex::bytes::Regex> = OnceLock::new();
    let re = MACRO.get_or_init(|| regex::bytes::Regex::new(CPP_MACRO).expect("valid pattern"));
    let src = content.as_bytes();
    let code = cpp_code::code(src);
    let mut out = src.to_vec();
    for caps in re.captures_iter(&code) {
        let m = caps.get(1).expect("group 1 always takes part");
        if is_macro(&caps, &code, src) {
            out[m.range()].fill(b' ');
        }
    }
    (out != src).then(|| String::from_utf8(out).expect("only ascii bytes were replaced"))
}

/// Whether the group 1 of `caps`, a `CPP_MACRO` match in `code`, the code of
/// `src`, is a macro `blank` turns into spaces.
fn is_macro(caps: &regex::bytes::Captures, code: &[u8], src: &[u8]) -> bool {
    let start = caps.get(1).expect("group 1 always takes part").start();
    let last = caps.get(3).or_else(|| caps.get(2)).map(|g| g.as_bytes());
    let name = caps.get(4).map(|g| g.as_bytes()).unwrap_or_default();
    !cpp_code::glued(code, start)
        && (caps.get(5).is_none() || cpp_code::starts_declaration(code, start))
        && last != Some(b"operator")
        && !NOT_A_NAME.contains(&name)
        && !cpp_code::in_directive(src, code, start)
}

/// ERROR and MISSING nodes in `tree`.
fn error_count(tree: &Tree) -> usize {
    let mut cur = tree.walk();
    let mut n = 0;
    loop {
        let node = cur.node();
        n += usize::from(node.is_error() || node.is_missing());
        if cur.goto_first_child() || cur.goto_next_sibling() {
            continue;
        }
        loop {
            if !cur.goto_parent() {
                return n;
            }
            if cur.goto_next_sibling() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::{for_path, forget_trees, parse, PARSE_COUNT};

    const FIXTURE: &str = include_str!("../tests/fixtures/cpp_macro_blank.json");

    // the same file is checked in anagnosis tests/fixtures: both sides must
    // blank the same bytes
    #[test]
    fn blanks_what_the_shared_corpus_says() {
        let fixture: serde_json::Value = serde_json::from_str(FIXTURE).expect("fixture parses");
        assert_eq!(
            CPP_MACRO.strip_prefix("(?-u)"),
            fixture["pattern"].as_str(),
            "the pattern differs from the fixture's"
        );
        let cases = fixture["cases"].as_array().expect("cases");
        assert!(cases.len() > 1000);
        assert!(cases.iter().filter(|c| !c["blanked"].is_null()).count() > 300);
        for case in cases {
            let src = case["source"].as_str().expect("source");
            assert_eq!(blank(src).as_deref(), case["blanked"].as_str(), "{src:?}");
        }
    }

    #[test]
    fn the_fixture_is_what_its_generator_writes() {
        let script = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/cpp_macro_blank.py"
        );
        let python = ["python3", "python"].into_iter().find(|py| {
            std::process::Command::new(py)
                .arg("--version")
                .output()
                .is_ok_and(|o| o.status.success())
        });
        let Some(python) = python else {
            eprintln!("skipped: neither python3 nor python runs, so {script} is not checked");
            return;
        };
        let out = std::process::Command::new(python)
            .args([script, "--check"])
            .output()
            .expect("the generator runs");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn parses(src: &str) -> (Tree, usize) {
        forget_trees();
        let before = PARSE_COUNT.with(|c| c.get());
        let tree = parse(for_path("a.H").expect("cpp"), src).expect("parses");
        (tree, PARSE_COUNT.with(|c| c.get()) - before)
    }

    #[test]
    fn a_macro_in_a_class_body_no_longer_breaks_the_parse() {
        let (tree, n) = parses("struct A {\n  [[nodiscard]] KOKKOS_FUNCTION std::size_t f() const { return 1; }\n};\nint g() { return 0; }\n");
        assert!(
            !tree.root_node().has_error(),
            "{}",
            tree.root_node().to_sexp()
        );
        assert_eq!(n, 2);
    }

    #[test]
    fn only_a_file_with_errors_and_a_macro_to_blank_is_reparsed() {
        // clean, though the comment matches the pattern
        assert_eq!(
            parses("// KOKKOS_FUNCTION std::size_t f()\nint g() { return 0; }\n").1,
            1
        );
        // errors, but nothing the rule blanks
        let negatives = "BOOL CMyClass::OnInit() { return 1; }\nFOO_T ns::Foo::count = 0;\n#define MY_DECL std::size_t n\nns::TYPE Foo::operator bool() { return 1; }\nMAX_SIZE(std::size_t n);\nLPVOID CMy::operator new(size_t n);\nint broken( { ;)\n";
        assert_eq!(parses(negatives).1, 1);
    }

    #[test]
    fn the_first_tree_stays_when_the_reparse_is_worse_or_fails() {
        let spec = for_path("a.H").expect("cpp");
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&(spec.language)()).expect("grammar");
        let src = WORSE;
        let first = parser.parse(src, None).expect("parses");
        let blanked = blank(src).expect("blanks");
        let second = parser.parse(&blanked, None).expect("parses");
        assert!(error_count(&second) > error_count(&first));
        let kept = reparse(first.clone(), src, |b| parser.parse(b, None));
        assert_eq!(kept.root_node().to_sexp(), first.root_node().to_sexp());
        let kept = reparse(first.clone(), src, |_| None);
        assert_eq!(kept.root_node().to_sexp(), first.root_node().to_sexp());
    }

    #[test]
    fn an_exported_class_keeps_the_first_tree_when_the_reparse_is_worse_or_fails() {
        let spec = for_path("a.H").expect("cpp");
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&(spec.language)()).expect("grammar");
        let src = "class API Foo final { int f() { return 1; } };\n";
        let first = parser.parse(src, None).expect("parses");
        let worse = parser
            .parse("int a( { ;) b( { ;) c( { ;)", None)
            .expect("parses");
        assert!(error_count(&worse) > error_count(&first));
        let (kept, text) = unexport(first.clone(), src, |_| Some(worse));
        assert_eq!(kept.root_node().to_sexp(), first.root_node().to_sexp());
        assert_eq!(text, src);
        let (kept, text) = unexport(first.clone(), src, |_| None);
        assert_eq!(kept.root_node().to_sexp(), first.root_node().to_sexp());
        assert_eq!(text, src);
        // an equally clean reparse wins: the first tree reads a function
        let clean = "class API Foo { int f() { return 1; } };\n";
        let first = parser.parse(clean, None).expect("parses");
        assert_eq!(error_count(&first), 0);
        let (kept, text) = unexport(first, clean, |b| parser.parse(b, None));
        assert_eq!(text, "class     Foo { int f() { return 1; } };\n");
        assert_eq!(
            kept.root_node().child(0).expect("class").kind(),
            "class_specifier"
        );
    }

    #[test]
    fn a_split_head_in_a_comment_or_a_string_is_text() {
        let spec = for_path("a.H").expect("cpp");
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&(spec.language)()).expect("grammar");
        let block =
            "#ifdef X\nclass API Foo : public B {\n#else\nclass API Foo : public C {\n#endif\n";
        let mut heads = |src: &str| {
            let tree = parser.parse(src, None).expect("parses");
            assert!(tree.root_node().has_error(), "{src}");
            split_heads(tree.root_node(), src).len()
        };
        assert_eq!(heads(&format!("{block}}};\nint broken( {{ ;)\n")), 3);
        assert_eq!(heads(&format!("/*\n{block}*/\nint broken( {{ ;)\n")), 0);
        assert_eq!(
            heads(&format!(
                "const char* s = R\"(\n{block})\";\nint broken( {{ ;)\n"
            )),
            0
        );
        assert_eq!(
            heads(&format!("{block}}};\nint broken( {{ ;)\n").replace('\n', "\r\n")),
            3
        );
    }

    // the reparse has 2 errors where the first parse has 1
    const WORSE: &str = "xA_::std::x;= UINT std::x y";
}
