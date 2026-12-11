//! P4: cross-file def→use. `helper` is defined in util.py but that file is
//! listed *second*; only a cross-file edge can pull its definition ahead of the
//! use in main.py (listed first).
mod fixture;
use fixture::run_json;
use ordo_diff::model::Input;

fn input(cross_file: bool) -> Input {
    let j = serde_json::json!({
        "changes": [
            { "path": "main.py", "old": "# m\n", "new": "# m\nx = helper()\n" },
            { "path": "util.py", "old": "# u\n", "new": "# u\ndef helper():\n    return 1\n" }
        ],
        "options": { "strategy": "comprehension", "cross_file": cross_file }
    });
    serde_json::from_value(j).unwrap()
}

fn pos(out: &ordo_diff::model::Output, path: &str) -> usize {
    out.order.iter().position(|o| o.path == path).unwrap()
}

#[test]
fn cross_file_orders_def_before_use() {
    let out = ordo_diff::run(input(true));
    assert!(
        pos(&out, "util.py") < pos(&out, "main.py"),
        "with cross_file, util.py's helper definition must precede its use in main.py; order: {:?}",
        out.order
    );
    let why: Vec<&str> = out.edges.iter().map(|e| e.why.as_str()).collect();
    assert_eq!(why, vec!["def→use: helper"], "exactly one cross-file edge");
}

#[test]
fn cross_file_off_keeps_input_file_order() {
    let out = ordo_diff::run(input(false));
    assert!(
        pos(&out, "main.py") < pos(&out, "util.py"),
        "without cross_file, files keep input order; order: {:?}",
        out.order
    );
    assert!(
        out.edges.is_empty(),
        "cross_file off means no edges at all, not merely none naming helper: {:?}",
        out.edges
    );
}

#[test]
fn cross_file_rationale_names_the_other_file() {
    let out = ordo_diff::run(input(true));
    let rats: Vec<&str> = out
        .files
        .iter()
        .flat_map(|f| f.hunks.iter().map(|h| h.rationale.as_str()))
        .collect();
    // both sides, exactly: `any` would have passed with one of the two missing
    assert_eq!(
        rats,
        vec![
            "uses helper, added in util.py",
            "adds helper, used in main.py"
        ],
        "each side names the other file"
    );
}

#[test]
fn a_name_two_files_both_define_seeds_no_edge() {
    // nothing here says which `View` a use means, and naming one of them sends
    // the reviewer to the wrong class
    let out = run_json(serde_json::json!({
        "changes": [
            { "path": "a.H", "old": "// a\n",
              "new": "// a\nstruct A\n{\n    using View = int;\n    View at(int i) { return i; }\n};\n" },
            { "path": "b.H", "old": "// b\n",
              "new": "// b\nstruct B\n{\n    using View = long;\n    View at(int i) { return i; }\n};\n" }
        ]
    }));
    assert!(
        !out.edges.iter().any(|e| e.why.contains("View")),
        "{:?}",
        out.edges
    );
}

#[test]
fn a_class_member_is_not_resolved_from_another_file() {
    // `key` here is a method of DonorGrid; the `key` in the other file is a
    // local of a different type. Matching them across files needs the imports
    // and qualifications the engine does not read, so it declines to guess.
    let out = run_json(serde_json::json!({
        "changes": [
            { "path": "grid.H", "old": "// g\n",
              "new": "// g\nstruct DonorGrid\n{\n    int key(int p) const { return p; }\n};\n" },
            { "path": "io.H", "old": "// i\n",
              "new": "// i\nvoid read()\n{\n    const char* key = lookup();\n    open(key);\n}\n" }
        ]
    }));
    assert!(
        !out.edges.iter().any(|e| e.why.contains("key")),
        "{:?}",
        out.edges
    );
    let rats: Vec<&str> = out
        .files
        .iter()
        .flat_map(|f| f.hunks.iter())
        .map(|h| h.rationale.as_str())
        .collect();
    assert!(
        !rats.iter().any(|r| r.contains("uses key, defined in")),
        "the rationale must not claim what the graph refused: {rats:?}"
    );
}

#[test]
fn a_file_scope_definition_still_reaches_another_file() {
    // the rule narrows guesses, it does not switch cross-file edges off
    let out = run_json(serde_json::json!({
        "changes": [
            { "path": "main.py", "old": "# m\n", "new": "# m\nx = helper()\n" },
            { "path": "util.py", "old": "# u\n", "new": "# u\ndef helper():\n    return 1\n" }
        ]
    }));
    assert!(
        out.edges.iter().any(|e| e.why.contains("helper")),
        "{:?}",
        out.edges
    );
}

