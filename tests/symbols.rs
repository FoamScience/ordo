//! `symbols` field tests: name + tree-sitter kind + scope identity for each
//! definition a hunk introduces (mirrors `defines`, minus imports).
mod fixture;
use fixture::{hunks, run_json};
use ordo_diff::model::Symbol;

fn one(path: &str, old: &str, new: &str) -> Vec<Symbol> {
    hunks(path, old, new)
        .into_iter()
        .flat_map(|h| h.symbols)
        .collect()
}

#[test]
fn module_run_vs_method_run_are_distinct_symbols() {
    // the motivating case: same name, same kind, different scope
    let syms = one(
        "a.py",
        "",
        "def run():\n    pass\n\nclass A:\n    def run(self):\n        pass\n",
    );
    let module_run = syms
        .iter()
        .find(|s| s.name == "run" && s.scope.is_none())
        .expect("module-level run");
    let method_run = syms
        .iter()
        .find(|s| s.name == "run" && s.scope.as_deref() == Some("A"))
        .expect("A.run method");
    assert_eq!(module_run.kind, "function_definition");
    assert_eq!(method_run.kind, "function_definition");
    assert_ne!(
        (&module_run.kind, &module_run.scope),
        (&method_run.kind, &method_run.scope),
        "the two `run`s must be distinguishable by kind and/or scope"
    );
}

#[test]
fn symbol_scope_can_differ_from_hunk_enclosing() {
    // one hunk (a brand-new file) whose `enclosing` is the outer class A, but
    // a nested class B's method has its own deeper scope "A.B"
    let out = run_json(serde_json::json!({
        "changes": [{ "path": "a.py", "old": "",
            "new": "class A:\n    class B:\n        def run(self):\n            pass\n" }]
    }));
    let h = &out.files[0].hunks[0];
    assert_eq!(h.enclosing.as_deref(), Some("A"));

    let run_sym = h
        .symbols
        .iter()
        .find(|s| s.name == "run")
        .expect("run method");
    assert_eq!(run_sym.scope.as_deref(), Some("A.B"));
    assert_ne!(
        run_sym.scope.as_deref(),
        h.enclosing.as_deref(),
        "a symbol's own scope is not always the hunk's `enclosing`"
    );

    let class_a = h.symbols.iter().find(|s| s.name == "A").expect("class A");
    assert_eq!(class_a.kind, "class_definition");
    assert_eq!(class_a.scope, None, "top-level def has null scope");

    let class_b = h.symbols.iter().find(|s| s.name == "B").expect("class B");
    assert_eq!(class_b.scope.as_deref(), Some("A"));
}

#[test]
fn imported_names_are_excluded_from_symbols() {
    let syms = one(
        "a.py",
        "",
        "import os\nfrom sys import path\ndef helper():\n    return os.getpid()\n",
    );
    assert!(
        syms.iter().all(|s| s.name != "os" && s.name != "path"),
        "imports must not appear in symbols: {syms:?}"
    );
    let got: Vec<(&str, &str)> = syms
        .iter()
        .map(|s| (s.name.as_str(), s.kind.as_str()))
        .collect();
    assert_eq!(got, vec![("helper", "function_definition")]);
}

#[test]
fn named_arrow_function_is_a_definition() {
    let syms = one("a.js", "", "export const run = () => {\n  return 1;\n};\n");
    let got: Vec<(&str, &str)> = syms
        .iter()
        .map(|s| (s.name.as_str(), s.kind.as_str()))
        .collect();
    assert_eq!(got, vec![("run", "arrow_function")]);
}

#[test]
fn named_function_expression_is_a_definition() {
    let syms = one("a.js", "", "const inner = function () {\n  return 1;\n};\n");
    let got: Vec<(&str, &str)> = syms
        .iter()
        .map(|s| (s.name.as_str(), s.kind.as_str()))
        .collect();
    assert_eq!(got, vec![("inner", "function_expression")]);
}

#[test]
fn inline_anonymous_callback_is_not_a_definition() {
    let syms = one(
        "a.js",
        "",
        "const arr = [1, 2, 3];\nconst doubled = arr.map(x => x * 2);\npromise.then(() => {});\n",
    );
    assert!(
        syms.iter().all(|s| s.kind != "arrow_function"),
        "inline callbacks must stay anonymous/transparent: {syms:?}"
    );
    assert!(
        syms.iter().all(|s| s.name != "x"),
        "an arrow's own bare parameter must never be picked up as its name: {syms:?}"
    );
}

fn named(syms: &[Symbol], name: &str) -> Vec<(String, Option<String>)> {
    let mut v: Vec<_> = syms
        .iter()
        .filter(|s| s.name == name)
        .map(|s| (s.kind.clone(), s.scope.clone()))
        .collect();
    v.sort();
    v
}

fn fns(scope: &str, n: usize) -> Vec<(String, Option<String>)> {
    vec![("function_definition".to_string(), Some(scope.to_string())); n]
}

/// A class `name` in `outer` and its one constructor, as `named` lists them.
fn class_and_ctor(outer: Option<&str>, name: &str) -> Vec<(String, Option<String>)> {
    let inner = outer.map_or(name.to_string(), |o| format!("{o}.{name}"));
    let mut v = vec![("class_specifier".to_string(), outer.map(str::to_string))];
    v.extend(fns(&inner, 1));
    v
}

