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
        .filter(|s| s.name == name && s.kind != "class_specifier" && s.kind != "class_declaration")
        .map(|s| (s.kind.clone(), s.scope.clone()))
        .collect();
    v.sort();
    v
}

fn fns(scope: &str, n: usize) -> Vec<(String, Option<String>)> {
    vec![("function_definition".to_string(), Some(scope.to_string())); n]
}

#[test]
fn cpp_in_class_constructor_is_scoped_by_its_class() {
    let ctor = |body: &str| {
        let src = format!("namespace n {{ namespace m {{\nclass A {{\npublic:\n    {body}\n    double v;\n}};\n}} }}\n");
        named(&one("a.H", "", &src), "A")
    };
    assert_eq!(ctor("A(int x) {}"), fns("n.m.A", 1));
    assert_eq!(ctor("explicit A(double y) : v(y) {}"), fns("n.m.A", 1));
    assert_eq!(ctor("template <class T> A(T t) {}"), fns("n.m.A", 1));
    assert_eq!(ctor("KOKKOS_INLINE_FUNCTION A() {}"), fns("n.m.A", 1));

    let syms = one(
        "a.H",
        "",
        "namespace n {\nclass A {\n    A() {}\n    ~A() {}\n    class In { In(int) {} };\n};\n}\nclass Wizard {\npublic:\n    explicit Wizard(int a) : x(a) {}\n    int x;\n};\n",
    );
    assert_eq!(named(&syms, "A"), fns("n.A", 1));
    assert_eq!(named(&syms, "~A"), fns("n.A", 1));
    assert_eq!(named(&syms, "In"), fns("n.A.In", 1));
    assert_eq!(named(&syms, "Wizard"), fns("Wizard", 1));
    assert_eq!(syms.len(), 7, "{syms:?}");
}

#[test]
fn cpp_function_named_like_its_namespace_keeps_the_namespace_collapsed() {
    // not a constructor: the old collapse of a def named like its enclosing
    // scope still applies
    let syms = one("a.H", "", "namespace f {\nint f() { return 0; }\n}\n");
    assert_eq!(
        named(&syms, "f"),
        vec![("function_definition".to_string(), None)]
    );
}

#[test]
fn cpp_function_behind_a_macro_is_named_by_its_declarator() {
    // each line is one of tree-sitter-cpp's recoveries for a macro before a
    // qualified return type: an invented `::`, an ERROR holding the class,
    // the same ERROR inside a template type
    let cases = [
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
            None,
        ),
        (
            "KOKKOS_INLINE_FUNCTION std::uint64_t ns::Foo::cellKeyOf(int a) { return 0; }",
            "cellKeyOf",
            None,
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
    ];
    for (src, name, scope) in cases {
        let syms = one("a.H", "", &format!("{src}\n"));
        let got: Vec<_> = syms
            .iter()
            .map(|s| (s.name.as_str(), s.kind.as_str(), s.scope.as_deref()))
            .collect();
        assert_eq!(got, vec![(name, "function_definition", scope)], "{src}");
    }
}

#[test]
fn cpp_macro_does_not_change_an_out_of_class_definition() {
    // `Foo::f` may name a namespace, so it carries no scope with or without
    // the macro (see qualified_scope)
    for plain in [
        "std::uint64_t Foo::cellKeyOf(int a) { return 0; }",
        "template <class T> std::uint64_t G<T>::key2() { return 0; }",
    ] {
        let with = match plain.split_once("> ") {
            Some((tpl, rest)) if plain.starts_with("template") => {
                format!("{tpl}> KOKKOS_INLINE_FUNCTION {rest}\n")
            }
            _ => format!("KOKKOS_INLINE_FUNCTION {plain}\n"),
        };
        let (a, b) = (one("a.H", "", &format!("{plain}\n")), one("a.H", "", &with));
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
    // a destructor names its class; `A::operator<` may be a namespace's
    // operator, like any `A::f`
    assert_eq!(got, vec![("operator<", None), ("~A", Some("A"))]);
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
fn cpp_constructor_body_is_scoped_by_its_class_once() {
    // an in-class constructor's body and an out-of-class `A::A`'s both sit
    // in `n.A`, as before constructors got their class scope: no `n.A.A`
    let src = "namespace n {\nclass A {\n    A() {\n        struct Local { int v; };\n    }\n};\nA::A(int x) {\n    struct Other { int w; };\n}\n}\n";
    let syms = one("a.H", "", src);
    let scope_of = |name: &str| {
        syms.iter()
            .find(|s| s.name == name)
            .map(|s| s.scope.clone())
            .unwrap_or_else(|| panic!("{name} missing: {syms:?}"))
    };
    assert_eq!(scope_of("Local"), Some("n.A".to_string()));
    assert_eq!(scope_of("Other"), Some("n.A".to_string()));
    let edited = src
        .replace("int v;", "int v2;")
        .replace("int w;", "int w2;");
    let enclosing: Vec<_> = hunks("a.H", src, &edited)
        .into_iter()
        .map(|h| h.enclosing)
        .collect();
    assert_eq!(
        enclosing,
        vec![Some("n.A.Local".to_string()), Some("n.A.Other".to_string())]
    );
}