#[test]
fn a_use_side_scope_does_not_block_the_edge() {
    // it is the *definition's* scope that decides whether a name resolves
    // across files: a file-scope `helper` still reaches a use that happens to
    // sit inside a class
    let out = run_json(serde_json::json!({
        "changes": [
            { "path": "util.py", "old": "# u\n", "new": "# u\ndef helper():\n    return 1\n" },
            { "path": "main.py", "old": "# m\n",
              "new": "# m\nclass Runner:\n    def go(self):\n        return helper()\n" }
        ]
    }));
    assert!(
        out.edges.iter().any(|e| e.why.contains("helper")),
        "{:?}",
        out.edges
    );
}

/// An alias is the name this file has; the definition keeps the name its own
/// file gave it. Matching the two on the bare text means an aliased import is
/// invisible to the graph — the identical change without `as h` gets an edge.
#[test]
fn an_aliased_import_still_reaches_its_definition() {
    let out = run_json(serde_json::json!({
        "changes": [
            { "path": "lib.py", "old": "def helper(x):\n    return x\n",
              "new": "def helper(x, y):\n    return x + y\n" },
            { "path": "use.py",
              "old": "from lib import helper as h\n\ndef run():\n    return h(1)\n",
              "new": "from lib import helper as h\n\ndef run():\n    return h(1, 2)\n" }
        ]
    }));
    assert_eq!(out.edges.len(), 1, "{:?}", out.edges);
}

/// The import says which file answers for a name. Without reading it, any
/// changed file defining the same name is fair game, and the rationale asserts
/// a provenance the source contradicts.
#[test]
fn a_definer_the_import_does_not_name_is_not_the_definition() {
    let out = run_json(serde_json::json!({
        "changes": [
            { "path": "one.py", "old": "def save(x):\n    return x\n",
              "new": "def save(x, y):\n    return x + y\n" },
            { "path": "caller.py",
              "old": "from two import save\n\ndef go():\n    return save(1)\n",
              "new": "from two import save\n\ndef go():\n    return save(1, 2)\n" }
        ]
    }));
    assert!(out.edges.is_empty(), "{:?}", out.edges);
    let rats: Vec<&String> = out
        .files
        .iter()
        .flat_map(|f| f.hunks.iter().map(|h| &h.rationale))
        .collect();
    assert!(
        !rats
            .iter()
            .any(|r| r.contains("one.py") || r.contains("caller.py")),
        "neither file may claim the other: {rats:?}"
    );
}

/// Two files defining one name is ambiguous only until something disambiguates
/// it. The import does, so the edge the ambiguity rule used to suppress is
/// exactly the one that should be drawn.
#[test]
fn an_import_disambiguates_a_name_two_files_define() {
    let out = run_json(serde_json::json!({
        "changes": [
            { "path": "one.py", "old": "def save(x):\n    return x\n",
              "new": "def save(x, y):\n    return x + y\n" },
            { "path": "two.py", "old": "def save(x):\n    return x\n",
              "new": "def save(x, y):\n    return x - y\n" },
            { "path": "caller.py",
              "old": "from one import save\n\ndef go():\n    return save(1)\n",
              "new": "from one import save\n\ndef go():\n    return save(1, 2)\n" }
        ]
    }));
    assert_eq!(out.edges.len(), 1, "{:?}", out.edges);
    let rats: Vec<&String> = out
        .files
        .iter()
        .flat_map(|f| f.hunks.iter().map(|h| &h.rationale))
        .collect();
    assert!(
        rats.iter()
            .any(|r| r.contains("uses save, defined in one.py")),
        "{rats:?}"
    );
    // and the file the import does not name stays out of it
    assert_eq!(
        rats.iter().filter(|r| r.contains("caller.py")).count(),
        1,
        "only the imported-from file may claim the use: {rats:?}"
    );
}

/// The `alias`/`name` field pairing is a convention the grammars share, so the
/// same fix has to hold outside python — javascript spells it
/// `import { helper as h }`, rust `use path::helper as h`.
#[test]
fn an_alias_reaches_its_definition_in_every_language_that_spells_one() {
    let cases = [
        (
            "lib.js",
            "export function helper(x) { return x; }\n",
            "export function helper(x, y) { return x + y; }\n",
            "use.js",
            "import { helper as h } from './lib';\n\nfunction run() { return h(1); }\n",
            "import { helper as h } from './lib';\n\nfunction run() { return h(1, 2); }\n",
        ),
        (
            "lib.rs",
            "pub fn helper(x: i32) -> i32 { x }\n",
            "pub fn helper(x: i32, y: i32) -> i32 { x + y }\n",
            "main.rs",
            "use crate::lib::helper as h;\n\nfn run() -> i32 { h(1) }\n",
            "use crate::lib::helper as h;\n\nfn run() -> i32 { h(1, 2) }\n",
        ),
    ];
    for (dp, do_, dn, up, uo, un) in cases {
        let out = run_json(serde_json::json!({
            "changes": [
                { "path": dp, "old": do_, "new": dn },
                { "path": up, "old": uo, "new": un }
            ]
        }));
        assert_eq!(out.edges.len(), 1, "{dp}: {:?}", out.edges);
    }
}