#[test]
fn cpp_in_class_constructor_is_scoped_by_its_class() {
    let ctor = |body: &str| {
        let src = format!("namespace n {{ namespace m {{\nclass A {{\npublic:\n    {body}\n    double v;\n}};\n}} }}\n");
        named(&one("a.H", "", &src), "A")
    };
    for body in [
        "A(int x) {}",
        "explicit A(double y) : v(y) {}",
        "template <class T> A(T t) {}",
        "KOKKOS_INLINE_FUNCTION A() {}",
        "#ifdef X\n    A(int x) {}\n#endif",
        "#ifdef X\n    KOKKOS_INLINE_FUNCTION A() {}\n#endif",
        "#ifdef X\n    template <class T> KOKKOS_FUNCTION A(T t) {}\n#endif",
    ] {
        assert_eq!(ctor(body), class_and_ctor(Some("n.m"), "A"), "{body}");
    }

    let syms = one(
        "a.H",
        "",
        "namespace n {\nclass A {\n    A() {}\n    ~A() {}\n    class In { In(int) {} };\n};\n}\nclass Wizard {\npublic:\n    explicit Wizard(int a) : x(a) {}\n    int x;\n};\n",
    );
    assert_eq!(named(&syms, "A"), class_and_ctor(Some("n"), "A"));
    assert_eq!(named(&syms, "~A"), fns("n.A", 1));
    assert_eq!(named(&syms, "In"), class_and_ctor(Some("n.A"), "In"));
    assert_eq!(named(&syms, "Wizard"), class_and_ctor(None, "Wizard"));
    assert_eq!(syms.len(), 7, "{syms:?}");

    let ext = one(
        "a.H",
        "",
        "extern \"C++\" {\nstruct A { A() {} };\nA::A(int) {}\n}\n",
    );
    let fd = ("function_definition".to_string(), Some("A".to_string()));
    assert_eq!(
        named(&ext, "A"),
        vec![fd, ("struct_specifier".to_string(), None)]
    );
}

#[test]
fn cpp_function_named_like_its_namespace_is_scoped_by_it() {
    // only a def directly under a def (a wrapper) collapses with it: `f` in
    // `namespace f` is f::f
    let syms = one("a.H", "", "namespace f {\nint f() { return 0; }\n}\n");
    assert_eq!(
        named(&syms, "f"),
        vec![("function_definition".to_string(), Some("f".to_string()))]
    );
}

/// (source, the function's name, its scope). Each macro row is one of
/// tree-sitter-cpp's recoveries for a macro before a qualified return type
/// (an invented `::`, an ERROR holding the class, the same ERROR inside a
/// template type) that lang::parse now blanks and reparses.
const MACRO_DECLARATORS: &[(&str, &str, Option<&str>)] = &[
    (
        "KOKKOS_INLINE_FUNCTION std::uint64_t cellKeyOf(int a) { return 0; }",
        "cellKeyOf",
        None,
    ),
    (
        "template <class T> KOKKOS_INLINE_FUNCTION std::vector<T> tk(T a) { return {}; }",
        "tk",
        None,
    ),
    (
        "KOKKOS_INLINE_FUNCTION std::uint64_t Foo::cellKeyOf(int a) { return 0; }",
        "cellKeyOf",
        Some("Foo"),
    ),
    (
        "KOKKOS_INLINE_FUNCTION std::uint64_t ns::Foo::cellKeyOf(int a) { return 0; }",
        "cellKeyOf",
        Some("ns.Foo"),
    ),
    (
        "template <class T> KOKKOS_INLINE_FUNCTION std::uint64_t G<T>::key2() { return 0; }",
        "key2",
        Some("G"),
    ),
    (
        "KOKKOS_INLINE_FUNCTION std::uint64_t Foo::Foo() {}",
        "Foo",
        Some("Foo"),
    ),
    ("a::b::C* mk() { return 0; }", "mk", None),
    ("a::b::C& mk2() { return c; }", "mk2", None),
    ("KOKKOS_FUNCTION a::b::C* mk() { return 0; }", "mk", None),
    ("KOKKOS_FUNCTION a::b::C& mk2() { return c; }", "mk2", None),
    // a mixed-case macro without an `_` is not blanked: these take PastReturn's route
    ("MyMac a::b::C* mk() { return 0; }", "mk", None),
    ("MyMac a::b::C& mk2() { return c; }", "mk2", None),
    (
        "MyMac std::uint64_t Foo::f() { return 0; }",
        "f",
        Some("Foo"),
    ),
    (
        "template <class T> MyMac std::uint64_t G<T>::key2() { return 0; }",
        "key2",
        Some("G"),
    ),
    // the class an ERROR holds survives a `::` without a scope after it
    (
        "MyMac std::uint64_t Foo:: ::f() { return 0; }",
        "f",
        Some("Foo"),
    ),
    // broken source with a real return type is no macro's recovery: its
    // ERROR is no class segment
    ("int Foo::bar baz::f() { return 0; }", "f", Some("Foo.bar")),
    // an ERROR of two names holds no one class segment
    (
        "MyMac std::uint64_t Foo Bar::f() { return 0; }",
        "f",
        Some("std.uint64_t"),
    ),
];

#[test]
fn cpp_function_behind_a_macro_is_named_by_its_declarator() {
    for &(src, name, scope) in MACRO_DECLARATORS {
        let syms = one("a.H", "", &format!("{src}\n"));
        let got: Vec<_> = syms
            .iter()
            .map(|s| (s.name.as_str(), s.kind.as_str(), s.scope.as_deref()))
            .collect();
        assert_eq!(got, vec![(name, "function_definition", scope)], "{src}");
    }
}

#[test]
fn cpp_macro_before_a_qualified_return_type_in_a_class_body() {
    let src = "namespace particode { namespace detail {\nstruct EfgAssembleBlock {\n  [[nodiscard]] KOKKOS_FUNCTION std::size_t scratch1() const { return 1; }\n  KOKKOS_INLINE_FUNCTION std::uint64_t g() { return 0; }\n  int after() { return 2; }\n};\n}\nstruct EfgVciCorrect { int scratch1() const { return 0; } };\nclass EfgMethod {};\n#define MY_DECL std::size_t n\nBOOL CMyClass::OnInit() { return 1; }\n}\n";
    let syms = one("a.H", "", src);
    let mut got: Vec<_> = syms
        .iter()
        .map(|s| (s.name.as_str(), s.scope.as_deref()))
        .collect();
    got.sort();
    assert_eq!(
        got,
        vec![
            ("EfgAssembleBlock", Some("particode.detail")),
            ("EfgMethod", Some("particode")),
            ("EfgVciCorrect", Some("particode")),
            ("MY_DECL", Some("particode")),
            ("OnInit", Some("particode.CMyClass")),
            ("after", Some("particode.detail.EfgAssembleBlock")),
            ("g", Some("particode.detail.EfgAssembleBlock")),
            ("scratch1", Some("particode.EfgVciCorrect")),
            ("scratch1", Some("particode.detail.EfgAssembleBlock")),
        ]
    );
}

