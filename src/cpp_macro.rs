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
use std::cell::{OnceCell, RefCell};
use std::collections::HashSet;
use std::sync::OnceLock;
use tree_sitter::{Node, Tree};

// Fragments of the patterns below, the same as anagnosis units/cpp_macros.py's.
macro_rules! ws {
    () => {
        r"[ \t\r\n]"
    };
}
macro_rules! id {
    () => {
        r"[A-Za-z_][A-Za-z0-9_]*"
    };
}
/// A template argument list: no `;{}`, at most 256 items, each a byte, a
/// `(…)` without nested parentheses, or one nested `<…>` of bytes and such
/// `(…)`.
macro_rules! targs {
    () => {
        concat!("<(?:", arg!(), "|<", arg!(), "*>){0,256}>")
    };
}
macro_rules! arg {
    () => {
        r"(?:[^;{}<>()]|\([^;{}()]*\))"
    };
}
/// A `(…)` with one level of nested parentheses.
macro_rules! paren {
    () => {
        r"\((?:[^;{}()]|\([^;{}()]*\)){0,256}\)"
    };
}
/// Parameters: no `;`, braces only around a default value (`int a = {}`), a
/// `?` only in a nested `(…)` (`int a = (b ? 1 : 2)`), two levels deep.
macro_rules! params {
    () => {
        r"\((?:[^;{}?()]|\{[^;{}?]*\}|\((?:[^;{}()]|\([^;{}()]*\))*\)){0,256}\)"
    };
}
/// One qualifier after a constructor's parameters: `noexcept(…)`, `const`,
/// `volatile`.
macro_rules! ctor_qual {
    () => {
        concat!("noexcept(?:", ws!(), "*", paren!(), ")?|const|volatile")
    };
}
/// Any number of `ctor_qual!`s and of the alternatives given, each after
/// blanks: with none, what may stand between a constructor's parameters and
/// its `;` or `= default`.
macro_rules! ctor_quals {
    ($($more:expr),*) => {
        concat!("(?:", ws!(), "*(?:", ctor_qual!(), $("|", $more,)* "))*")
    };
}
/// The same before its body, its initializer list, `try` or `requires`, and
/// macros too (`KOKKOS_NOEXCEPT`, `GUARDED_BY(m)`); a macro ends at a word
/// boundary, so a run of capitals is one, never split.
macro_rules! ctor_tail {
    () => {
        ctor_quals!(concat!(r"[A-Z][A-Z0-9_]*\b(?:", ws!(), "*", paren!(), ")?"))
    };
}
/// An attribute of a class: `[[…]]`, `alignas(…)`, `__attribute__((…))`,
/// `__declspec(…)`.
macro_rules! attr {
    () => {
        concat!(
            r"(?:\[\[[^\[\];{}]{0,256}\]\]|alignas",
            ws!(),
            "*",
            paren!(),
            "|__attribute__",
            ws!(),
            r"*\(",
            paren!(),
            r"\)|__declspec",
            ws!(),
            "*",
            paren!(),
            ")"
        )
    };
}
/// What may follow a class name before its bases or body: `final`,
/// attributes, all-caps macros with or without arguments (`FINAL`,
/// `FOO_ALIGN(8)`).
macro_rules! class_tail {
    () => {
        concat!(
            r"(?:(?:final\b|",
            attr!(),
            r"|[A-Z][A-Z0-9_]*\b(?:",
            ws!(),
            "*",
            paren!(),
            ")?)",
            ws!(),
            "*)*"
        )
    };
}
/// A word with a lowercase letter: after a `class_tail!`, one such word
/// before the `{` or `:` is a macro too (`struct Foo lowermacro {`), with no
/// arguments, so a function returning the class (`struct Foo make()`) has
/// no class head.
macro_rules! lower {
    () => {
        r"(?:[A-Z_][A-Z0-9_]*)?[a-z][A-Za-z0-9_]*\b"
    };
}
/// The name of a class after its keyword, in the first or second group:
/// attributes and one all-caps export macro may stand before it, and a name
/// before `final` is the name (`struct FOO final`).
macro_rules! class_name {
    () => {
        concat!(
            ws!(),
            "+(?:",
            attr!(),
            ws!(),
            "*)*(?:(",
            id!(),
            ")",
            ws!(),
            r"+final\b|(?:[A-Z][A-Z0-9_]*",
            ws!(),
            "+)?(",
            id!(),
            "))"
        )
    };
}
macro_rules! cv {
    () => {
        r"(?:[ \t\r\n*&]+(?:const|volatile))*[ \t\r\n*&]+"
    };
}