/// `from . import helper` names the package, not a module. Reading it as one
/// leaves a module with no file name in it, which matches nothing and drops
/// every edge the name match would have found.
#[test]
fn a_package_relative_import_names_no_module_and_blocks_nothing() {
    for imp in ["from . import helper", "from .. import helper"] {
        let out = run_json(serde_json::json!({
            "changes": [
                { "path": "pkg/lib.py", "old": "def helper(x):\n    return x\n",
                  "new": "def helper(x, y):\n    return x + y\n" },
                { "path": "pkg/use.py",
                  "old": format!("{imp}\n\ndef run():\n    return helper(1)\n"),
                  "new": format!("{imp}\n\ndef run():\n    return helper(1, 2)\n") }
            ]
        }));
        assert_eq!(out.edges.len(), 1, "`{imp}`: {:?}", out.edges);
    }
}

/// tasks-3uv.14: `element.angle` names a field of whatever `element` is. A
/// top-level `angle` in another changed file is a namesake, and taking it for
/// the definition bound two unrelated commits into one cluster.
#[test]
fn a_property_access_does_not_reach_a_namesake_in_another_file() {
    let out = run_json(serde_json::json!({ "changes": [
        { "path": "math.ts", "old": "export function other() { return 1; }\n",
          "new": "export function other() { return 1; }\nexport function angle(a: number) { return a; }\n" },
        { "path": "render.ts", "old": "export const draw = (element: any) => {\n  return 0;\n};\n",
          "new": "export const draw = (element: any) => {\n  return element.angle + 1;\n};\n" }
    ]}));
    assert!(out.edges.is_empty(), "{:?}", out.edges);
    assert_eq!(out.clusters.len(), 2, "{:?}", out.clusters);
    let r: Vec<&str> = out
        .files
        .iter()
        .flat_map(|f| &f.hunks)
        .map(|h| h.rationale.as_str())
        .collect();
    assert!(r.iter().all(|x| !x.contains("render.ts")), "{r:?}");
}

/// …and a bare mention of the same name still resolves: one plain spelling
/// anywhere in the group is enough.
#[test]
fn a_bare_mention_still_reaches_the_other_file() {
    let out = run_json(serde_json::json!({ "changes": [
        { "path": "math.ts", "old": "export function other() { return 1; }\n",
          "new": "export function other() { return 1; }\nexport function angle(a: number) { return a; }\n" },
        { "path": "render.ts", "old": "export const draw = () => {\n  return 0;\n};\n",
          "new": "export const draw = () => {\n  return angle(1);\n};\n" }
    ]}));
    let why: Vec<&str> = out.edges.iter().map(|e| e.why.as_str()).collect();
    assert_eq!(why, vec!["def→use: angle"], "{why:?}");
}

/// tasks-3uv.14: a doc's code fence keeps its edge — it puts the doc after the
/// code it documents — but an illustration is not participation in the change,
/// so it must not pull the doc into the code's cluster. One README mentioning
/// `Index` merged two unrelated ripgrep commits.
#[test]
fn a_doc_fence_orders_the_doc_without_joining_its_cluster() {
    let out = run_json(serde_json::json!({ "changes": [
        { "path": "config.py", "old": "def parse_cfg(p):\n    return 1\n",
          "new": "def parse_cfg(p, strict=False):\n    return 1\n" },
        { "path": "README.md", "old": "# Usage\n\n```python\nx = old_helper(1)\n```\n",
          "new": "# Usage\n\n```python\nx = parse_cfg(\"a.toml\", strict=True)\n```\n" }
    ]}));
    assert_eq!(
        out.edges.len(),
        1,
        "the ordering edge stays: {:?}",
        out.edges
    );
    assert_eq!(out.clusters.len(), 2, "{:?}", out.clusters);
}

fn two(a: (&str, &str), b: (&str, &str)) -> ordo_diff::model::Output {
    run_json(serde_json::json!({ "changes": [
        { "path": a.0, "old": "const x0 = 0;\n", "new": format!("const x0 = 0;\n{}", a.1) },
        { "path": b.0, "old": "const y0 = 0;\n", "new": format!("const y0 = 0;\n{}", b.1) }
    ]}))
}

/// tasks-3uv.37: execa 4b2e316e. `duplex` is a member of an object literal,
/// reached only as `addProperties.duplex`; a test that says `duplex` means
/// something of its own, not the member.
#[test]
fn an_object_member_is_not_a_definition_for_another_file() {
    let out = two(
        (
            "lib/handle.js",
            "const addProperties = {\n\tduplex: ({value}) => ({stream: value}),\n\twebTransform({value}) {\n\t\treturn {stream: value};\n\t},\n};\n",
        ),
        ("test/duplex.js", "function f(duplex) {}\nf(duplex);\n"),
    );
    assert!(out.edges.is_empty(), "{:?}", out.edges);
    let handle = out
        .files
        .iter()
        .find(|f| f.path == "lib/handle.js")
        .unwrap();
    let scopes: Vec<_> = handle.hunks[0]
        .symbols
        .iter()
        .map(|s| (s.name.as_str(), s.scope.as_deref()))
        .collect();
    assert!(
        scopes.contains(&("duplex", Some("addProperties"))),
        "{scopes:?}"
    );
}