/// (member, its name, scope beyond the enclosing one, scope in a class
/// body; None where the class body reports no such symbol, each row
/// saying why)
const MACRO_SHAPES: &[(&str, &str, &str, Option<&str>)] = &[
    (
        "KOKKOS_FUNCTION static std::size_t f() { return 1; }",
        "f",
        "",
        Some("A"),
    ),
    (
        "KOKKOS_FUNCTION constexpr std::size_t f() const { return 1; }",
        "f",
        "",
        Some("A"),
    ),
    (
        "KOKKOS_FUNCTION const std::size_t f() const { return 1; }",
        "f",
        "",
        Some("A"),
    ),
    (
        "KOKKOS_FUNCTION __host__ std::size_t f() const { return 1; }",
        "f",
        "",
        Some("A"),
    ),
    // by design: a prototype in a class body is not a symbol
    (
        "KOKKOS_FUNCTION virtual std::size_t f() const;",
        "f",
        "",
        None,
    ),
    (
        "KOKKOS_FUNCTION std::enable_if_t<(N>0), int> f() { return 1; }",
        "f",
        "",
        Some("A"),
    ),
    (
        "KOKKOS_FUNCTION typename T::value_type f() const { return 1; }",
        "f",
        "",
        Some("A"),
    ),
    (
        "MyKokkos_FUNCTION std::size_t f() const { return 1; }",
        "f",
        "",
        Some("A"),
    ),
    (
        "template<class T> KOKKOS_FUNCTION static std::size_t f() { return 1; }",
        "f",
        "",
        Some("A"),
    ),
    (
        "explicit KOKKOS_FUNCTION Foo(std::size_t n) {}",
        "Foo",
        "",
        Some("A"),
    ),
    // known limitation: `G<T>::key` is no member of a class body; there
    // it comes out as a symbol `G` in scope A, not `key`
    (
        "KOKKOS_FUNCTION std::function<void(int)> G<T>::key() const { return 1; }",
        "key",
        "G",
        None,
    ),
];

/// Where each of `MACRO_SHAPES` is tried, and the scope it encloses.
const MACRO_CONTEXTS: &[(&str, &str)] = &[
    (
        "struct A {\n  %\n  int after() { return 2; }\n};\nint g() { return 0; }\n",
        "A",
    ),
    (
        "namespace n { %\n int after() {return 2;} }\nint g(){return 0;}\n",
        "n",
    ),
    ("%\nint g(){return 0;}\n", ""),
    ("%\nint g(){return 0;}\n\nint broken( { ;)", ""),
];

#[test]
fn cpp_macro_shapes_keep_their_scope_in_every_context() {
    for &(shape, name, own, in_class) in MACRO_SHAPES {
        for (i, (wrap, outer)) in MACRO_CONTEXTS.iter().enumerate() {
            let syms = one("a.H", "", &wrap.replace('%', shape));
            let got: Vec<_> = syms
                .iter()
                .filter(|s| s.name == name)
                .map(|s| s.scope.clone().unwrap_or_default())
                .collect();
            let want: Vec<String> = match (i, in_class) {
                (0, None) => vec![],
                (0, Some(scope)) => vec![scope.to_string()],
                _ => vec![[*outer, own]
                    .iter()
                    .filter(|p| !p.is_empty())
                    .copied()
                    .collect::<Vec<_>>()
                    .join(".")],
            };
            assert_eq!(got, want, "{shape} in context {i}");
        }
    }
}

/// Declarations behind a macro the reparse blanks, each tried in a class
/// body and, where it is no member only, in a namespace and at top level.
const MACRO_MEMBERS: &[(&str, bool)] = &[
    ("KOKKOS_FUNCTION ~A() {}", true),
    ("KOKKOS_FUNCTION virtual ~A() {}", true),
    ("KOKKOS_FUNCTION A(std::size_t n): a(n) {}", true),
    ("KOKKOS_FUNCTION A(int n) noexcept : a(n), b{n} {}", true),
    ("KOKKOS_FUNCTION double eps(T x) const { return 1; }", false),
    (
        "KOKKOS_INLINE_FUNCTION unsigned long long h() { return 0; }",
        false,
    ),
    (
        "MyKokkos_FUNCTION std::size_t f() const { return 1; }",
        false,
    ),
];

#[test]
fn cpp_macro_before_a_declaration_reads_as_if_it_were_not_there() {
    let key = |src: &str| {
        let mut v: Vec<_> = one("a.H", "", src)
            .into_iter()
            .map(|s| (s.name, s.kind, s.scope))
            .collect();
        v.sort();
        v
    };
    for &(decl, member) in MACRO_MEMBERS {
        let (_, bare) = decl.split_once(' ').expect("a macro");
        let contexts: &[(&str, &str)] = if member {
            &MACRO_CONTEXTS[..1]
        } else {
            MACRO_CONTEXTS
        };
        for (wrap, _) in contexts {
            let want = key(&wrap.replace('%', bare));
            assert!(
                want.iter().any(|(_, k, _)| k == "function_definition"),
                "{bare}"
            );
            assert_eq!(key(&wrap.replace('%', decl)), want, "{decl} in {wrap:?}");
        }
    }
}

#[test]
fn cpp_names_no_macro_blanks_stay_put_in_a_file_with_an_error() {
    let clean = "BOOL CMyClass::OnInit() { return 1; }\nFOO_T ns::Foo::count = 0;\n#define MY_DECL std::size_t n\nns::TYPE Foo::operator bool() { return 1; }\nint h(UINT std::size_t n) { return 0; }\n";
    let key = |src: &str| {
        let mut v: Vec<_> = one("a.H", "", src)
            .into_iter()
            .filter(|s| s.name != "broken")
            .map(|s| (s.name, s.scope))
            .collect();
        v.sort();
        v
    };
    assert_eq!(key(&format!("{clean}int broken( {{ ;)\n")), key(clean));
}