/// Declares each pattern shared with anagnosis as a `&str` const, and for the
/// tests `SHARED`: every one of them by its key in the shared fixture, so no
/// pattern declared here is left out of the fixture and compile tests.
macro_rules! shared_patterns {
    ($($(#[$doc:meta])* const $name:ident[$key:literal] = $value:expr;)*) => {
        $($(#[$doc])* const $name: &str = $value;)*
        #[cfg(test)]
        const SHARED: &[(&str, &str)] = &[$(($key, $name)),*];
    };
}

shared_patterns! {
    /// anagnosis units/cpp_macros.py's `_CPP_MACRO` behind the `(?-u)` byte-mode
    /// flag. Group 1 is the macro; then, by the shape after it:
    /// - a qualified type (group 2 its last segment) or builtin words, and the
    ///   name (group 3);
    /// - a destructor, no group;
    /// - a conversion operator, the first word of its type group 4;
    /// - a constructor with an initializer list, its name group 5;
    /// - an unqualified type or a `decltype(…)` (group 6) and the name (group 7);
    /// - a plain constructor, its name group 8;
    /// - a constructor or destructor defined out of its class, the class group 9
    ///   and the name group 10.
    const CPP_MACRO["pattern"] = concat!(
        r"(?-u)([A-Z][A-Z0-9_]{1,63}|[A-Z][A-Za-z0-9_]{0,62}_[A-Z0-9_]{0,62}[A-Z0-9])",
        ws!(),
        "+",
        r"(?:(?:static|inline|constexpr|consteval|constinit|const|volatile|virtual|explicit|friend|extern|mutable",
        r"|typename|__host__|__device__|__forceinline__)[ \t\r\n]+|\[\[[^\[\];{}]{0,256}\]\][ \t\r\n]*)*",
        "(?:(?:(?:::)?",
        id!(),
        "(?:",
        ws!(),
        "*",
        targs!(),
        ")?(?:",
        ws!(),
        "*::",
        ws!(),
        "*(",
        id!(),
        ")(?:",
        ws!(),
        "*",
        targs!(),
        ")?)+|",
        r"(?:(?:signed|unsigned|short|long)[ \t\r\n]+)*",
        r"(?:void|bool|char|char8_t|char16_t|char32_t|wchar_t|short|int|long|float|double|auto|signed|unsigned)",
        ")",
        cv!(),
        "(",
        id!(),
        ")",
        "|~",
        ws!(),
        "*",
        id!(),
        ws!(),
        r"*\(",
        "|operator",
        ws!(),
        "+(?:const",
        ws!(),
        "+)?(",
        id!(),
        ")(?:",
        ws!(),
        "*",
        targs!(),
        ")?(?:",
        ws!(),
        "*::",
        ws!(),
        "*",
        id!(),
        "(?:",
        ws!(),
        "*",
        targs!(),
        r")?)*[ \t\r\n*&]*\(",
        "|(",
        id!(),
        ")",
        ws!(),
        "*",
        params!(),
        ctor_tail!(),
        ws!(),
        r"*(?:try\b",
        ws!(),
        "*)?:",
        ws!(),
        "*[A-Za-z_]",
        "|(decltype",
        ws!(),
        r"*\([^;{}]{0,256}?\)|(?:::)?",
        id!(),
        "(?:",
        ws!(),
        "*",
        targs!(),
        ")?)",
        cv!(),
        "(",
        id!(),
        ")",
        "|(",
        id!(),
        ")",
        ws!(),
        "*",
        params!(),
        "(?:",
        ctor_quals!(),
        ws!(),
        "*(?:;|=",
        ws!(),
        "*(?:default|delete)",
        ws!(),
        "*;)|",
        ctor_tail!(),
        ws!(),
        r"*(?:\{|try",
        ws!(),
        r"*\{|requires\b",
        ws!(),
        "*[A-Za-z_(]))",
        "|(",
        id!(),
        ")(?:",
        ws!(),
        "*",
        targs!(),
        ")?",
        ws!(),
        "*::",
        ws!(),
        "*~?",
        ws!(),
        "*(",
        id!(),
        ")",
        ws!(),
        r"*\()",
    );

    /// anagnosis units/cpp_macros.py's `_TYPES`: per match, in whichever groups
    /// take part, names the file declares as types, each name `DECLARATOR` finds
    /// there. A class, struct, union or enum defined or declared, the last name of
    /// a typedef without braces, the names after a `}`
    /// (`typedef struct { … } V, *PV;`), a `using` alias.
    const TYPES["types"] = concat!(
        r"(?-u)\b(?:class|struct|union|enum)",
        class_name!(),
        ws!(),
        "*",
        class_tail!(),
        "(?:",
        lower!(),
        ws!(),
        "*[:{]|[:{;<])",
        r"|\btypedef\b[^;{}]*?(",
        id!(),
        ")",
        ws!(),
        r"*(?:\[[^;\]]*\]",
        ws!(),
        "*)*;",
        r"|\}([ \t\r\n*&]*",
        id!(),
        "(?:",
        ws!(),
        r"*(?:\[[^;\]]*\]",
        ws!(),
        r"*)*,[ \t\r\n*&]*",
        id!(),
        ")*)",
        ws!(),
        r"*[;,\[]",
        r"|\busing",
        ws!(),
        "+(",
        id!(),
        ")",
        ws!(),
        "*=",
    );

    /// anagnosis units/cpp_macros.py's `_DECLARATOR`: each name of a
    /// declarator list in a `TYPES` group, group 1.
    const DECLARATOR["declarator"] = concat!(r"(?-u)(?:^|,)[ \t\r\n*&]*(", id!(), ")");

    /// anagnosis units/cpp_macros.py's `_CLASS_HEAD`: a class keyword and its
    /// name, group 1 or 2, where `class_head` starts reading a class head.
    const CLASS_HEAD["class_head"] = concat!(r"(?-u)\b(?:class|struct|union)", class_name!(), ws!(), "*");

    /// anagnosis units/cpp_macros.py's `_HEAD_TAIL`: what may stand between the
    /// name, or its template arguments, and the bases of a class head.
    const HEAD_TAIL["head_tail"] = concat!(
        "(?-u)",
        ws!(),
        "*",
        class_tail!(),
        "(?:",
        lower!(),
        ws!(),
        "*)?"
    );
}

/// The kind of each token of a base clause but a word or a directive (see
/// `base_token`).
const BASE_PUNCT: &[(&[u8], u8)] = &[
    (b"::", b's'),
    (b"...", b'.'),
    (b" ", b' '),
    (b"\t", b' '),
    (b"\r", b' '),
    (b"\n", b' '),
    (b"\x0b", b' '),
    (b"\x0c", b' '),
    (b":", b':'),
    (b",", b','),
    (b"<", b'('),
    (b"(", b'('),
    (b"[", b'('),
];

/// The kind of a word of a base clause other than `b'w'`: `b'a'` an access
/// word or `virtual` (one that may stand before the name of a base), `b't'`
/// `template`.
const WORD_KINDS: &[(&[u8], u8)] = &[
    (b"public", b'a'),
    (b"protected", b'a'),
    (b"private", b'a'),
    (b"virtual", b'a'),
    (b"template", b't'),
];

/// The state of a base clause after a token (see `base_token`), from the
/// state before it: `b' '` before the first `:`, `b':'` where a base starts,
/// `b's'` where a word must follow a `::`, `b'n'` after a word or a group; a
/// pair missing here ends the clause.
const BASE_STEPS: &[(u8, u8, u8)] = &[
    (b' ', b':', b':'),
    (b'n', b':', b':'),
    (b'n', b',', b':'),
    (b':', b's', b's'),
    (b'n', b's', b's'),
    (b':', b'a', b':'),
    (b':', b't', b'n'),
    (b':', b'w', b'n'),
    (b's', b'a', b'n'),
    (b's', b't', b's'),
    (b's', b'w', b'n'),
    (b'n', b'(', b'n'),
    (b'n', b'.', b'n'),
];

/// A name in group 3 that only qualifies a member: `UINT C::f const;`
/// declares no function.
const NOT_A_NAME: &[&[u8]] = &[b"const", b"volatile", b"noexcept", b"override", b"final"];

/// Words that are neither the type in group 6 nor the name in group 7:
/// keywords and the qualifiers a declaration puts after its type
/// (`DWORD const n`, `DWORD far *p`); `operator` is a name
/// (`Scalar& operator()`) but no type.
fn keyword(word: &[u8]) -> bool {
    static SET: OnceLock<HashSet<&[u8]>> = OnceLock::new();
    SET.get_or_init(|| {
        "and auto bitand bitor case class co_await co_return co_yield concept const consteval \
         constexpr constinit default delete do else enum explicit extern far final for friend goto \
         if inline long mutable namespace near new noexcept not or override private protected \
         public register requires restrict return short signed sizeof static static_assert struct \
         switch template thread_local throw typedef typename union unsigned using virtual volatile \
         while xor"
            .split_ascii_whitespace()
            .map(str::as_bytes)
            .collect()
    })
    .contains(word)
}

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
    all_caps(m)
        && (m == b"API"
            || m.ends_with(b"_API")
            || m.ends_with(b"_DLL")
            || m.windows(6).any(|w| w == b"EXPORT"))
}

/// `content` with every attribute macro before a declaration
/// (`KOKKOS_FUNCTION std::size_t f()`) turned into spaces; `None` when there
/// is none. A macro is group 1 of a `CPP_MACRO` match in
/// `cpp_code::code(content)`: 2 to 64 bytes of A-Z 0-9 _ starting with A-Z,
/// or an A-Z then letters, digits and `_` with lowercase letters only before
/// an `_` that upper case follows to the end (`MyKokkos_FUNCTION`). After it
/// come blanks, specifiers like `static`/`typename`/`__host__` and `[[…]]`
/// attributes, then one of:
/// - a type and a name: a `::`-qualified name whose segments may each take a
///   `<…>` (see `targs!`), or builtin words (`unsigned long`, `double`); then
///   optional `const`/`volatile`, blanks or `*`/`&`, and the name. Not when
///   the last segment is `operator` (`LPVOID C::operator new(size_t)`) or the
///   name is in `NOT_A_NAME` (`UINT C::f const;`);
/// - a destructor (`~Foo(`);
/// - an unqualified type, with an optional leading `::` and `<…>`, or a
///   `decltype(…)` (`size_t`, `Foo<int>`), and a name. Not when the type is
///   spelled like a macro (`LRESULT CALLBACK f()`), starts with `__`, or the
///   type or the name is a `keyword` (`DWORD const n`, `DWORD far *p`);
/// - a constructor with an initializer list (`Foo(int n) : a(n)`), or a plain
///   one with a `;` or `= default`/`= delete` after its parameters and
///   `noexcept(…)`, `const` or `volatile`, or with a body, `try` or a
///   `requires` constraint after them and macros too (`KOKKOS_NOEXCEPT`,
///   `GUARDED_BY(m)`, see `ctor_tail!`): only where
///   `cpp_code::starts_declaration` and in the body of a class of that name
///   (see `class_head`), so not `LOG Foo(x);`. No statement stands in a class
///   body, so there a member named after the class with a body is its
///   constructor whatever macros stand around it
///   (`DECLARE Foo(int) CONST {}`); one ending in `;` is one only with nothing
///   but those qualifiers after its parentheses, so not
///   `DECLARE Foo(int) CONST;` or `DECLARE Foo(int) = 0;`, and none with a
///   ref-qualifier or a trailing return type;
/// - a constructor or destructor defined out of its class (`Foo<T>::Foo(`,
///   `Foo::~Foo(`);
/// - a conversion operator (`operator Foo(`), not `operator new` or
///   `operator delete`.
///
/// Every shape but the first two also needs a macro the file does not
/// declare as a type (`TYPES`: `typedef struct node NODE;` then
/// `NODE far *p;`). Nothing is blanked when the macro is preceded by an
/// identifier byte, `:` or a non-ASCII byte, or its line, or the line a `\`
/// continues it from, starts with `#` past ` \t\v\f\r`. The search goes on
/// past a blanked match, or right after the macro of one not blanked, so
/// `AA BB std::x y` still finds `BB`. So not `BOOL C::f()`, `T x::y = 0`,
/// `ns::T C::operator bool()`, `#define M std::size_t n` or
/// `// KOKKOS_FUNCTION double f()`.
pub(crate) fn blank(content: &str) -> Option<String> {
    static MACRO: OnceLock<regex::bytes::Regex> = OnceLock::new();
    let re = MACRO.get_or_init(|| regex::bytes::Regex::new(CPP_MACRO).expect("valid pattern"));
    let src = content.as_bytes();
    let code = cpp_code::code(src);
    let file = File::new(src, &code);
    let mut out = src.to_vec();
    let mut at = 0;
    while let Some(caps) = re.captures_at(&code, at) {
        let m = caps.get(1).expect("group 1 always takes part");
        at = m.end();
        if file.is_macro(&caps) {
            out[m.range()].fill(b' ');
            at = caps.get(0).expect("the match").end();
        }
    }
    (out != src).then(|| String::from_utf8(out).expect("only ascii bytes were replaced"))
}

/// What `blank` asks of a file beyond one match, each worked out once: the
/// types it declares, its preprocessor lines and its class bodies.
struct File<'c> {
    src: &'c [u8],
    code: &'c [u8],
    types: OnceCell<HashSet<&'c [u8]>>,
    lines: OnceCell<[cpp_code::Lines; 2]>,
    scopes: RefCell<Scopes<'c>>,
}

impl<'c> File<'c> {
    fn new(src: &'c [u8], code: &'c [u8]) -> Self {
        File {
            src,
            code,
            types: OnceCell::new(),
            lines: OnceCell::new(),
            scopes: RefCell::new(Scopes::new(code)),
        }
    }

    /// Whether group 1 of `caps`, a `CPP_MACRO` match in the code, is a macro
    /// to blank.
    fn is_macro(&self, caps: &regex::bytes::Captures) -> bool {
        let group = |i| caps.get(i).map(|g| g.as_bytes());
        let start = caps.get(1).expect("group 1 always takes part").start();
        // a comment before the `#` hides a directive from `src`, a comment or
        // a string ending in `\` hides its continuation from `code`
        let lines = self.lines.get_or_init(|| {
            [
                cpp_code::Lines::new(self.code),
                cpp_code::Lines::new(self.src),
            ]
        });
        if cpp_code::glued(self.code, start) || lines.iter().any(|l| l.directive(start)) {
            return false;
        }
        if let Some(name) = group(3) {
            return group(2) != Some(b"operator") && !NOT_A_NAME.contains(&name);
        }
        if [4, 5, 6, 8, 9].iter().all(|&i| caps.get(i).is_none()) {
            return true;
        }
        let types = self.types.get_or_init(|| declared_types(self.code));
        !types.contains(group(1).unwrap_or_default()) && self.fits(caps, start)
    }

    /// Whether the shape after the macro in `caps`, other than a qualified or
    /// builtin type or a destructor, is what it seems.
    fn fits(&self, caps: &regex::bytes::Captures, start: usize) -> bool {
        let group = |i| caps.get(i).map(|g| g.as_bytes());
        if let Some(ty) = group(6) {
            return plain_type(ty) && !keyword(group(7).unwrap_or_default());
        }
        if let Some(class) = group(9) {
            return group(10) == Some(class);
        }
        if let Some(ty) = group(4) {
            return !matches!(ty, b"new" | b"delete");
        }
        let ctor = group(5).or_else(|| group(8));
        cpp_code::starts_declaration(self.code, start)
            && self.scopes.borrow_mut().enclosing(start) == ctor
    }
}

/// The class each `{` of `code` opens, walked forward once: `enclosing` takes
/// rising positions.
struct Scopes<'c> {
    code: &'c [u8],
    at: usize,
    head: usize,
    open: Vec<Option<&'c [u8]>>,
}

impl<'c> Scopes<'c> {
    fn new(code: &'c [u8]) -> Self {
        Scopes {
            code,
            at: 0,
            head: 0,
            open: vec![],
        }
    }

    /// The name of the class whose body is innermost around `at`.
    fn enclosing(&mut self, at: usize) -> Option<&'c [u8]> {
        for i in self.at..at {
            match self.code[i] {
                b'{' => self.open.push(class_head(&self.code[self.head..i])),
                b'}' => {
                    self.open.pop();
                }
                b';' => {}
                _ => continue,
            }
            self.head = i + 1;
        }
        self.at = self.at.max(at);
        self.open.last().copied().flatten()
    }
}