/// …but an exported object's members are what other files import, so they
/// stay at file scope and still reach a bare use.
#[test]
fn an_exported_object_member_still_reaches_another_file() {
    let out = two(
        ("lib/api.js", "module.exports = {\n\tload: () => 1,\n};\n"),
        ("main.js", "const y = load();\n"),
    );
    let why: Vec<&str> = out.edges.iter().map(|e| e.why.as_str()).collect();
    assert_eq!(why, vec!["def→use: load"], "{why:?}");
}

/// tasks-3uv.37: execa da7aec7a. `const writable = new Writable(…)` inside a
/// test is that test's own variable; an export called `writable` in lib/ is a
/// namesake.
#[test]
fn a_file_that_binds_the_name_itself_does_not_reach_out() {
    let out = two(
        ("lib/early.js", "export const writable = () => 1;\n"),
        (
            "test/lines.js",
            "const run = async () => {\n\tconst writable = make();\n\tawait go(writable);\n};\n",
        ),
    );
    assert!(out.edges.is_empty(), "{:?}", out.edges);
    assert_eq!(out.clusters.len(), 2, "{:?}", out.clusters);
}

fn cpp(a: (&str, &str), b: (&str, &str)) -> ordo_diff::model::Output {
    run_json(serde_json::json!({ "changes": [
        { "path": a.0, "old": "int x0;\n", "new": format!("int x0;\n{}", a.1) },
        { "path": b.0, "old": "int y0;\n", "new": format!("int y0;\n{}", b.1) }
    ]}))
}

/// A header's prototype is a top-level `declaration`, so it looks like the
/// header binding the name itself; in c/c++ it is the link to the definition.
#[test]
fn a_header_prototype_still_reaches_its_definition() {
    let out = cpp(
        (
            "toSubFieldTemplates.C",
            "template<class T>\nint Foam::toSubField(const T& a)\n{\n    return 1;\n}\n",
        ),
        (
            "toSubField.H",
            "template<class T>\nint toSubField(const T& a);\n",
        ),
    );
    let why: Vec<&str> = out.edges.iter().map(|e| e.why.as_str()).collect();
    assert_eq!(why, vec!["def→use: toSubField"], "{why:?}");
}

/// `X<T>::size` is a member of X, and so is `Box::size` in a file that
/// defines class Box; `Foam::toSubField` may be a namespace function, so
/// other files still reach it by its bare name.
#[test]
fn only_a_class_qualifier_scopes_an_out_of_class_definition() {
    let member = cpp(
        (
            "Field.C",
            "template<class T>\nint Foam::Field<T>::size() const\n{\n    return 1;\n}\n",
        ),
        ("user.C", "int f()\n{\n    return size();\n}\n"),
    );
    assert!(member.edges.is_empty(), "{:?}", member.edges);
    let declared = cpp(
        (
            "Box.C",
            "class Box { int size() const; };\nint Box::size() const\n{\n    return 1;\n}\n",
        ),
        ("user.C", "int f()\n{\n    return size();\n}\n"),
    );
    assert!(declared.edges.is_empty(), "{:?}", declared.edges);
    let free = cpp(
        (
            "sub.C",
            "int Foam::toSubField(int a)\n{\n    return a;\n}\n",
        ),
        ("user.C", "int f()\n{\n    return toSubField(1);\n}\n"),
    );
    let why: Vec<&str> = free.edges.iter().map(|e| e.why.as_str()).collect();
    assert_eq!(why, vec!["def→use: toSubField"], "{why:?}");
}

/// Only the file's own classes, matched by their qualified name, close a
/// `Box::size`: a class in a header outside the change, or one in another
/// namespace, leaves it open. One open def keeps its group reachable.
#[test]
fn a_class_the_file_does_not_define_leaves_its_members_open() {
    let user = ("user.C", "int f()\n{\n    return size();\n}\n");
    let size = "int Box::size() const\n{\n    return 1;\n}\n";
    let header = cpp(("Box.C", size), user);
    assert_eq!(edges_of(&header), vec!["def→use: size"]);
    let elsewhere = cpp(
        (
            "Box.C",
            &format!("namespace geo {{ class Box {{ int size() const; }}; }}\n{size}"),
        ),
        user,
    );
    assert_eq!(edges_of(&elsewhere), vec!["def→use: size"]);
    let qualified = cpp(
        (
            "Box.C",
            "namespace geo { class Box { int size() const; }; }\nint geo::Box::size() const\n{\n    return 1;\n}\n",
        ),
        user,
    );
    assert!(qualified.edges.is_empty(), "{:?}", qualified.edges);
    let nested = cpp(
        (
            "Box.C",
            "struct Outer { struct Box { int size() const; }; };\nint Outer::Box::size() const\n{\n    return 1;\n}\n",
        ),
        user,
    );
    assert!(nested.edges.is_empty(), "{:?}", nested.edges);
    // an unnamed `typedef struct` is named by its typedef, a class behind an
    // export macro by the name after the macro
    for class in [
        "typedef struct { int size() const; } Box;\n",
        "class GEO_API Box { int size() const; };\n",
        "struct GEO_API Box : public Shape { int size() const; };\n",
        "class geo_api Box final { int size() const; };\n",
        "class GEO_API Box final : public A, private B { int size() const; };\n",
        "class GEO_API Box : public A, private B { int size() const; };\n",
    ] {
        let defined = cpp(("Box.C", &format!("{class}{size}")), user);
        assert!(defined.edges.is_empty(), "{class}: {:?}", defined.edges);
    }
    let mixed = cpp(
        (
            "Box.C",
            &format!("struct S {{ int size() const; }};\nint S::size() const\n{{\n    return 2;\n}}\n{size}"),
        ),
        user,
    );
    assert_eq!(edges_of(&mixed), vec!["def→use: size"]);
}