#[test]
fn cpp_macro_does_not_change_an_out_of_class_definition() {
    // `Foo::f` is scoped by `Foo` with or without the macro
    for (plain, with) in [
        (
            "std::uint64_t Foo::cellKeyOf(int a) { return 0; }\n",
            "KOKKOS_INLINE_FUNCTION std::uint64_t Foo::cellKeyOf(int a) { return 0; }\n",
        ),
        (
            "template <class T> std::uint64_t G<T>::key2() { return 0; }\n",
            "template <class T> KOKKOS_INLINE_FUNCTION std::uint64_t G<T>::key2() { return 0; }\n",
        ),
    ] {
        let (a, b) = (one("a.H", "", plain), one("a.H", "", with));
        let key = |v: &[Symbol]| {
            v.iter()
                .map(|s| (s.name.clone(), s.scope.clone()))
                .collect::<Vec<_>>()
        };
        assert_eq!(key(&a), key(&b), "{plain}");
    }
}

#[test]
fn cpp_out_of_class_destructor_and_operator() {
    let syms = one(
        "a.C",
        "",
        "A::~A() {}\nbool A::operator<(const A& o) const { return true; }\n",
    );
    let got: Vec<_> = syms
        .iter()
        .map(|s| (s.name.as_str(), s.scope.as_deref()))
        .collect();
    assert_eq!(got, vec![("operator<", Some("A")), ("~A", Some("A"))]);
}

#[test]
fn cpp_qualified_definition_keeps_every_scope_segment() {
    for src in [
        "namespace a::b {\nint Foo::bar() { return 0; }\nint Baz::bar() { return 1; }\n}\n",
        "namespace a { namespace b {\nint Foo::bar() { return 0; }\nint Baz::bar() { return 1; }\n} }\n",
        "int a::b::Foo::bar() { return 0; }\nint a::b::Baz::bar() { return 1; }\n",
        "namespace a {\nint b::Foo::bar() { return 0; }\nint b::Baz::bar() { return 1; }\n}\n",
    ] {
        let syms = one("a.C", "", src);
        let mut got: Vec<_> = syms
            .iter()
            .map(|s| (s.name.as_str(), s.kind.as_str(), s.scope.as_deref()))
            .collect();
        got.sort();
        assert_eq!(
            got,
            vec![
                ("bar", "function_definition", Some("a.b.Baz")),
                ("bar", "function_definition", Some("a.b.Foo")),
            ],
            "{src}"
        );
    }
    let syms = one(
        "a.C",
        "",
        "namespace a::b {\nstruct S { int v; };\nint f() { return 0; }\n}\n",
    );
    let got: Vec<_> = syms
        .iter()
        .map(|s| (s.name.as_str(), s.scope.as_deref()))
        .collect();
    assert_eq!(got, vec![("S", Some("a.b")), ("f", Some("a.b"))]);
    // a qualifier spelled from an enclosing namespace does not repeat it
    let syms = one(
        "a.C",
        "",
        "namespace Foam { namespace kt {\nFoam::scalar Foam::kt::\nSchaeffer::nu\n(\n    int a\n) const\n{\n    return 1;\n}\n} }\n",
    );
    let got: Vec<_> = syms
        .iter()
        .map(|s| (s.name.as_str(), s.scope.as_deref()))
        .collect();
    assert_eq!(got, vec![("nu", Some("Foam.kt.Schaeffer"))]);
}

#[test]
fn java_constructor_is_scoped_by_its_class() {
    let syms = one(
        "A.java",
        "",
        "class A {\n    A(int x) {}\n    static class In {\n        In() {}\n    }\n    void A() {}\n}\n",
    );
    let ctors: Vec<_> = syms
        .iter()
        .filter(|s| s.kind == "constructor_declaration")
        .map(|s| (s.name.as_str(), s.scope.as_deref()))
        .collect();
    assert_eq!(ctors, vec![("A", Some("A")), ("In", Some("A.In"))]);
}

#[test]
fn cpp_constructor_body_is_scoped_by_its_constructor() {
    // an in-class constructor's body and an out-of-class `A::A`'s both sit
    // in `n.A.A`, like any function's body in its function
    let src = "namespace n {\nclass A {\n    A() {\n        struct Local { int v; };\n    }\n};\nA::A(int x) {\n    struct Other { int w; };\n}\n}\n";
    let syms = one("a.H", "", src);
    let scope_of = |name: &str| {
        syms.iter()
            .find(|s| s.name == name)
            .map(|s| s.scope.clone())
            .unwrap_or_else(|| panic!("{name} missing: {syms:?}"))
    };
    assert_eq!(scope_of("Local"), Some("n.A.A".to_string()));
    assert_eq!(scope_of("Other"), Some("n.A.A".to_string()));
    // the constructors themselves stay members of `n.A`, one symbol
    let ctors: Vec<_> = syms
        .iter()
        .filter(|s| s.name == "A" && s.kind == "function_definition")
        .map(|s| s.scope.as_deref())
        .collect();
    assert_eq!(ctors, vec![Some("n.A")]);
    // and a constructor's body still reaches another file's function
    let out = run_json(serde_json::json!({ "changes": [
        { "path": "a.H", "old": "// a\n",
          "new": "// a\nnamespace n {\nclass A {\n    A() { helper(); }\n};\nA::A(int x) { helper(); }\n}\n" },
        { "path": "util.H", "old": "// u\n", "new": "// u\nint helper() { return 1; }\n" }
    ]}));
    let why: Vec<&str> = out.edges.iter().map(|e| e.why.as_str()).collect();
    assert_eq!(why, vec!["def→use: helper"]);
    let edited = src
        .replace("int v;", "int v2;")
        .replace("int w;", "int w2;");
    let enclosing: Vec<_> = hunks("a.H", src, &edited)
        .into_iter()
        .map(|h| h.enclosing)
        .collect();
    assert_eq!(
        enclosing,
        vec![
            Some("n.A.A.Local".to_string()),
            Some("n.A.A.Other".to_string())
        ]
    );
}