#[cfg(test)]
thread_local! {
    /// the bytes `class_head` and the `bases` and `group_end` loops it runs
    /// have read, so a test sees one that rereads its input
    static HEAD_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The class a `{` opens, from `head`, the text since the last `;`, `{` or
/// `}`: the name of the first `CLASS_HEAD` match not after `->` followed only
/// by template arguments (see `group_end`), a `HEAD_TAIL` and base clauses
/// (see `bases`) up to the `{`, however long. So
/// `template <class T> struct Foo<T*>` is Foo, and neither
/// `void g(struct Foo* p)`, `template <class T> T f()`,
/// `auto f() -> struct Foo` nor `struct Foo\n#define X\nvoid f()` opens a
/// class body. A match within what an earlier one read is not tried, so each
/// byte is read once. `HEAD_TAIL` is matched anchored on the head past what
/// was read: it never looks behind its start, whose first byte is a blank or
/// starts a word whose `\b` comes after it.
fn class_head(head: &[u8]) -> Option<&[u8]> {
    static RES: OnceLock<(regex::bytes::Regex, regex::bytes::Regex)> = OnceLock::new();
    let (name, tail) = RES.get_or_init(|| {
        (
            regex::bytes::Regex::new(CLASS_HEAD).expect("valid pattern"),
            regex::bytes::Regex::new(&format!("^{HEAD_TAIL}")).expect("valid pattern"),
        )
    });
    let mut at = 0;
    while let Some(caps) = name.captures_at(head, at) {
        let m = caps.get(0).expect("the match");
        #[cfg(test)]
        HEAD_READ.with(|c| c.set(c.get() + m.end() - at));
        let (mut ok, mut reached) = (true, m.end());
        if head.get(reached) == Some(&b'<') {
            (ok, reached) = group_end(head, reached);
        }
        if ok {
            let tail_len = tail.find(&head[reached..]).map_or(0, |t| t.end());
            #[cfg(test)]
            HEAD_READ.with(|c| c.set(c.get() + tail_len));
            (ok, reached) = bases(head, reached + tail_len);
            if ok && !after_arrow(head, m.start()) {
                return caps.get(1).or_else(|| caps.get(2)).map(|g| g.as_bytes());
            }
        }
        at = reached.max(m.end());
    }
    None
}

/// Whether `->` and blanks stand before `at`.
fn after_arrow(code: &[u8], mut at: usize) -> bool {
    while at > 0 && matches!(code[at - 1], b' ' | b'\t' | b'\r' | b'\n') {
        at -= 1;
    }
    code[at.saturating_sub(2)..at] == *b"->"
}

/// Whether `code[at..]` holds only blanks, directives and base clauses,
/// and where the reading stopped. Each clause is a `:` or `,` (a head
/// `#ifdef` splits has two `:`), then access words and `virtual`, then words
/// joined by `::`, `template` after one, each taking bracketed groups (see
/// `group_end`), then an optional `...`: `public MACRO(Bar)`,
/// `decltype(x)::type`, `Bar<T>::template X<U>`. Never two names in a row, so
/// `struct Foo : Bar x::f()` is no head.
fn bases(code: &[u8], at: usize) -> (bool, usize) {
    let (mut state, mut i) = (b' ', at);
    while i < code.len() {
        let (kind, after) = base_token(code, i);
        #[cfg(test)]
        HEAD_READ.with(|c| c.set(c.get() + after - i));
        if kind == b' ' {
            i = after;
            continue;
        }
        let Some(&(_, _, next)) = BASE_STEPS
            .iter()
            .find(|&&(from, k, _)| (from, k) == (state, kind))
        else {
            return (false, i);
        };
        state = next;
        if kind != b'(' {
            i = after;
            continue;
        }
        let ok;
        (ok, i) = group_end(code, i);
        if !ok {
            return (false, i);
        }
    }
    (matches!(state, b' ' | b'n'), i)
}

/// The kind of the token of a base clause at `at` and its end: `b' '` a
/// blank or a directive, `b's'` a `::`, `b':'` or `b','`, `b'('` the open of
/// a group, `b'.'` a `...`, `b'a'` an access word or `virtual`, `b't'`
/// `template`, `b'w'` another word, `b'?'` anything else.
fn base_token(code: &[u8], at: usize) -> (u8, usize) {
    let rest = &code[at..];
    if let Some(&(token, kind)) = BASE_PUNCT.iter().find(|(t, _)| rest.starts_with(t)) {
        return (kind, at + token.len());
    }
    if code[at] == b'#' {
        return (b' ', directive_end(code, at));
    }
    let len = rest
        .iter()
        .position(|&c| !(c.is_ascii_alphanumeric() || c == b'_'))
        .unwrap_or(rest.len());
    match rest.first() {
        Some(b) if b.is_ascii_alphabetic() || *b == b'_' => (word_kind(&rest[..len]), at + len),
        _ => (b'?', at),
    }
}

/// The kind of a word in a base clause (see `base_token`).
fn word_kind(word: &[u8]) -> u8 {
    WORD_KINDS
        .iter()
        .find(|(w, _)| *w == word)
        .map_or(b'w', |&(_, kind)| kind)
}

/// Past the line break that ends the directive at `at`, or the end of `code`:
/// a `\` before a break continues it.
fn directive_end(code: &[u8], mut at: usize) -> usize {
    while let Some(off) = code[at..].iter().position(|&b| b == b'\n') {
        let brk = at + off;
        let back = if brk > at && code[brk - 1] == b'\r' {
            brk - 1
        } else {
            brk
        };
        if back <= at || code[back - 1] != b'\\' {
            return brk + 1;
        }
        at = brk + 1;
    }
    code.len()
}

/// Whether a bracketed group `(…)`, `[…]` or `<…>` opening at `at` closes,
/// and past its close or where the reading stopped. In
/// parentheses and brackets `<` and `>` are no brackets (`Bar<(a > b)>`); in
/// angles `<<` is a shift and the `>` of `->` no close (`Bar<1<<2>`,
/// `Bar<x->y>`). Not ok at a close that does not match its open.
fn group_end(code: &[u8], at: usize) -> (bool, usize) {
    let mut closes: Vec<u8> = vec![];
    let mut i = at;
    while i < code.len() {
        #[cfg(test)]
        HEAD_READ.with(|c| c.set(c.get() + 1));
        let top = closes.last().copied();
        if top == Some(b'>') && code[i..].starts_with(b"<<") {
            i += 2;
            continue;
        }
        if let Some(close) = opens(code[i], top) {
            closes.push(close);
        } else if is_close(code, i, top) {
            if closes.pop() != Some(code[i]) {
                return (false, i);
            }
            if closes.is_empty() {
                return (true, i + 1);
            }
        }
        i += 1;
    }
    (false, i)
}

/// The close of the group `b` opens, in a group whose innermost open waits
/// for `top`: a `<` opens one only in angles or as the first open.
fn opens(b: u8, top: Option<u8>) -> Option<u8> {
    match b {
        b'(' => Some(b')'),
        b'[' => Some(b']'),
        b'<' if top.is_none() || top == Some(b'>') => Some(b'>'),
        _ => None,
    }
}

/// Whether the byte at `at` closes a group, in one whose innermost open waits
/// for `top`: a `>` only in angles and not after a `-`.
fn is_close(code: &[u8], at: usize, top: Option<u8>) -> bool {
    match code[at] {
        b')' | b']' => true,
        b'>' => top == Some(b'>') && code[at - 1] != b'-',
        _ => false,
    }
}

/// Whether `ty`, group 6 of a `CPP_MACRO` match, can follow a macro as a
/// type: its first word is no `keyword`, is not `operator`, does not start
/// with `__` (`__stdcall`) and is not spelled like a macro, as `CALLBACK` in
/// `LRESULT CALLBACK f()` is.
fn plain_type(ty: &[u8]) -> bool {
    let word = ty
        .strip_prefix(b"::")
        .unwrap_or(ty)
        .split(|&b| !(b.is_ascii_alphanumeric() || b == b'_'))
        .next()
        .unwrap_or_default();
    let macro_like = word.len() > 1 && word[0].is_ascii_uppercase() && all_caps(word);
    !(keyword(word) || word == b"operator" || word.starts_with(b"__") || macro_like)
}

/// Whether `m` has only A-Z, 0-9 and `_`.
fn all_caps(m: &[u8]) -> bool {
    m.iter()
        .all(|&b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

/// The names `code` declares as types: every `DECLARATOR` name in the
/// groups of every `TYPES` match.
fn declared_types(code: &[u8]) -> HashSet<&[u8]> {
    static RES: OnceLock<(regex::bytes::Regex, regex::bytes::Regex)> = OnceLock::new();
    let (types, declarator) = RES.get_or_init(|| {
        (
            regex::bytes::Regex::new(TYPES).expect("valid pattern"),
            regex::bytes::Regex::new(DECLARATOR).expect("valid pattern"),
        )
    });
    types
        .captures_iter(code)
        .flat_map(|c| c.iter().skip(1).flatten().collect::<Vec<_>>())
        .flat_map(|g| declarator.captures_iter(g.as_bytes()))
        .filter_map(|c| c.get(1))
        .map(|g| g.as_bytes())
        .collect()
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
        let keys: HashSet<&str> = fixture
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .filter(|&k| k != "cases")
            .collect();
        assert_eq!(keys, SHARED.iter().map(|&(k, _)| k).collect());
        for &(key, pattern) in SHARED {
            assert_eq!(
                pattern.strip_prefix("(?-u)"),
                fixture[key].as_str(),
                "the {key} pattern differs from the fixture's"
            );
        }
        let cases = fixture["cases"].as_array().expect("cases");
        assert!(cases.len() > 1000, "{} cases", cases.len());
        let blanked = cases.iter().filter(|c| !c["blanked"].is_null()).count();
        assert!(blanked > 500, "{blanked} blanked");
        for case in cases {
            let src = case["source"].as_str().expect("source");
            assert_eq!(blank(src).as_deref(), case["blanked"].as_str(), "{src:?}");
        }
    }

    #[test]
    fn every_pattern_compiles_within_the_size_limit() {
        for &(key, pattern) in SHARED {
            regex::bytes::Regex::new(pattern).unwrap_or_else(|e| panic!("the {key} pattern: {e}"));
        }
    }

    /// The length a long class head's unit is repeated to, and how many times
    /// longer the longest head is.
    const HEAD_BYTES: usize = 13_000;
    const SCALE: usize = 8;

    /// anagnosis tests/test_units.py's long class heads: what stands before
    /// the unit, the unit repeated, and whether the head opens a class body.
    const HEAD_UNITS: &[(&str, &str, bool)] = &[
        ("", " final", true),
        ("", " FOO", true),
        ("", " FOO(1)", true),
        ("", " __attribute__((x))", true),
        ("", " Ab", false),
        ("", "<a", false),
        ("", "<", false),
        ("", "<a<b>", false),
        ("", "<a>", false),
        (" : A", " : public B", true),
        (" : A", ", public B<C<D>>::E", true),
        (" : A", ", virtual ::B...", true),
        (" : A", ", MACRO(B)", true),
        (" : A", "::template B<(a > b)>", true),
        (" : A", " public", false),
        (" : A", "<B", false),
        (" : A<", "(a > b)<<", false),
        ("", "\n#if x \\\n y", true),
        ("", "\n#x\\\r\n", true),
        ("", "\n#x\\\r", true),
        ("", "\n#x\\", true),
    ];

    #[test]
    fn a_class_head_past_100_kb_opens_its_body_as_a_short_one_would() {
        const CTOR: &str = "{ KOKKOS_FUNCTION Foo() {} };";
        for &(lead, unit, opens) in HEAD_UNITS {
            let head = format!(
                "struct Foo{lead}{}",
                unit.repeat(SCALE * (HEAD_BYTES / unit.len()))
            );
            assert!(head.len() > 100_000);
            let src = format!("{head}\n\n{CTOR}");
            let blanked = opens.then(|| src.replace("KOKKOS_FUNCTION", &" ".repeat(15)));
            assert_eq!(blank(&src), blanked, "{lead:?} {unit:?}");
            assert_eq!(
                blank(&format!("{head}\n\n (\n{CTOR}")),
                None,
                "{lead:?} {unit:?}"
            );
        }
    }

    /// A class head that opens a body is read to its end, and `SCALE` times
    /// its length reads at most `SCALE` times the bytes (see `HEAD_READ`): a
    /// fixed count plus a count per unit, where a loop in `bases` or
    /// `group_end` that rereads its input reads up to `SCALE` squared.
    #[test]
    fn a_class_head_is_read_in_linear_time() {
        for &(lead, unit, _) in HEAD_UNITS.iter().filter(|u| u.2) {
            let n = HEAD_BYTES / unit.len();
            let [small, large] = [n, SCALE * n].map(|k| {
                let head = format!("struct Foo{lead}{}", unit.repeat(k));
                HEAD_READ.with(|c| c.set(0));
                let name = class_head(head.as_bytes());
                let read = HEAD_READ.with(|c| c.get());
                assert_eq!(name, Some(&b"Foo"[..]), "{lead:?} {unit:?}");
                assert!(read >= head.len(), "{lead:?} {unit:?}: {read}");
                read
            });
            assert!(large <= SCALE * small, "{lead:?} {unit:?}: {small} {large}");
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
        let python =
            python.unwrap_or_else(|| panic!("neither python3 nor python runs to check {script}"));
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
    fn a_macro_before_a_plain_type_or_constructor_no_longer_breaks_the_parse() {
        let (tree, n) = parses("struct Foo {\n  KOKKOS_FUNCTION Foo() {}\n  KOKKOS_FUNCTION size_t f() const { return 1; }\n  KOKKOS_INLINE_FUNCTION Scalar g() { return 1; }\n  KOKKOS_FUNCTION Foo<int> h() { return {}; }\n  KOKKOS_FUNCTION decltype(auto) k() { return 1; }\n};\nint g() { return 0; }\n");
        let root = tree.root_node();
        assert!(!root.has_error(), "{}", root.to_sexp());
        assert_eq!(n, 2);
        // the constructor reads as one, not as a function returning the macro
        let ctor = root
            .child(0)
            .and_then(|c| c.child_by_field_name("body"))
            .and_then(|b| b.named_child(0))
            .expect("ctor");
        assert!(
            ctor.child_by_field_name("type").is_none(),
            "{}",
            ctor.to_sexp()
        );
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