/// A typedef names a class it gives a body to, named or not; a function
/// returning a struct names none.
#[test]
fn a_typedef_names_a_class_a_struct_returning_function_does_not() {
    let user = ("user.C", "int f()\n{\n    return size();\n}\n");
    let size = "int Box::size() const\n{\n    return 1;\n}\n";
    let typedef = cpp(
        (
            "Box.C",
            &format!("typedef struct S {{ int size() const; }} Box;\n{size}"),
        ),
        user,
    );
    assert!(typedef.edges.is_empty(), "{:?}", typedef.edges);
    let function = cpp(
        (
            "Box.C",
            &format!("struct stat Box() {{ struct stat s; return s; }}\n{size}"),
        ),
        user,
    );
    assert_eq!(edges_of(&function), vec!["def→use: size"]);
}

/// `class API Box : public A, private B`, which tree-sitter once read as a
/// broken declaration, is a class of the file as `class Box : …` is: its
/// out-of-class `Box::size` is scoped by it and so closed to a bare
/// `size()` elsewhere, which reaches it when the file defines no `Box`.
#[test]
fn an_exported_class_with_two_bases_owns_its_out_of_class_member() {
    let user = ("user.C", "int f()\n{\n    return size();\n}\n");
    let size = "int Box::size() const\n{\n    return 1;\n}\n";
    assert_eq!(edges_of(&cpp(("Box.C", size), user)), vec!["def→use: size"]);
    for head in ["class GEO_API Box", "class Box"] {
        let file = format!("{head} : public A, private B {{ int size() const; }};\n{size}");
        let out = cpp(("Box.C", &file), user);
        assert!(out.edges.is_empty(), "{head}: {:?}", out.edges);
        let symbols: Vec<_> = out.files[0]
            .hunks
            .iter()
            .flat_map(|h| &h.symbols)
            .map(|s| (s.name.as_str(), s.kind.as_str(), s.scope.as_deref()))
            .collect();
        for want in [
            ("Box", "class_specifier", None),
            ("size", "function_definition", Some("Box")),
        ] {
            assert!(symbols.contains(&want), "{head}: {symbols:?}");
        }
    }
}

fn edges_of(out: &ordo_diff::model::Output) -> Vec<&str> {
    out.edges.iter().map(|e| e.why.as_str()).collect()
}

/// `util.Trim` in go and `ns.helper()` after `import * as ns` are qualified by
/// an import: the name is that package's own, not a field of some object.
#[test]
fn a_call_qualified_by_an_import_still_reaches_its_definition() {
    let go = run_json(serde_json::json!({ "changes": [
        { "path": "util/strs.go", "old": "package util\n",
          "new": "package util\n\nfunc Trim(s string) string {\n\treturn s\n}\n" },
        { "path": "main.go", "old": "package main\n\nimport \"example.com/app/util\"\n\nfunc a() {}\n",
          "new": "package main\n\nimport \"example.com/app/util\"\n\nfunc a() {\n\tutil.Trim(\"x\")\n}\n" }
    ]}));
    assert_eq!(edges_of(&go), vec!["def→use: Trim"]);
    let js = two(
        ("lib/helper.js", "export function helper() { return 1; }\n"),
        (
            "main.js",
            "import * as ns from './lib/helper.js';\nconst y = ns.helper();\n",
        ),
    );
    assert_eq!(edges_of(&js), vec!["def→use: helper"]);
    // a default import is an object: its member is not the package's own
    let obj = two(
        ("lib/port.js", "export function port() { return 1; }\n"),
        (
            "main.js",
            "import cfg from './config.js';\nconst y = cfg.port;\n",
        ),
    );
    assert!(edges_of(&obj).is_empty(), "{:?}", obj.edges);
}