fn scopes(src: &str) -> Vec<(String, String, Option<String>)> {
    one("a.C", "", src)
        .into_iter()
        .map(|s| (s.name, s.kind, s.scope))
        .collect()
}

fn fd(name: &str, scope: Option<&str>) -> (String, String, Option<String>) {
    (
        name.to_string(),
        "function_definition".to_string(),
        scope.map(str::to_string),
    )
}

#[test]
fn cpp_global_qualifier_drops_the_enclosing_scope() {
    for (src, scope) in [
        ("int ::a::Foo::f() { return 0; }\n", Some("a.Foo")),
        ("int ::Foo::f() { return 0; }\n", Some("Foo")),
        (
            "namespace n { int ::Foo::f() { return 0; } }\n",
            Some("Foo"),
        ),
        ("int ::f() { return 0; }\n", None),
    ] {
        assert_eq!(scopes(src), vec![fd("f", scope)], "{src}");
    }
}

/// A qualifier restarts at the innermost enclosing scope its first segment
/// names, whichever level that is; `Foo::Foo()`, `Foo::~Foo()` and
/// `Foo<T>::f` in `namespace Foo` name class Foo::Foo, `int Foo::Foo()` is
/// the namespace's function.
#[test]
fn cpp_qualifier_restart_at_an_enclosing_scope() {
    for (src, name, scope) in [
        (
            "namespace a { namespace b { int a::Foo::f() { return 0; } } }\n",
            "f",
            Some("a.Foo"),
        ),
        (
            "namespace a { namespace b { int b::Foo::f() { return 0; } } }\n",
            "f",
            Some("a.b.Foo"),
        ),
        (
            "namespace b { int a::b::f() { return 0; } }\n",
            "f",
            Some("b.a.b"),
        ),
        (
            "namespace Foo { int Foo::Foo() { return 0; } }\n",
            "Foo",
            Some("Foo"),
        ),
        ("namespace Foo { Foo::Foo() { } }\n", "Foo", Some("Foo.Foo")),
        (
            "namespace Foo { Foo::~Foo() { } }\n",
            "~Foo",
            Some("Foo.Foo"),
        ),
        (
            "namespace Foo { template<class T> int Foo<T>::f() { return 0; } }\n",
            "f",
            Some("Foo.Foo"),
        ),
    ] {
        assert_eq!(scopes(src), vec![fd(name, scope)], "{src}");
    }
}

/// A class named like its enclosing namespace is a scope of its own.
#[test]
fn cpp_class_named_like_its_namespace() {
    let names = |src: &str| -> Vec<(String, Option<String>)> {
        let mut got: Vec<_> = one("a.C", "", src)
            .into_iter()
            .map(|s| (s.name, s.scope))
            .collect();
        got.sort();
        got
    };
    let some = |s: &str| Some(s.to_string());
    assert_eq!(
        names("namespace a::b { struct b { int f(); }; int b::f() { return 0; } }\n"),
        vec![
            ("b".to_string(), some("a.b")),
            ("f".to_string(), some("a.b.b"))
        ]
    );
    assert_eq!(
        names("namespace Foo { struct Foo { Foo(); int f(); }; }\n"),
        vec![("Foo".to_string(), some("Foo"))]
    );
    assert_eq!(
        names("namespace Foo { class Foo { int g(); }; int Foo::g() { return 0; } }\n"),
        vec![
            ("Foo".to_string(), some("Foo")),
            ("g".to_string(), some("Foo.Foo"))
        ]
    );
}

#[test]
fn cpp_template_nested_and_declared_qualifiers() {
    assert_eq!(
        scopes("template<class T> int A<T>::B::f() { return 0; }\n"),
        vec![fd("f", Some("A.B"))]
    );
    assert_eq!(
        scopes("int Foo::bar() const;\n"),
        vec![(
            "bar".to_string(),
            "function_declaration".to_string(),
            Some("Foo".to_string())
        )]
    );
    let got = scopes(
        "struct Outer { struct Inner { int f(); }; };\nint Outer::Inner::f() { return 0; }\n",
    );
    assert_eq!(got.last(), Some(&fd("f", Some("Outer.Inner"))), "{got:?}");
}

#[test]
fn cpp_local_definitions_are_scoped_by_their_function() {
    // a struct or class inside a function body sits in that function's
    // scope plus its name, its qualifier included; a lambda adds nothing
    let src = "\
namespace p {
inline void C::run()
{
    struct Job { int a; };
    auto f = [&](int k) { struct L { int q; }; return k; };
}
C::C() { struct Inner { int z; }; }
A::~A() { struct Z { int z; }; }
void g() { class Local { int w; }; }
class D {
    D() { struct In { int i; }; }
    void m() { struct M { int m; }; }
};
namespace granular {
inline void Regime::pore(int& out,
                         int x) const
{
    if (x) { struct Group { int law, closure; }; }
}
}
}
";
    let mut got = scopes(src);
    got.sort();
    let def = |n: &str, k: &str, s: &str| (n.to_string(), k.to_string(), Some(s.to_string()));
    let mut want: Vec<_> = [
        fd("run", Some("p.C")),
        fd("C", Some("p.C")),
        fd("~A", Some("p.A")),
        fd("g", Some("p")),
        fd("D", Some("p.D")),
        fd("m", Some("p.D")),
        fd("pore", Some("p.granular.Regime")),
        def("D", "class_specifier", "p"),
        def("Local", "class_specifier", "p.g"),
        def("Job", "struct_specifier", "p.C.run"),
        def("L", "struct_specifier", "p.C.run"),
        def("Inner", "struct_specifier", "p.C.C"),
        def("Z", "struct_specifier", "p.A.~A"),
        def("In", "struct_specifier", "p.D.D"),
        def("M", "struct_specifier", "p.D.m"),
        def("Group", "struct_specifier", "p.granular.Regime.pore"),
    ]
    .into_iter()
    .collect();
    want.sort();
    assert_eq!(got, want);
}

