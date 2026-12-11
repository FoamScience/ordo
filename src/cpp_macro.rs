//! Attribute macros before a qualified c++ return type
//! (`KOKKOS_FUNCTION std::size_t f()`). tree-sitter-cpp reads such a macro as
//! the return type and `std::size_t f` as one name; in a class body its
//! recovery swallows the rest of the file. `lang::parse` reparses a c++ file
//! with errors once with these macros blanked, byte offsets kept. anagnosis
//! units/extract.py applies the same rule, and both suites check it against
//! the shared tests/fixtures/cpp_macro_blank.json.

use std::sync::OnceLock;
use tree_sitter::Tree;

/// anagnosis units/extract.py's `_CPP_MACRO` behind the `(?-u)` byte-mode
/// flag. Group 1 is the macro, groups 2 and 3 the last segment of the
/// qualified type before and after its `<…>`, group 4 the declared name.
const CPP_MACRO: &str = concat!(
    r"(?-u)([A-Z][A-Z0-9_]{1,63})[ \t\r\n]+",
    r"(?:(?:static|inline|constexpr|consteval|constinit|const|volatile|virtual|explicit|friend|extern|mutable|typename|__host__|__device__|__forceinline__)[ \t\r\n]+)*",
    r"(?:::)?[A-Za-z_][A-Za-z0-9_]*(?:[ \t\r\n]*::[ \t\r\n]*([A-Za-z_][A-Za-z0-9_]*))+",
    r"(?:[ \t\r\n]*<[^;{}]{0,256}>(?:[ \t\r\n]*::[ \t\r\n]*([A-Za-z_][A-Za-z0-9_]*))*)?",
    r"(?:[ \t\r\n*&]+(?:const|volatile))*[ \t\r\n*&]+([A-Za-z_][A-Za-z0-9_]*)",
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

/// `content` with every macro turned into spaces; `None` when there is none.
/// A macro is group 1 of a `CPP_MACRO` match (2 to 64 bytes of A-Z 0-9 _
/// starting with A-Z; then blanks, specifiers like `static`/`typename`/
/// `__host__`, a `::`-qualified name, an optional `<…>` of at most 256 bytes
/// without `;{}` and `::` members after it, optional `const`/`volatile`,
/// blanks or `*`/`&`, and a name), unless it is preceded by an identifier byte
/// or `:`, the qualified name ends in `operator` (`LPVOID C::operator
/// new(size_t)`), the name is in `NOT_A_NAME` (`UINT C::f const;`), or its
/// line, or the line a `\` continues it from, starts with `#` past
/// ` \t\v\f\r`. So not `BOOL C::f()`, `T x::y = 0`, `ns::T C::operator
/// bool()` or `#define M std::size_t n`.
pub(crate) fn blank(content: &str) -> Option<String> {
    static MACRO: OnceLock<regex::bytes::Regex> = OnceLock::new();
    let re = MACRO.get_or_init(|| regex::bytes::Regex::new(CPP_MACRO).expect("valid pattern"));
    let src = content.as_bytes();
    let mut out = src.to_vec();
    for caps in re.captures_iter(src) {
        let m = caps.get(1).expect("group 1 always takes part");
        let (start, end) = (m.start(), m.end());
        if start > 0
            && (src[start - 1].is_ascii_alphanumeric() || matches!(src[start - 1], b'_' | b':'))
        {
            continue;
        }
        let last = caps.get(3).or_else(|| caps.get(2)).map(|g| g.as_bytes());
        let name = caps.get(4).map(|g| g.as_bytes()).unwrap_or_default();
        if last == Some(b"operator") || NOT_A_NAME.contains(&name) || in_directive(src, start) {
            continue;
        }
        out[start..end].fill(b' ');
    }
    (out != src).then(|| String::from_utf8(out).expect("only ascii bytes were replaced"))
}

/// Whether byte `at` sits on a preprocessor line, `\`-continued lines included.
fn in_directive(src: &[u8], at: usize) -> bool {
    let line_start = |end: usize| {
        src[..end]
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |i| i + 1)
    };
    let mut line = line_start(at);
    while line > 0 {
        let mut end = line - 1;
        if end > 0 && src[end - 1] == b'\r' {
            end -= 1;
        }
        if end == 0 || src[end - 1] != b'\\' {
            break;
        }
        line = line_start(line - 1);
    }
    src[line..at]
        .iter()
        .find(|&&b| !matches!(b, b' ' | b'\t' | 0x0b | 0x0c | b'\r'))
        == Some(&b'#')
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

    // the same file is checked in anagnosis tests/fixtures: both sides must
    // blank the same bytes
    #[test]
    fn blanks_what_the_shared_corpus_says() {
        let corpus: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("../tests/fixtures/cpp_macro_blank.json"))
                .expect("corpus parses");
        assert!(corpus.len() > 1000);
        for case in corpus {
            let src = case["source"].as_str().expect("source");
            assert_eq!(blank(src).as_deref(), case["blanked"].as_str(), "{src:?}");
        }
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

    // the reparse has 2 errors where the first parse has 1
    const WORSE: &str = "xA_::std::x;= UINT std::x y";
}