/// A local of the same name in another function does not shadow a go
/// same-package call: only a binding the use can see stays local.
#[test]
fn a_local_elsewhere_in_the_file_does_not_block_a_same_package_call() {
    let pad: String = (0..6)
        .map(|i| format!("func f{i}() int {{\n\treturn {i}0\n}}\n\n"))
        .collect();
    let old = format!("package pkg\n\nfunc other() {{\n\tx := 1\n\t_ = x\n}}\n\n{pad}func use() int {{\n\treturn 0\n}}\n");
    let new = old
        .replace("x := 1\n\t_ = x", "s := 1\n\t_ = s")
        .replace("return 0\n}\n", "return s()\n}\n");
    let out = run_json(serde_json::json!({ "changes": [
        { "path": "pkg/a.go", "old": "package pkg\n", "new": "package pkg\n\nfunc s() int {\n\treturn 1\n}\n" },
        { "path": "pkg/b.go", "old": old, "new": new }
    ]}));
    assert!(edges_of(&out).contains(&"def→use: s"), "{:?}", out.edges);
}

/// `module.exports.api = {…}` is an export like `exports.api = {…}`: its
/// members stay at file scope.
#[test]
fn a_nested_module_exports_object_stays_at_file_scope() {
    let out = two(
        (
            "lib/api.js",
            "module.exports.api = {\n\tload: () => 1,\n};\n",
        ),
        ("main.js", "const y = load();\n"),
    );
    assert_eq!(edges_of(&out), vec!["def→use: load"]);
}

/// One function per file whose `return fetch(url)` line became `to`.
fn fetches(paths: &[&str], to: &[&str]) -> ordo_diff::model::Output {
    let changes: Vec<serde_json::Value> = paths
        .iter()
        .zip(to)
        .enumerate()
        .map(|(i, (path, to))| {
            serde_json::json!({ "path": path,
                "old": format!("def f{i}(url):\n    return fetch(url)\n"),
                "new": format!("def f{i}(url):\n    return {to}\n") })
        })
        .collect();
    run_json(serde_json::json!({ "changes": changes }))
}

fn same_edit_groups(out: &ordo_diff::model::Output) -> Vec<&ordo_diff::model::Group> {
    out.groups.iter().filter(|g| !g.files.is_empty()).collect()
}

#[test]
fn the_same_edit_in_three_files_reads_as_one_item() {
    let to = "fetch(url, timeout=30)";
    let out = fetches(&["a.py", "b.py", "c.py"], &[to, to, to]);
    let same = same_edit_groups(&out);
    assert_eq!(same.len(), 1, "{:?}", out.groups);
    let g = same[0];
    assert_eq!(g.files, vec!["a.py", "b.py", "c.py"]);
    assert_eq!(g.members.len(), 3);
    assert_eq!(g.reason, "same edit in 3 files: a.py, b.py, c.py");
    // read one after another, as one part of the change
    let order: Vec<&str> = out.order.iter().map(|o| o.hunk.as_str()).collect();
    let at = order.iter().position(|h| *h == g.members[0]).unwrap();
    assert_eq!(&order[at..at + 3], &g.members[..]);
    assert_eq!(out.clusters.len(), 1, "{:?}", out.clusters);
}

#[test]
fn similar_but_different_edits_stay_apart() {
    let out = fetches(
        &["a.py", "b.py", "c.py"],
        &[
            "fetch(url, timeout=30)",
            "fetch(url, timeout=60)",
            "fetch(url, retries=3)",
        ],
    );
    assert!(same_edit_groups(&out).is_empty(), "{:?}", out.groups);
    assert_eq!(out.groups.len(), 3);
}

/// One function per file whose `old` line became `new`.
fn lines(paths: &[&str], old: &[&str], new: &[&str]) -> ordo_diff::model::Output {
    let changes: Vec<serde_json::Value> = (0..paths.len())
        .map(|i| {
            serde_json::json!({ "path": paths[i],
                "old": format!("def f{i}(path):\n    {}\n", old[i]),
                "new": format!("def f{i}(path):\n    {}\n", new[i]) })
        })
        .collect();
    run_json(serde_json::json!({ "changes": changes }))
}

/// The same name swapped on lines that differ around it is still one edit.
#[test]
fn the_same_token_swap_on_different_lines_reads_as_one_item() {
    let out = lines(
        &["a.py", "b.py"],
        &["x = load_config(path)", "return [load_config(path), 1]"],
        &["x = read_settings(path)", "return [read_settings(path), 1]"],
    );
    let same = same_edit_groups(&out);
    assert_eq!(same.len(), 1, "{:?}", out.groups);
    assert_eq!(same[0].files, vec!["a.py", "b.py"]);
    assert_eq!(same[0].members.len(), 2);
}