#[test]
fn cpp_local_definitions_follow_the_scope_the_qualifier_names() {
    // a restated enclosing namespace names that namespace again (`A::f`
    // inside `namespace A` is A.f, not A.A.f); `::G::h` starts from the
    // root; a template's arguments drop; a local class's method opens its
    // own scope
    let src = "\
namespace a { namespace b {
void a::b::Foo::baz() { struct L1 { int q; }; }
} }
namespace A {
void A::f() { struct L2 { int q; }; }
}
void x::y::Bar::qux() { struct L3 { int q; }; }
template <class T> void Foo<T>::t() { struct L4 { int q; }; }
namespace n {
void ::G::h() { struct L5 { int q; }; }
}
void g() { struct S { void k() { struct L6 { int q; }; } }; }
";
    let mut got = scopes(src);
    got.sort();
    let st = |n: &str, s: &str| {
        (
            n.to_string(),
            "struct_specifier".to_string(),
            Some(s.to_string()),
        )
    };
    let mut want = vec![
        fd("baz", Some("a.b.Foo")),
        fd("f", Some("A")),
        fd("qux", Some("x.y.Bar")),
        fd("t", Some("Foo")),
        fd("h", Some("G")),
        fd("g", None),
        fd("k", Some("g.S")),
        st("L1", "a.b.Foo.baz"),
        st("L2", "A.f"),
        st("L3", "x.y.Bar.qux"),
        st("L4", "Foo.t"),
        st("L5", "G.h"),
        st("S", "g"),
        st("L6", "g.S.k"),
    ];
    want.sort();
    assert_eq!(got, want);
}

#[test]
fn java_constructor_body_is_scoped_by_its_constructor() {
    // a local class and an anonymous class's method in a constructor sit in
    // `A.A`, like a method's in `A.m`
    let syms = one(
        "A.java",
        "",
        "class A {\n    A() {\n        class L { void x() {} }\n        Runnable r = new Runnable() { public void run() {} };\n    }\n    void m() { class M {} }\n}\n",
    );
    let mut got: Vec<_> = syms
        .iter()
        .map(|s| (s.name.as_str(), s.kind.as_str(), s.scope.as_deref()))
        .collect();
    got.sort();
    assert_eq!(
        got,
        vec![
            ("A", "class_declaration", None),
            ("A", "constructor_declaration", Some("A")),
            ("L", "class_declaration", Some("A.A")),
            ("M", "class_declaration", Some("A.m")),
            ("m", "method_declaration", Some("A")),
            ("run", "method_declaration", Some("A.A")),
            ("x", "method_declaration", Some("A.A.L")),
        ]
    );
}

fn nesting_notes(src: &str) -> Vec<String> {
    run_json(serde_json::json!({
        "changes": [{ "path": "a.C", "old": "", "new": src }]
    }))
    .files
    .iter()
    .flat_map(|f| f.hunks.iter().flat_map(|h| h.notes.clone()))
    .filter(|n| n.starts_with("deeply nested"))
    .collect()
}

#[test]
fn cpp_qualifier_segments_are_not_nesting() {
    // `a::b::Foo::baz` nests its body one level, not four: its local struct
    // is at depth 1, and at depth 3 inside two namespaces
    assert_eq!(
        nesting_notes("void a::b::Foo::baz() { struct L { int q; }; }\n"),
        Vec::<String>::new()
    );
    assert_eq!(
        nesting_notes(
            "namespace a { namespace b {\nvoid c::Foo::baz() { struct L { int q; }; }\n} }\n"
        ),
        Vec::<String>::new()
    );
    // a, g, L, k really enclose M
    assert_eq!(
        nesting_notes(
            "namespace a {\nvoid x::y::F::g()\n{\n    struct L\n    {\n        void k() { struct M { int q; }; }\n    };\n}\n}\n"
        ),
        vec!["deeply nested (depth 4)".to_string()]
    );
}

fn sorted(src: &str) -> Vec<(String, String, Option<String>)> {
    let mut v = scopes(src);
    v.sort();
    v
}

fn spec(kind: &str, name: &str, scope: Option<&str>) -> (String, String, Option<String>) {
    (
        name.to_string(),
        kind.to_string(),
        scope.map(str::to_string),
    )
}

/// The heads of a class a macro exports, and the class each is.
const EXPORTED: &[(&str, &str)] = &[
    ("class API Foo", "class_specifier"),
    ("class Exp Foo", "class_specifier"),
    ("struct API Foo", "struct_specifier"),
    ("union API Foo", "union_specifier"),
    ("class API Foo : public Bar", "class_specifier"),
    ("class Exp Foo : public A, private B", "class_specifier"),
    (
        "class API Foo : public A, public ns::B<int>, C",
        "class_specifier",
    ),
    ("class Exp Foo final", "class_specifier"),
    ("class EXP Foo final : public Bar", "class_specifier"),
    (
        "class api_export Foo final : public A, public B",
        "class_specifier",
    ),
    ("struct API Foo final : A, B", "struct_specifier"),
    ("struct Exp Foo : public A, private B", "struct_specifier"),
    ("union API Foo final", "union_specifier"),
    (
        "template <class T>\nclass API Foo : public Bar<T>",
        "class_specifier",
    ),
];

/// `{head} {body};` at top level, in a namespace and in a class, with the
/// scope `Foo` gets and the symbols the wrapper adds.
fn wraps(head: &str, body: &str) -> Vec<(String, Option<&'static str>)> {
    vec![
        (format!("{head} {body};\n"), None),
        (format!("namespace n {{\n{head} {body};\n}}\n"), Some("n")),
        (
            format!("class O {{\n{head} {body};\n    int h() {{ return 3; }}\n}};\n"),
            Some("O"),
        ),
    ]
}