/// A file with no grammar has no token run to key on; its whole line still
/// matches the line a parsed file swapped a name in.
#[test]
fn a_repeat_in_a_file_without_a_grammar_still_joins_by_its_lines() {
    let out = run_json(serde_json::json!({ "changes": [
        { "path": "a.py", "old": "def f0(path):\n    x = load_config(path)\n",
          "new": "def f0(path):\n    x = read_settings(path)\n" },
        { "path": "notes.txt", "old": "x = load_config(path)\n", "new": "x = read_settings(path)\n" }
    ]}));
    let same = same_edit_groups(&out);
    assert_eq!(same.len(), 1, "{:?}", out.groups);
    assert_eq!(same[0].files, vec!["a.py", "notes.txt"]);
}

/// The swap is keyed on both sides, and a swap too small to say anything
/// falls back to the whole line.
#[test]
fn a_different_or_trivial_token_swap_stays_apart() {
    let out = lines(
        &["a.py", "b.py"],
        &["x = load_config(path)", "return [load_config(path), 1]"],
        &[
            "x = read_settings(path)",
            "return [parse_settings(path), 1]",
        ],
    );
    assert!(same_edit_groups(&out).is_empty(), "{:?}", out.groups);
    let out = lines(
        &["a.py", "b.py"],
        &[
            "x = load_config(path, 1)",
            "return [load_config(path, 1), 1]",
        ],
        &[
            "x = load_config(path, 2)",
            "return [load_config(path, 2), 1]",
        ],
    );
    assert!(same_edit_groups(&out).is_empty(), "{:?}", out.groups);
}

/// Defs `f`, `h`, `g` of one file, twelve lines apart; `f` and `g` make the
/// same edit, `h` another.
fn one_file(f: &str, h: &str, g: &str) -> ordo_diff::model::Output {
    let pad = "\n".repeat(12);
    let src = |f: &str, h: &str, g: &str| {
        format!("def f(url):\n    return {f}\n{pad}def h(url):\n    return {h}\n{pad}def g(url):\n    return {g}\n")
    };
    let old = "fetch(url)";
    run_json(serde_json::json!({ "changes": [
        { "path": "a.py", "old": src(old, "len(url)", old), "new": src(f, h, g) }
    ]}))
}

#[test]
fn a_repeat_in_two_definitions_of_one_file_reads_as_one_item() {
    let to = "fetch(url, timeout=30)";
    let out = one_file(to, "len(url) + 1", to);
    let same = same_edit_groups(&out);
    assert_eq!(same.len(), 1, "{:?}", out.groups);
    let g = same[0];
    assert_eq!(g.files, vec!["a.py"]);
    assert_eq!(g.reason, "same edit in 2 places: a.py");
    let order: Vec<&str> = out.order.iter().map(|o| o.hunk.as_str()).collect();
    let at = order.iter().position(|h| *h == g.members[0]).unwrap();
    assert_eq!(&order[at..at + 2], &g.members[..], "{order:?}");
}

#[test]
fn a_different_edit_in_one_file_stays_apart() {
    let out = one_file(
        "fetch(url, timeout=30)",
        "len(url) + 1",
        "fetch(url, timeout=60)",
    );
    assert!(same_edit_groups(&out).is_empty(), "{:?}", out.groups);
    assert_eq!(out.groups.len(), 3);
}

/// Two hunks of one function already read together, as that function.
#[test]
fn a_repeat_inside_one_definition_keeps_its_definition_group() {
    let pad = "    x = 1\n".repeat(12);
    let out = run_json(serde_json::json!({ "changes": [
        { "path": "a.py",
          "old": format!("def f(url):\n    a = fetch(url)\n{pad}    b = fetch(url)\n"),
          "new": format!("def f(url):\n    a = fetch(url, timeout=30)\n{pad}    b = fetch(url, timeout=30)\n") }
    ]}));
    assert!(same_edit_groups(&out).is_empty(), "{:?}", out.groups);
    assert_eq!(out.groups.len(), 1);
    assert_eq!(out.groups[0].reason, "same definition: f");
}

#[test]
fn a_repeat_inside_a_file_and_across_files_counts_its_places() {
    let to = "fetch(url, timeout=30)";
    let out = run_json(serde_json::json!({ "changes": [
        { "path": "a.py",
          "old": format!("def f(url):\n    return fetch(url)\n{}def g(url):\n    return fetch(url)\n", "\n".repeat(12)),
          "new": format!("def f(url):\n    return {to}\n{}def g(url):\n    return {to}\n", "\n".repeat(12)) },
        { "path": "b.py", "old": "def k(url):\n    return fetch(url)\n", "new": format!("def k(url):\n    return {to}\n") }
    ]}));
    let same = same_edit_groups(&out);
    assert_eq!(same.len(), 1, "{:?}", out.groups);
    assert_eq!(
        same[0].reason,
        "same edit in 3 places across 2 files: a.py, b.py"
    );
    assert_eq!(same[0].files, vec!["a.py", "b.py"]);
}

/// What two new files have in common is boilerplate, not one edit.
#[test]
fn boilerplate_shared_by_new_files_is_not_a_same_edit() {
    // long enough to be cut at its definitions, so the shared head is a hunk
    let new = |name: &str| {
        let body = format!("    {name} = 0\n").repeat(70);
        format!("import logging\n\nLOGGER = logging.getLogger(__name__)\n\n\ndef {name}():\n{body}")
    };
    let out = run_json(serde_json::json!({ "changes": [
        { "path": "a.py", "old": "", "new": new("fa") },
        { "path": "b.py", "old": "", "new": new("fb") }
    ]}));
    assert!(
        out.files.iter().all(|f| f.hunks.len() > 1),
        "{:?}",
        out.files
    );
    assert!(same_edit_groups(&out).is_empty(), "{:?}", out.groups);
}

/// Taken out of a function it changed together with something else, the
/// repeated line would read as nothing; there it stays.
#[test]
fn a_repeat_sharing_its_definition_with_another_edit_stays_in_it() {
    let pad = "    x = 1\n".repeat(12);
    let to = "fetch(url, timeout=30)";
    let out = run_json(serde_json::json!({ "changes": [
        { "path": "a.py", "old": "def f0(url):\n    return fetch(url)\n", "new": format!("def f0(url):\n    return {to}\n") },
        { "path": "b.py", "old": "def f1(url):\n    return fetch(url)\n", "new": format!("def f1(url):\n    return {to}\n") },
        { "path": "c.py",
          "old": format!("def f2(url):\n    y = 0\n{pad}    return fetch(url)\n"),
          "new": format!("def f2(url):\n    y = 2\n{pad}    return {to}\n") }
    ]}));
    let same = same_edit_groups(&out);
    assert_eq!(same.len(), 1, "{:?}", out.groups);
    assert_eq!(same[0].files, vec!["a.py", "b.py"]);
    let c = out.files.iter().find(|f| f.path == "c.py").unwrap();
    assert_eq!(c.hunks.len(), 2);
    assert_eq!(c.hunks[0].group, c.hunks[1].group, "{:?}", c.hunks);
}

/// The joined edit waits for everything any of its files needs: only a.py's
/// `helper` is the one util.py adds, and b.py, which nothing holds back on
/// its own, still reads after it, beside a.py.
#[test]
fn a_same_edit_reads_after_the_definition_any_of_it_uses() {
    let edit = |path: &str, module: &str| {
        let old = format!(
            "from {module} import helper


def f():
    return old()
"
        );
        serde_json::json!({ "path": path, "old": old, "new": old.replace("old()", "helper()") })
    };
    let out = run_json(serde_json::json!({ "changes": [
        edit("a.py", "util"),
        edit("b.py", "other"),
        { "path": "util.py", "old": "def other():\n    return 1\n",
          "new": "def other():\n    return 1\n\n\ndef helper():\n    return 2\n" }
    ]}));
    assert_eq!(same_edit_groups(&out).len(), 1, "{:?}", out.groups);
    let paths: Vec<&str> = out.order.iter().map(|o| o.path.as_str()).collect();
    assert_eq!(paths, vec!["util.py", "a.py", "b.py"], "{:?}", out.edges);
}

/// A notice or an import repeated across files is one thing to skip, but says
/// nothing about whether the rest of those files' changes belong together.
#[test]
fn a_repeated_noise_edit_is_one_group_but_joins_no_clusters() {
    let out = run_json(serde_json::json!({ "changes": [
        { "path": "a.py", "old": "def fa():\n    return 1\n",
          "new": "import functools\n\n\ndef fa():\n    return 1\n" },
        { "path": "b.py", "old": "def fb():\n    return 1\n",
          "new": "import functools\n\n\ndef fb():\n    return 1\n" }
    ]}));
    let same = same_edit_groups(&out);
    assert_eq!(same.len(), 1, "{:?}", out.groups);
    let cluster_of = |id: &str| out.clusters.iter().position(|c| c.iter().any(|h| h == id));
    assert_ne!(
        cluster_of(&same[0].members[0]),
        cluster_of(&same[0].members[1]),
        "{:?}",
        out.clusters
    );
}

#[test]
fn the_file_strategy_keeps_a_same_edit_in_file_order() {
    let to = "fetch(url, timeout=30)";
    let mut input: Input = serde_json::from_value(serde_json::json!({ "changes": [
        { "path": "a.py", "old": "def f0(url):\n    return fetch(url)\n", "new": format!("def f0(url):\n    return {to}\n") },
        { "path": "b.py", "old": "x = 1\n", "new": "x = 2\n" },
        { "path": "c.py", "old": "def f2(url):\n    return fetch(url)\n", "new": format!("def f2(url):\n    return {to}\n") }
    ]}))
    .unwrap();
    input.options.strategy = ordo_diff::model::Strategy::File;
    let out = ordo_diff::run(input);
    assert!(same_edit_groups(&out).is_empty(), "{:?}", out.groups);
    let paths: Vec<&str> = out.order.iter().map(|o| o.path.as_str()).collect();
    assert_eq!(paths, vec!["a.py", "b.py", "c.py"]);
}