fn around(outer: Option<&str>) -> Vec<(String, String, Option<String>)> {
    match outer {
        Some("O") => vec![spec("class_specifier", "O", None), fd("h", Some("O"))],
        _ => vec![],
    }
}

/// `class API Foo …`, a class a macro exports, is the class `Foo` with its
/// members, whatever follows the name; `final` is no symbol.
#[test]
fn cpp_macro_exported_class_is_a_class_with_its_members() {
    let members = "{\npublic:\n    Foo() {}\n    int f() { return 1; }\n    struct In { int g() { return 2; } };\n}";
    for &(head, kind) in EXPORTED {
        for (src, outer) in wraps(head, members) {
            let own = outer.map_or("Foo".to_string(), |o| format!("{o}.Foo"));
            let mut want = vec![
                spec(kind, "Foo", outer),
                fd("Foo", Some(&own)),
                fd("f", Some(&own)),
                spec("struct_specifier", "In", Some(&own)),
                fd("g", Some(&format!("{own}.In"))),
            ];
            want.extend(around(outer));
            want.sort();
            assert_eq!(sorted(&src), want, "{src}");
        }
    }
}

/// The macro in a head of `EXPORTED`.
fn macro_of(head: &str) -> &str {
    let words: Vec<&str> = head.split_whitespace().collect();
    let at = words
        .iter()
        .rposition(|w| matches!(*w, "class" | "struct" | "union"))
        .expect("a class head");
    words[at + 1]
}

/// `src` reports what it does without `mac`.
fn as_without(src: &str, mac: &str) {
    let bare = src.replace(&format!(" {mac} "), " ");
    assert_eq!(sorted(src), sorted(&bare), "{src}");
}

/// An exported class with an empty body, or none, reports what it does
/// without its macro, when the file exports a class through that macro, or
/// the macro is spelled like an export macro.
#[test]
fn cpp_macro_exported_class_empty_or_only_declared() {
    for &(head, _) in EXPORTED {
        let mac = macro_of(head);
        let seen = format!("class {mac} Seen : public S {{ int s() {{ return 0; }} }};\n");
        let forward = !head.contains(':') && !head.contains("final");
        for body in ["{}", ""].into_iter().filter(|b| !b.is_empty() || forward) {
            for (src, _) in wraps(head, body) {
                as_without(&format!("{seen}{src}int z() {{ return 0; }}\n"), mac);
            }
        }
    }
    for mac in ["API", "GEO_API", "FOAM_EXPORT", "MY_DLL"] {
        for head in [format!("class {mac} Foo"), format!("struct {mac} Foo")] {
            for body in ["{}", ""] {
                for (src, _) in wraps(&head, body) {
                    as_without(&src, mac);
                }
            }
        }
    }
}

/// A variable of an elaborated type, which reads like a class a macro
/// exports with no body, reports what it did before exported classes were
/// recovered.
#[test]
fn cpp_elaborated_variables_are_no_exported_classes() {
    for (src, want) in [
        ("struct POINT p;\n", vec![]),
        ("struct SOCKADDR_IN addr;\n", vec![]),
        ("class Foo bar;\n", vec![]),
        ("struct POINT p{};\nclass Foo bar{};\n", vec![]),
        (
            "class O { struct T x; struct SOCKADDR_IN addr; };\n",
            vec![spec("class_specifier", "O", None)],
        ),
        (
            "int g() { struct stat st; return 0; }\n",
            vec![fd("g", None)],
        ),
        ("class Exp Foo;\n", vec![]),
    ] {
        assert_eq!(sorted(src), want, "{src}");
    }
}

/// An exported class and a macro before a qualified return type in one
/// file: both macros are blanked, the second time on the first's blanks.
#[test]
fn cpp_exported_class_beside_a_macro_return_type() {
    let src = "class API Foo : public Bar {\npublic:\n    KOKKOS_FUNCTION std::size_t f() const { return 1; }\n    int g() { return 2; }\n};\nKOKKOS_FUNCTION std::size_t h() { return 3; }\n";
    assert_eq!(
        sorted(src),
        vec![
            spec("class_specifier", "Foo", None),
            fd("f", Some("Foo")),
            fd("g", Some("Foo")),
            fd("h", None),
        ]
    );
}

/// A struct-typed variable, broken or braced, is no exported class; nor,
/// since they read alike, is a struct a lower-case macro exports with an
/// empty body or none.
#[test]
fn cpp_struct_typed_variables_stay_variables() {
    let g = "int g() { struct stat s{}; return 0; }\n";
    for src in [
        "struct X y int z;\n",
        "struct X y\n",
        "struct X y = 3 +;\n",
        "struct timespec t{};\n",
        "struct timespec t{0, 1};\n",
        "namespace n { struct timespec t{}; }\n",
        "struct stat s;\n",
        "class O { struct stat s; struct timespec t{}; };\n",
    ] {
        let src = format!("{src}{g}");
        let got = sorted(&src);
        let got: Vec<_> = got.iter().filter(|s| s.0 != "O").collect();
        assert_eq!(got, vec![&fd("g", None)], "{src}");
    }
}

#[test]
fn cpp_macro_return_type_and_struct_return_stay_functions() {
    assert_eq!(
        sorted("EXPORT int f() { return 0; }\nstruct stat g() { struct stat s; return s; }\nstruct timespec t{0, 1};\n"),
        vec![fd("f", None), fd("g", None)]
    );
}

#[test]
fn cpp_typedef_struct_symbols() {
    assert_eq!(
        sorted(
            "typedef struct { int a; } Box;\ntypedef struct S { int f() { return 1; } } Pair;\n"
        ),
        vec![
            spec("type_definition", "Box", None),
            spec("type_definition", "Pair", None),
            spec("struct_specifier", "S", Some("Pair")),
            fd("f", Some("Pair.S")),
        ]
    );
}

/// The def→use edges from `util.C` calling `f()` to `a.H` holding `src`.
fn edges_to_f(src: &str) -> Vec<String> {
    run_json(serde_json::json!({ "changes": [
        { "path": "a.H", "old": "// a\n", "new": format!("// a\n{src}") },
        { "path": "util.C", "old": "// u\n", "new": "// u\nint g() { return f(); }\n" }
    ]}))
    .edges
    .into_iter()
    .map(|e| e.why)
    .collect()
}

/// Every name a typedef gives a struct is a class of the file, so `B::f` is
/// its member, closed to other files; a pointer alias names no class.
#[test]
fn cpp_every_typedef_name_of_a_struct_is_a_class() {
    for (decl, open) in [
        ("typedef struct { int f(); } A, B;\n", false),
        ("typedef struct { int f(); } *BP, B;\n", false),
        ("typedef struct S { int f(); } A, *AP, B;\n", false),
        // an all-pointer typedef: the struct it points to has no name
        ("typedef struct { int f(); } *B;\n", true),
        // a function returning a struct is no class `B`
        ("struct stat B() { struct stat s; return s; }\n", true),
        ("", true),
    ] {
        let want: Vec<String> = if open {
            vec!["def→use: f".to_string()]
        } else {
            vec![]
        };
        assert_eq!(
            edges_to_f(&format!("{decl}int B::f() {{ return 1; }}\n")),
            want,
            "{decl}"
        );
    }
}

/// A macro standing alone before an access specifier (`Q_OBJECT`) is no
/// member `public`, and the members after it stay the class's.
#[test]
fn cpp_lone_macro_before_an_access_specifier() {
    for access in [
        "public",
        "protected",
        "private",
        "public slots",
        "private Q_SLOTS",
    ] {
        for head in ["class Foo", "class Foo : public QObject"] {
            let body = format!("{{\n    Q_OBJECT\n{access}:\n    int x;\n    Foo() {{}}\n    int f() {{ return 1; }}\n}}");
            for (src, outer) in wraps(head, &body) {
                let own = outer.map_or("Foo".to_string(), |o| format!("{o}.Foo"));
                let mut want = vec![
                    spec("class_specifier", "Foo", outer),
                    fd("Foo", Some(&own)),
                    fd("f", Some(&own)),
                ];
                want.extend(around(outer));
                want.sort();
                assert_eq!(sorted(&src), want, "{src}");
            }
        }
    }
    // a member typed by a macro keeps its name, and `public` with no `:`
    // after it is no access specifier
    assert_eq!(
        sorted("class O {\n    T public;\n    int g() { return 1; }\n};\n"),
        vec![spec("class_specifier", "O", None), fd("g", Some("O"))]
    );
    assert_eq!(
        sorted("class O {\n    INT pub;\npublic:\n    int g() { return 1; }\n};\n"),
        vec![spec("class_specifier", "O", None), fd("g", Some("O"))]
    );
}

/// An exported class whose head `#ifdef` splits is the class with its
/// members, at top level and in a namespace, whatever its body holds; a
/// member defined after the namespace keeps its scope.
#[test]
fn cpp_exported_class_head_split_by_ifdef() {
    let heads = [
        (
            "class API Foo : public B",
            "class API Foo : public C",
            "class_specifier",
        ),
        (
            "class API Foo",
            "class API Foo : public C",
            "class_specifier",
        ),
        (
            "struct API Foo : B",
            "struct API Foo : C",
            "struct_specifier",
        ),
    ];
    let bodies = [
        ("public:\n    int f() { return 1; }\n", true),
        ("public:\n    int f();\n", false),
    ];
    for (first, second, kind) in heads {
        for (body, inline) in bodies {
            let class = format!("#ifdef X\n{first} {{\n#else\n{second} {{\n#endif\n{body}}};\n");
            for outer in [None, Some("N")] {
                let src = match outer {
                    None => format!("{class}int z() {{ return 0; }}\n"),
                    Some(n) => {
                        format!("namespace {n} {{\n{class}}}\nint {n}::Foo::g() {{ return 2; }}\n")
                    }
                };
                let own = outer.map_or("Foo".to_string(), |o| format!("{o}.Foo"));
                let mut want = vec![spec(kind, "Foo", outer)];
                if inline {
                    want.push(fd("f", Some(&own)));
                }
                want.push(match outer {
                    None => fd("z", None),
                    Some(_) => fd("g", Some(&own)),
                });
                want.sort();
                assert_eq!(sorted(&src), want, "{src}");
            }
        }
    }
}

/// A def after an `#ifdef`-split exported head keeps its rows: a change to
/// it is the hunk it is without the macro, in LF and CRLF files.
#[test]
fn cpp_def_after_an_ifdef_split_head_keeps_its_rows() {
    let file = |mac: &str, z: &str| {
        format!("#ifdef X\nclass {mac}Foo : public B {{\n#else\nclass {mac}Foo : public C {{\n#endif\npublic:\n    int f() {{ return 1; }}\n}};\n\nint y() {{ return 7; }}\n\nint z() {{ return {z}; }}\n")
    };
    let key = |old: &str, new: &str| {
        hunks("a.H", old, new)
            .into_iter()
            .map(|h| (h.new_range, h.enclosing, h.defines, h.category))
            .collect::<Vec<_>>()
    };
    for eol in ["\n", "\r\n"] {
        let crlf = |s: String| s.replace('\n', eol);
        let plain = key(&crlf(file("", "0")), &crlf(file("", "1")));
        assert_eq!(plain.len(), 1, "{plain:?}");
        assert_eq!(plain[0].1.as_deref(), Some("z"), "{plain:?}");
        assert_eq!(plain[0].2, vec!["z".to_string()], "{plain:?}");
        assert_eq!(
            key(&crlf(file("API ", "0")), &crlf(file("API ", "1"))),
            plain,
            "{eol:?}"
        );
        assert_eq!(
            sorted(&crlf(file("API ", "0"))),
            vec![
                spec("class_specifier", "Foo", None),
                fd("f", Some("Foo")),
                fd("y", None),
                fd("z", None),
            ],
            "{eol:?}"
        );
    }
}
