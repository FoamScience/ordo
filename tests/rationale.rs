//! P10 rationale-pattern tests.
//!
//! Assertions here are exact lists wherever the fixture has a determinate
//! shape. The advisory-catalogue tests below are the deliberate exception: each
//! feeds a file stuffed with many flagged constructs and asserts that one of
//! them is detected, so membership is the claim being made. Pinning those to a
//! full list would make every one of them fail whenever an unrelated advisory
//! is added — churn with no signal.
use ordo_diff::model::{FindingSource, Level};
mod fixture;
use fixture::{rationales_json as rationales, run_json};

#[test]
fn p3_adds_new_def_vs_edits_existing_body() {
    // a.py: f already exists, only its body changes → "edits f"
    // b.py: g is brand new → "adds g"
    let rats = rationales(serde_json::json!({
        "changes": [
            { "path": "a.py", "old": "def f():\n    x = 1\n    return x\n", "new": "def f():\n    x = 2\n    return x\n" },
            { "path": "b.py", "old": "", "new": "def g():\n    return 3\n" }
        ]
    }));
    assert_eq!(rats, vec!["changes 1 → 2 in f", "adds g"]);
}

#[test]
fn p4_signature_and_type_changes() {
    let rats = rationales(serde_json::json!({
        "changes": [
            { "path": "a.py", "old": "def f(a):\n    return a\n", "new": "def f(a, b):\n    return a\n" },
            { "path": "b.py", "old": "class C:\n    x = 1\n", "new": "class C(Base):\n    x = 1\n" },
            { "path": "c.py", "old": "", "new": "class D:\n    pass\n" }
        ]
    }));
    assert_eq!(
        rats,
        vec!["changes signature of f", "changes type C", "adds type D"]
    );
}

#[test]
fn p5_an_added_import_is_named_and_marked_skippable() {
    // a pure-import add is noise, not nothing: it never leads the reading order
    // and seeds no edge, but a new dependency is worth seeing arrive
    let rats = rationales(serde_json::json!({
        "changes": [ { "path": "a.py", "old": "# x\n", "new": "import os\n# x\n" } ]
    }));
    assert_eq!(rats, vec!["adds import os"]);
}

#[test]
fn p6_test_links_to_code() {
    let rats = rationales(serde_json::json!({
        "changes": [
            { "path": "tests/test_a.py", "old": "import a\n", "new": "import a\nassert a.helper()\n" },
            { "path": "a.py", "old": "", "new": "def helper():\n    return 1\n" }
        ]
    }));
    assert_eq!(
        rats,
        vec![
            "tests helper (a.py)",
            "adds helper, used in tests/test_a.py"
        ]
    );
}

#[test]
fn p7_rename() {
    let rats = rationales(serde_json::json!({
        "changes": [ { "path": "a.py", "old": "def foo():\n    return 1\n", "new": "def bar():\n    return 1\n" } ]
    }));
    assert_eq!(rats, vec!["renames foo → bar"]);
}

#[test]
fn a_use_of_a_renamed_definition_says_renamed_not_added() {
    let rats = rationales(serde_json::json!({
        "changes": [ { "path": "a.py",
            "old": "def foo():\n    return 1\n\n\n\n\n\n\ndef main():\n    return foo()\n",
            "new": "def bar():\n    return 1\n\n\n\n\n\n\ndef main():\n    return bar()\n" } ]
    }));
    assert_eq!(
        rats,
        vec![
            "renames foo → bar, used by main below",
            "uses bar, renamed above"
        ]
    );
}

#[test]
fn a_misspelt_key_fixed_in_place_is_a_rename() {
    // one key gone and a near-identical one arrived with the same value
    let rats = rationales(serde_json::json!({
        "changes": [ { "path": "a.py",
            "old": "def f(j):\n    return {\n        'step_inedx': j,\n    }\n",
            "new": "def f(j):\n    return {\n        'step_index': j,\n    }\n" } ]
    }));
    assert_eq!(rats, vec!["renames step_inedx → step_index in f"]);
}

#[test]
fn a_java_import_is_named_by_what_it_binds() {
    // `java`, `util` and `stream` also appear in the imports already there;
    // matching on path segments read these additions as changes
    let rats = rationales(serde_json::json!({
        "changes": [ { "path": "A.java",
            "old": "package p;\n\nimport java.util.List;\n\nclass A {}\n",
            "new": "package p;\n\nimport java.util.List;\nimport java.util.stream.Collectors;\nimport static java.util.stream.Collectors.toSet;\n\nclass A {}\n" } ]
    }));
    assert_eq!(rats, vec!["adds import Collectors, toSet"]);
}

#[test]
fn p5_p7_removals() {
    let rats = rationales(serde_json::json!({
        "changes": [
            { "path": "a.py", "old": "def a():\n    return 1\ndef b():\n    return 2\n", "new": "def a():\n    return 1\n" },
            { "path": "b.py", "old": "import os\nimport sys\nx = 1\n", "new": "import os\nx = 1\n" }
        ]
    }));
    assert_eq!(rats, vec!["removes b", "removes import sys"]);
}

#[test]
fn p11_unnamed_defs_contribute_no_enclosing_segment() {
    // A def with no name of its own (a lua lambda, a c++ anonymous `namespace {`,
    // markdown content before the first heading) is transparent: its contents
    // nest under the nearest *named* def, which is what a reviewer can navigate
    // to. Previously this collapsed runs of `<anonymous>` into one, still
    // leaving `outer.<anonymous>` in user-visible wording.
    let old = "local function outer()\n  reg(function()\n    inner(function()\n      x = 1\n    end)\n  end)\nend\n";
    let new = "local function outer()\n  reg(function()\n    inner(function()\n      x = 2\n    end)\n  end)\nend\n";
    let out =
        run_json(serde_json::json!({ "changes": [{ "path": "m.lua", "old": old, "new": new }] }));
    let enc: Vec<_> = out.files[0]
        .hunks
        .iter()
        .filter_map(|h| h.enclosing.clone())
        .collect();
    // exactly one enclosing, and it is the nearest named def — an exact list
    // also proves the absence of any `<anonymous>` placeholder segment
    assert_eq!(enc, vec!["outer"]);
}

#[test]
fn p11_decorated_defs_name_the_wrapped_def() {
    // a decorated class, a decorated method, and stacked decorators — none
    // should yield "<anonymous>" or a doubled segment like "C.C".
    let old = "\
@dataclass
class C:
    x: int
    def method(self):
        return self.x

class W:
    @property
    def foo(self):
        return 1

    @a
    @b
    def g(self):
        return 2
";
    let new = "\
@dataclass
class C:
    x: int
    def method(self):
        return self.x + 1

class W:
    @property
    def foo(self):
        return 100

    @a
    @b
    def g(self):
        return 200
";
    let out =
        run_json(serde_json::json!({ "changes": [{ "path": "m.py", "old": old, "new": new }] }));
    let enc: Vec<_> = out.files[0]
        .hunks
        .iter()
        .filter_map(|h| h.enclosing.clone())
        .collect();
    assert_eq!(enc, vec!["C.method", "W.foo", "W.g"]);
}

#[test]
fn p11_multi_rename_by_body() {
    // two renames (bodies unchanged) + one genuinely new def, in one file
    let old = "def alpha():\n    return 111\ndef beta():\n    return 222\n";
    let new = "def gamma():\n    return 111\ndef delta():\n    return 222\ndef epsilon():\n    return 999\n";
    let rats =
        rationales(serde_json::json!({ "changes": [{ "path": "m.py", "old": old, "new": new }] }));
    assert_eq!(
        rats,
        vec![
            "renames alpha → gamma",
            "renames beta → delta",
            "adds epsilon"
        ]
    );
}

#[test]
fn p12_move_detection() {
    // helper's body leaves a.py and reappears in b.py (unchanged) → a move, not add+remove
    let rats = rationales(serde_json::json!({
        "changes": [
            { "path": "a.py", "old": "def helper():\n    return 42\ndef keep():\n    return 1\n", "new": "def keep():\n    return 1\n" },
            { "path": "b.py", "old": "# b\n", "new": "# b\ndef helper():\n    return 42\n" }
        ]
    }));
    assert_eq!(rats, vec!["moves helper to b.py", "moves helper from a.py"]);
}

#[test]
fn move_from_two_candidate_sources_names_neither() {
    // the same def leaves a.py and c.py and lands once in b.py: either could
    // be the origin, so the arrival must not name one of them
    let rats = rationales(serde_json::json!({
        "changes": [
            { "path": "a.py", "old": "def helper():\n    return 42\ndef keep():\n    return 1\n", "new": "def keep():\n    return 1\n" },
            { "path": "b.py", "old": "# b\n", "new": "# b\ndef helper():\n    return 42\n" },
            { "path": "c.py", "old": "def helper():\n    return 42\ndef stay():\n    return 2\n", "new": "def stay():\n    return 2\n" }
        ]
    }));
    assert!(
        rats.iter().all(|r| !r.starts_with("moves helper from")),
        "{rats:?}"
    );
}

#[test]
fn both_halves_of_an_import_move_name_it() {
    // two imports swap places: one line leaves, the same line lands elsewhere
    let rats = rationales(serde_json::json!({
        "changes": [{ "path": "a.js",
            "old": "import {a} from 'x';\nimport {b} from 'y';\n\nconst v = a(b);\n",
            "new": "import {b} from 'y';\nimport {a} from 'x';\n\nconst v = a(b);\n" }]
    }));
    // which of the two the diff calls moved is its choice; both halves must
    // name the same one
    assert_eq!(rats.len(), 2, "{rats:?}");
    assert_eq!(rats[0], rats[1], "{rats:?}");
    assert!(
        ["moves import a", "moves import b"].contains(&rats[0].as_str()),
        "{rats:?}"
    );
}

#[test]
fn p12_noise_formatting_and_generated() {
    // whitespace-only body change → formatting-only noise
    let a = run_json(serde_json::json!({
        "changes": [{ "path": "a.py", "old": "def f():\n    return  1\n", "new": "def f():\n    return 1\n" }]
    }));
    assert!(
        a.files[0].hunks.iter().all(|h| h.noise),
        "formatting hunk flagged noise"
    );
    let rats: Vec<&str> = a.files[0]
        .hunks
        .iter()
        .map(|h| h.rationale.as_str())
        .collect();
    assert_eq!(rats, vec!["formatting only"]);

    // generated/lockfile path → noise regardless of content
    let b = run_json(serde_json::json!({
        "changes": [{ "path": "package-lock.json", "old": "{}\n", "new": "{ \"a\": 1 }\n" }]
    }));
    assert!(
        b.files[0].hunks.iter().all(|h| h.noise),
        "generated hunk flagged noise"
    );
    let rats: Vec<&str> = b.files[0]
        .hunks
        .iter()
        .map(|h| h.rationale.as_str())
        .collect();
    assert_eq!(rats, vec!["generated file"]);
}

/// Each hunk of a single changed file as (rationale, noise).
fn rationale_noise(path: &str, old: &str, new: &str) -> Vec<(String, bool)> {
    let out = run_json(serde_json::json!({
        "changes": [{ "path": path, "old": old, "new": new }]
    }));
    out.files[0]
        .hunks
        .iter()
        .map(|h| (h.rationale.clone(), h.noise))
        .collect()
}

#[test]
fn p12_noise_copyright_notice_in_the_file_header() {
    // openfoam bumps the year on line 5 of every file a commit touches: the
    // header hunk is noise, the code beside it is the change
    let foam = |year: &str, ret: &str| {
        format!(
            "/*---------------------------------------------------------------------------*\\\n  \
             =========                 |\n  \
             \\\\      /  F ield         | OpenFOAM: The Open Source CFD Toolbox\n   \
             \\\\    /   O peration     | Website:  https://openfoam.org\n    \
             \\\\  /    A nd           | Copyright (C) {year} OpenFOAM Foundation\n     \
             \\\\/     M anipulation  |\n\
             -------------------------------------------------------------------------------\n\
             License\n    This file is part of OpenFOAM.\n\
             \\*---------------------------------------------------------------------------*/\n\
             \n\
             int f()\n{{\n    return {ret};\n}}\n"
        )
    };
    assert_eq!(
        rationale_noise("f.C", &foam("2023", "1"), &foam("2023-2024", "2")),
        vec![
            ("copyright notice".to_string(), true),
            ("changes 1 → 2 in f".to_string(), false)
        ]
    );
    // a holder added under an existing notice, in a `//` header
    assert_eq!(
        rationale_noise(
            "cmd.go",
            "// Copyright 2013-2023 The Cobra Authors\n\npackage cobra\n",
            "// Copyright 2013-2023 The Cobra Authors\n// Copyright 2024 Someone Else\n\npackage cobra\n",
        ),
        vec![("copyright notice".to_string(), true)]
    );
}

#[test]
fn p12_a_notice_handed_to_another_holder_is_read() {
    let out = rationale_noise(
        "cmd.go",
        "// Copyright 2020 Acme\n\npackage cobra\n",
        "// Copyright 2024 Other Corp\n\npackage cobra\n",
    );
    assert!(out.iter().all(|(_, noise)| !noise), "{out:?}");
}

#[test]
fn p12_a_copyright_notice_does_not_join_the_code_below_it() {
    let go = |year: &str, ret: &str| {
        format!("// Copyright {year} Foo\n\npackage foo\n\nfunc f() int {{\n\treturn {ret}\n}}\n")
    };
    let out = run_json(serde_json::json!({
        "changes": [{ "path": "f.go", "old": go("2023", "1"), "new": go("2023-2024", "2") }]
    }));
    assert_eq!(out.files[0].hunks.len(), 2, "{:?}", out.files[0].hunks);
    assert_eq!(out.clusters.len(), 2, "{:?}", out.clusters);
}

#[test]
fn p12_license_text_a_deleted_notice_or_one_below_code_is_not_noise() {
    // the license itself changing is a change a reviewer reads
    let lic = |id: &str| {
        format!("// Copyright 2024 Foo\n// SPDX-License-Identifier: {id}\n\npackage foo\n")
    };
    assert_eq!(
        rationale_noise("a.go", &lic("Apache-2.0"), &lic("MIT")),
        vec![("edits comment".to_string(), false)]
    );
    // license prose that only says the word is not a notice
    let mit = |verb: &str| {
        format!("// Copyright 2024 Foo\n//\n// The above copyright notice {verb} be included.\n\npackage foo\n")
    };
    assert_eq!(
        rationale_noise("b.go", &mit("shall"), &mit("must")),
        vec![("edits comment".to_string(), false)]
    );
    // an attribution stripped outright
    assert_eq!(
        rationale_noise(
            "c.go",
            "// Copyright 2023 Foo\n// Copyright 2024 Bar\n\npackage foo\n",
            "// Copyright 2023 Foo\n\npackage foo\n"
        ),
        vec![("removes comment".to_string(), false)]
    );
    // a notice with code above it is not the file's header
    assert_eq!(
        rationale_noise(
            "a.py",
            "x = 1\n# Copyright 2023 Foo\n",
            "x = 1\n# Copyright 2024 Foo\n"
        ),
        vec![("edits comment".to_string(), false)]
    );
}

#[test]
fn p12_clusters_split_and_connected() {
    // two unrelated files → two independent parts
    let split = run_json(serde_json::json!({
        "changes": [
            { "path": "a.py", "old": "# a\n", "new": "# a\ndef x():\n    return 1\nq = x()\n" },
            { "path": "b.py", "old": "# b\n", "new": "# b\ndef z():\n    return 2\nr = z()\n" }
        ]
    }));
    assert_eq!(
        split.clusters.len(),
        2,
        "unrelated files split: {:?}",
        split.clusters
    );
    let total: usize = split.files.iter().map(|f| f.hunks.len()).sum();
    assert_eq!(
        split.clusters.iter().map(|c| c.len()).sum::<usize>(),
        total,
        "clusters partition all hunks"
    );

    // cross-file def→use links into one part
    let connected = run_json(serde_json::json!({
        "changes": [
            { "path": "main.py", "old": "# m\n", "new": "# m\nx = helper()\n" },
            { "path": "util.py", "old": "# u\n", "new": "# u\ndef helper():\n    return 1\n" }
        ]
    }));
    assert_eq!(
        connected.clusters.len(),
        1,
        "cross-file link → one part: {:?}",
        connected.clusters
    );
}

#[test]
fn containment_edge_joins_nested_def_cluster_without_merging_groups() {
    // outer's own body changes (x = 1 → 100) in one hunk, inner's signature
    // changes (adds a param) in another, no def→use edge between them (the
    // call site is untouched) — the only thing linking the two is that
    // `inner` nests inside `outer`. A containment edge should still land
    // them in one cluster (ClusterChanges: containment feeds connected
    // components) while keeping them as two distinct groups (no flattening
    // to the outermost def).
    let out = run_json(serde_json::json!({
        "changes": [
            { "path": "a.py",
              "old": "def outer(spec):\n    x = 1\n    spacer = 9\n    def inner(y):\n        z = 2\n        return y\n    return inner(spec)\n",
              "new": "def outer(spec):\n    x = 100\n    spacer = 9\n    def inner(y, w):\n        z = 2\n        return y\n    return inner(spec)\n" }
        ]
    }));
    let hunks = &out.files[0].hunks;
    assert_eq!(hunks.len(), 2, "two independent line hunks: {hunks:?}");

    let outer_group = &hunks
        .iter()
        .find(|h| h.enclosing.as_deref() == Some("outer"))
        .unwrap()
        .group;
    let inner_group = &hunks
        .iter()
        .find(|h| h.enclosing.as_deref() == Some("outer.inner"))
        .unwrap()
        .group;
    assert_ne!(
        outer_group, inner_group,
        "nested def keeps its own group, not flattened into outer's: {hunks:?}"
    );

    assert!(
        out.edges
            .iter()
            .any(|e| e.why.contains("encloses") && e.why.contains("inner")),
        "expected a containment edge naming inner: {:?}",
        out.edges
    );
    assert_eq!(
        out.clusters.len(),
        1,
        "containment joins outer and inner into one cluster: {:?}",
        out.clusters
    );
}

#[test]
fn sibling_methods_of_a_changed_class_keep_their_own_groups() {
    // click 8a1b1a33-shaped case: three sibling methods of one class change
    // independently (no shared def/use, and the class body itself is
    // untouched, so there's no "Context" group for a containment edge to
    // anchor on) — an outermost-def key would wrongly fuse them; they must
    // stay in three separate groups. Being a line apart, they still read as
    // one part of the change.
    let out = run_json(serde_json::json!({
        "changes": [
            { "path": "ctx.py",
              "old": "class Context:\n    def __init__(self, info):\n        self.p = info\n    def __enter__(self):\n        return self\n    def scope(self, x):\n        return x\n",
              "new": "class Context:\n    def __init__(self, info: int):\n        self.p = info\n    def __enter__(self) -> \"Context\":\n        return self\n    def scope(self, x, y):\n        return x\n" }
        ]
    }));
    let hunks = &out.files[0].hunks;
    assert_eq!(
        hunks.len(),
        3,
        "three independent signature hunks: {hunks:?}"
    );

    let groups: std::collections::HashSet<&String> = hunks.iter().map(|h| &h.group).collect();
    assert_eq!(
        groups.len(),
        3,
        "three sibling methods must not share a group: {hunks:?}"
    );
    assert_eq!(
        out.clusters.len(),
        1,
        "neighbouring hunks of one file share a cluster: {:?}",
        out.clusters
    );
}

/// Two one-line edits in one file with `between` unchanged lines separating
/// them, and no def/use linking them.
fn clusters_with_lines_between(between: usize) -> usize {
    let filler = "x = 0\n".repeat(between - 1);
    let old = format!("def a():\n    return 1\n{filler}def b():\n    return 2\n");
    let new = format!("def a():\n    return 10\n{filler}def b():\n    return 20\n");
    let out = run_json(serde_json::json!({
        "changes": [ { "path": "m.py", "old": old, "new": new } ]
    }));
    assert_eq!(out.files[0].hunks.len(), 2, "{:?}", out.files[0].hunks);
    out.clusters.len()
}

#[test]
fn hunks_of_one_file_share_a_cluster_up_to_nine_lines_apart() {
    assert_eq!(clusters_with_lines_between(9), 1);
    assert_eq!(clusters_with_lines_between(10), 2);
}

#[test]
fn p12_pack_renders_sections() {
    let out = run_json(serde_json::json!({
        "changes": [
            { "path": "main.py", "old": "# m\n", "new": "# m\nx = helper()\n" },
            { "path": "util.py", "old": "# u\n", "new": "# u\ndef helper():\n    return 1\n" }
        ]
    }));
    let p = ordo_diff::pack(&out);
    assert!(p.contains("# ordo review pack"), "header:\n{p}");
    assert!(p.contains("## reading order"), "order section");
    assert!(p.contains("## dependencies"), "edges section");
    assert!(p.contains("util.py:L2"), "locates util helper");
}

#[test]
fn p13_def_smells_size_and_params() {
    let body: String = (0..65).map(|i| format!("    v{i} = {i}\n")).collect();
    let big = format!("def big():\n{body}");
    let out = run_json(serde_json::json!({
        "changes": [
            { "path": "a.py", "old": "", "new": big },
            { "path": "b.py", "old": "", "new": "def f(a, b, c, d, e, f, g):\n    return a\n" }
        ]
    }));
    let notes: Vec<String> = out
        .files
        .iter()
        .flat_map(|f| f.hunks.iter().flat_map(|h| h.notes.clone()))
        .collect();
    assert_eq!(notes, vec!["large definition (66 lines)", "7 params"]);
}

/// A note is a measurement of the hunk, so each kind is worth saying once,
/// with the worst value. Saying it per definition buried a `:why` pane under
/// the same sentence forty times over.
#[test]
fn p13_def_smells_are_one_note_per_kind() {
    // four definitions nested 4, 5, 6 and 7 deep — one hunk, one complaint
    let mut src = String::new();
    for d in 0..8 {
        src.push_str(&format!("{}def f{d}(x):\n", "    ".repeat(d)));
    }
    src.push_str(&format!("{}return x\n", "    ".repeat(8)));
    let out = run_json(serde_json::json!({
        "changes": [{ "path": "a.py", "old": "", "new": src }]
    }));
    let notes: Vec<String> = out
        .files
        .iter()
        .flat_map(|f| f.hunks.iter().flat_map(|h| h.notes.clone()))
        .filter(|n| n.starts_with("deeply nested"))
        .collect();
    assert_eq!(
        notes.len(),
        1,
        "one note for four deeply nested definitions: {notes:?}"
    );
    assert!(notes[0].contains("depth 7"), "the worst depth: {notes:?}");
}

/// Every JSON key is a `pair`, which the engine reads as a definition — so a
/// nested object once reported itself as deeply nested once per key. Data has
/// no code shape to measure.
#[test]
fn p13_def_smells_skip_data_formats() {
    let deep = "{\n \"a\": {\n  \"b\": {\n   \"c\": {\n    \"d\": {\n     \"e\": 1\n    }\n   }\n  }\n }\n}\n";
    let out = run_json(serde_json::json!({
        "changes": [{ "path": "a.json", "old": "", "new": deep }]
    }));
    let notes: Vec<String> = out
        .files
        .iter()
        .flat_map(|f| f.hunks.iter().flat_map(|h| h.notes.clone()))
        .collect();
    assert!(
        notes.is_empty(),
        "a JSON object is not a code smell: {notes:?}"
    );
}

#[test]
fn p14_metaclass_advisories() {
    let out = run_json(serde_json::json!({
        "changes": [
            { "path": "reg.py", "old": "", "new": "class Registry(type):\n    def __init__(cls, name, bases, ns):\n        pass\n" },
            { "path": "meta.py", "old": "", "new": "class Meta(type):\n    def __new__(mcs, name, bases, ns):\n        return type.__new__(mcs, name, bases, ns)\n" },
            { "path": "use.py", "old": "", "new": "class Widget(metaclass=Meta):\n    pass\n" }
        ]
    }));
    let advs: Vec<(String, String, bool)> = out
        .files
        .iter()
        .flat_map(|f| {
            f.hunks.iter().flat_map(move |h| {
                h.findings
                    .iter()
                    .filter(|a| a.source == FindingSource::Catalog)
                    .map(move |a| (f.path.clone(), a.name.clone(), a.level == Level::Verdict))
            })
        })
        .collect();
    assert!(
        advs.iter()
            .any(|(p, c, v)| p == "reg.py" && c == "metaclass" && *v),
        "register-only metaclass → downgrade verdict: {advs:?}"
    );
    assert!(
        advs.iter()
            .any(|(p, c, v)| p == "meta.py" && c == "metaclass" && !*v),
        "__new__ metaclass → advisory only: {advs:?}"
    );
    assert!(
        advs.iter()
            .any(|(p, c, v)| p == "use.py" && c == "metaclass" && !*v),
        "metaclass usage → advisory: {advs:?}"
    );
}

#[test]
fn p14_catalog() {
    fn advs(path: &str, code: &str) -> Vec<(String, bool)> {
        let out = run_json(serde_json::json!({
            "changes": [{ "path": path, "old": "", "new": code }]
        }));
        out.files
            .iter()
            .flat_map(|f| {
                f.hunks.iter().flat_map(|h| {
                    h.findings
                        .iter()
                        .filter(|a| a.source == FindingSource::Catalog)
                        .map(|a| (a.name.clone(), a.level == Level::Verdict))
                })
            })
            .collect()
    }
    let py = advs(
        "a.py",
        "def f(x=[]):\n    return x\ntry:\n    g()\nexcept:\n    pass\nr = eval('1')\n",
    );
    assert!(
        py.iter().any(|(c, v)| c == "mutable-default-arg" && *v),
        "mutable default: {py:?}"
    );
    assert!(
        py.iter().any(|(c, v)| c == "bare-except" && *v),
        "bare except: {py:?}"
    );
    assert!(
        py.iter().any(|(c, v)| c == "eval/exec" && !*v),
        "eval: {py:?}"
    );

    let rs = advs(
        "a.rs",
        "fn f(x: i32) {\n    unsafe {\n        let _y: u32 = std::mem::transmute(x);\n    }\n}\n",
    );
    assert!(rs.iter().any(|(c, _)| c == "unsafe"), "rust unsafe: {rs:?}");
    assert!(
        rs.iter().any(|(c, _)| c == "transmute"),
        "transmute: {rs:?}"
    );

    let js = advs("a.js", "with (obj) { x = 1 }\nvar r = eval('1')\n");
    assert!(js.iter().any(|(c, v)| c == "with" && *v), "with: {js:?}");
    assert!(js.iter().any(|(c, _)| c == "eval"), "js eval: {js:?}");

    let go = advs(
        "a.go",
        "package m\nfunc f(x any) {\n    _ = reflect.TypeOf(x)\n    _ = unsafe.Pointer(nil)\n}\n",
    );
    assert!(go.iter().any(|(c, _)| c == "reflect"), "reflect: {go:?}");
    assert!(go.iter().any(|(c, _)| c == "unsafe"), "go unsafe: {go:?}");
}

#[test]
fn p14_batch2() {
    fn advs(path: &str, code: &str) -> Vec<(String, bool)> {
        let out = run_json(serde_json::json!({
            "changes": [{ "path": path, "old": "", "new": code }]
        }));
        out.files
            .iter()
            .flat_map(|f| {
                f.hunks.iter().flat_map(|h| {
                    h.findings
                        .iter()
                        .filter(|a| a.source == FindingSource::Catalog)
                        .map(|a| (a.name.clone(), a.level == Level::Verdict))
                })
            })
            .collect()
    }
    let py = advs("svc.py", "def check(x):\n    assert x > 0\nC = type('C', (), {})\ntry:\n    f()\nexcept ValueError:\n    pass\n");
    assert!(
        py.iter().any(|(c, v)| c == "assert-validation" && *v),
        "assert: {py:?}"
    );
    assert!(
        py.iter().any(|(c, _)| c == "dynamic-type"),
        "dynamic type: {py:?}"
    );
    assert!(
        py.iter().any(|(c, v)| c == "empty-catch" && *v),
        "py empty catch: {py:?}"
    );

    let rs = advs("a.rs", "static mut COUNT: u32 = 0;\n");
    assert!(
        rs.iter().any(|(c, v)| c == "static-mut" && *v),
        "static mut: {rs:?}"
    );

    let js = advs("a.js", "try { f() } catch (e) {}\n");
    assert!(
        js.iter().any(|(c, v)| c == "empty-catch" && *v),
        "js empty catch: {js:?}"
    );
    let ts = advs("a.ts", "let x: any = 1;\n");
    assert!(ts.iter().any(|(c, _)| c == "any"), "ts any: {ts:?}");

    let go = advs("svc.go", "package m\nfunc f() {\n    panic(\"x\")\n}\n");
    assert!(go.iter().any(|(c, _)| c == "panic"), "go panic: {go:?}");

    let c = advs(
        "a.c",
        "int f() {\n    goto done;\ndone:\n    return 0;\n}\n",
    );
    assert!(c.iter().any(|(c, _)| c == "goto"), "c goto: {c:?}");

    let cpp = advs(
        "a.cpp",
        "int f(char* p) {\n    return *reinterpret_cast<int*>(p);\n}\n",
    );
    assert!(
        cpp.iter().any(|(c, _)| c == "reinterpret_cast"),
        "cpp reinterpret_cast: {cpp:?}"
    );

    let java = advs("A.java", "class A {\n    void f() throws Exception {\n        try { g(); } catch (Exception e) {}\n        java.lang.reflect.Method m = null;\n        m.setAccessible(true);\n    }\n}\n");
    assert!(
        java.iter().any(|(c, v)| c == "empty-catch" && *v),
        "java empty catch: {java:?}"
    );
    assert!(
        java.iter().any(|(c, _)| c == "reflection"),
        "java reflection: {java:?}"
    );
}

#[test]
fn p16_extraction_from_present_def() {
    // read_input's body is extracted from order (which still exists as a wrapper);
    // bodies overlap but are not identical, and order is NOT removed → not a rename.
    let old = "fn order() {\n    let mut buf = String::new();\n    io::stdin().read_to_string(&mut buf).unwrap();\n    log::debug!(\"got input\");\n    let parsed = serde_json::from_str(&buf).unwrap();\n    emit(run(parsed));\n}\n";
    let new = "fn read_input() -> Input {\n    let mut buf = String::new();\n    io::stdin().read_to_string(&mut buf).unwrap();\n    log::debug!(\"got input\");\n    serde_json::from_str(&buf).unwrap()\n}\nfn order() {\n    emit(run(read_input()));\n}\n";
    let rats =
        rationales(serde_json::json!({ "changes": [{ "path": "m.rs", "old": old, "new": new }] }));
    // read_input is its own insertion rather than lined up with order's old
    // body (see extract::compute_hunks_in), so order's hunk names the call
    assert_eq!(
        rats,
        vec![
            "adds read_input, extracted from order, used by order below",
            "uses read_input, added above"
        ]
    );
}

#[test]
fn a_loop_extracted_into_a_helper_next_to_it_reads_as_an_extraction() {
    // the helper's body matches the loop line for line; aligned that way the
    // change read as scattered edits of the helper and a few removed lines
    let old = "def build(names, dim):\n    init()\n    found = []\n    for name in names:\n        tags = lookup(name)\n        add_group(dim=dim, tags=tags, name=name)\n        found.extend(tags)\n    finish(found)\n\n\ndef finish(found):\n    print(found)\n";
    let helper = "def add_groups(names, dim):\n    found = []\n    for name in names:\n        tags = lookup(name)\n        add_group(dim=dim, tags=tags, name=name)\n        found.extend(tags)\n    return found\n\n\n";
    let caller = "def build(names, dim):\n    init()\n    found = add_groups(names, dim)\n    finish(found)\n\n\n";
    let finish = "def finish(found):\n    print(found)\n";
    for (new, rats) in [
        (
            format!("{helper}{caller}{finish}"),
            [
                "adds add_groups, extracted from build, used by build below",
                "replaces a for loop with a call to add_groups in build",
            ],
        ),
        (
            format!("{caller}{helper}{finish}"),
            [
                "replaces a for loop with a call to add_groups in build",
                "adds add_groups, extracted from build, used by build above",
            ],
        ),
    ] {
        assert_eq!(
            rationales(
                serde_json::json!({ "changes": [{ "path": "m.py", "old": old, "new": new }] })
            ),
            rats
        );
    }
}

#[test]
fn p16_multi_extraction_from_same_source_is_grouped() {
    // read_input and check_input are both extracted from order in one hunk;
    // the shared provenance must be named once, not repeated per symbol.
    // Reused lines are nested an extra indent level in `old` so the raw text
    // diff never marks them literally unchanged (which would split them into
    // separate hunks) while the whitespace-normalized body-overlap detector
    // (extract::symbol_bodies) still recognizes the relocation.
    let old = "def order():\n    if True:\n        buf = read_stdin()\n        log_debug(buf)\n        parsed = parse(buf)\n    if True:\n        validate(parsed)\n        emit(run(parsed))\n        finalize(parsed)\n";
    let new = "def read_input():\n    buf = read_stdin()\n    log_debug(buf)\n    parsed = parse(buf)\n    return parsed\n\ndef check_input():\n    validate(parsed)\n    emit(run(parsed))\n    finalize(parsed)\n\ndef order():  # dispatch\n    parsed = read_input()\n    check_input()\n";
    let rats =
        rationales(serde_json::json!({ "changes": [{ "path": "m.py", "old": old, "new": new }] }));
    // the helpers are added above the edited `order`, so they are their own
    // insertion rather than part of the edit (see split_leading_insertions)
    assert_eq!(
        rats,
        vec![
            "adds check_input, read_input, extracted from order, used by order below",
            "changes signature of order"
        ]
    );
}

#[test]
fn a_def_added_above_an_edited_header_is_its_own_insertion() {
    // the line diff puts the old header's removal at the top of the run, above
    // the added def; that must not read as one edit of a single function
    let old =
        "def create_mesh(stp: str, stl: str):\n    \"\"\"Fallback mesh.\"\"\"\n    run(stp, stl)\n";
    let new = "def add_groups(names: list[str]) -> list[int]:\n    \"\"\"One group per name.\"\"\"\n    return [add(n) for n in names]\n\n\ndef create_mesh(\n    stp: str,\n    stl: str,\n    names: list[str],\n):\n    \"\"\"Fallback mesh, with the groups Gmsh needs to write it.\"\"\"\n    run(stp, stl)\n";
    let out =
        run_json(serde_json::json!({ "changes": [{ "path": "m.py", "old": old, "new": new }] }));
    let cut: Vec<_> = out.files[0]
        .hunks
        .iter()
        .map(|h| (h.old_range, h.new_range, h.rationale.as_str()))
        .collect();
    assert_eq!(
        cut,
        vec![
            ([1, 0], [1, 5], "adds add_groups"),
            ([1, 2], [6, 11], "changes signature of create_mesh"),
        ]
    );
}

#[test]
fn a_removed_line_that_names_no_new_def_keeps_the_edit_whole() {
    let old = "def f():\n    x = 1\n    return x\n";
    let new = "def f():\n    def g():\n        return 1\n    x = g()\n    return x\n";
    let out =
        run_json(serde_json::json!({ "changes": [{ "path": "m.py", "old": old, "new": new }] }));
    assert_eq!(out.files[0].hunks.len(), 1);
}

#[test]
fn a_loop_replaced_by_a_call_names_both() {
    // the loop's calls went with it: their keyword arguments are not what the
    // hunk removed
    let old = "def build(names, dim):\n    init()\n    found = []\n    for name in names:\n        tags = lookup(name)\n        add_group(dim=dim, tags=tags, name=name)\n        found.extend(tags)\n    finish(found)\n";
    let new = "def build(names, dim):\n    init()\n    found = add_groups(names, dim)\n    finish(found)\n";
    let out =
        run_json(serde_json::json!({ "changes": [{ "path": "m.py", "old": old, "new": new }] }));
    let h = &out.files[0].hunks[0];
    assert_eq!(
        h.rationale,
        "replaces a for loop with a call to add_groups in build"
    );
    assert!(h.details.is_empty(), "{:?}", h.details);
}

#[test]
fn statements_replaced_by_a_call_without_a_loop_are_no_extraction() {
    // debug lines swapped for one log call: several statements became a call,
    // but nothing was done in place that is now done elsewhere
    let old = "def build(names):\n    init()\n    print(names)\n    print(len(names))\n    finish(names)\n";
    let new = "def build(names):\n    init()\n    logger.debug(names)\n    finish(names)\n";
    let rats =
        rationales(serde_json::json!({ "changes": [{ "path": "m.py", "old": old, "new": new }] }));
    assert!(!rats[0].starts_with("replaces"), "{rats:?}");
}

#[test]
fn a_call_inside_a_longer_name_is_not_the_same_call() {
    // `padd(` is not a call to `add`: the loop still counts as replaced
    let old = "def build(xs):\n    out = []\n    for x in xs:\n        out.append(padd(x))\n    finish(out)\n";
    let new = "def build(xs):\n    out = add(xs)\n    finish(out)\n";
    let rats =
        rationales(serde_json::json!({ "changes": [{ "path": "m.py", "old": old, "new": new }] }));
    assert_eq!(
        rats,
        vec!["replaces a for loop with a call to add in build"]
    );
}

#[test]
fn an_edited_call_keeps_its_argument_detail() {
    // the call is still made: dropping its argument is the change
    let old = "def build(dim):\n    add_group(dim=dim, name=\"a\")\n";
    let new = "def build(dim):\n    add_group(dim=dim)\n";
    let out =
        run_json(serde_json::json!({ "changes": [{ "path": "m.py", "old": old, "new": new }] }));
    assert!(
        out.files[0].hunks[0]
            .details
            .iter()
            .any(|d| d.starts_with("removes name from add_group")),
        "{:?}",
        out.files[0].hunks[0].details
    );
}

#[test]
fn placeholder_defs_suppressed() {
    // `_`-bound / anonymous closures carry no navigational signal → dropped from wording.
    let rats = rationales(serde_json::json!({ "changes": [{
        "path": "m.lua",
        "old": "local x = 1\n",
        "new": "local x = 1\n_ = function() return 1 end\nlocal t = { run = function() return 2 end }\n",
    }]}));
    // P17 composes binding wording with def-side wording (see order.rs
    // rationale_for): `t` is a genuine new local binding alongside `run`, so
    // it's named too, not just "adds run" in isolation.
    assert_eq!(rats, vec!["adds run"]);
}

#[test]
fn p14_deep_python_cpp() {
    fn advs(path: &str, code: &str) -> Vec<(String, bool)> {
        let out = run_json(serde_json::json!({
            "changes": [{ "path": path, "old": "", "new": code }]
        }));
        out.files
            .iter()
            .flat_map(|f| {
                f.hunks.iter().flat_map(|h| {
                    h.findings
                        .iter()
                        .filter(|a| a.source == FindingSource::Catalog)
                        .map(|a| (a.name.clone(), a.level == Level::Verdict))
                })
            })
            .collect()
    }
    let has = |v: &[(String, bool)], c: &str, verdict: bool| {
        v.iter().any(|(k, w)| k == c && *w == verdict)
    };

    let py = advs(
        "a.py",
        "import os, subprocess, pickle\nclass C:\n    def __eq__(self, o):\n        return True\n    def __del__(self):\n        pass\nos.system(x)\nsubprocess.run(x, shell=True)\npickle.loads(b)\n",
    );
    assert!(has(&py, "eq-without-hash", true), "eq/hash: {py:?}");
    assert!(has(&py, "del-finalizer", true), "__del__: {py:?}");
    assert!(has(&py, "os-system", false), "os.system: {py:?}");
    assert!(has(&py, "shell-injection", true), "shell=True: {py:?}");
    assert!(has(&py, "pickle", false), "pickle: {py:?}");

    // __eq__ + __hash__ present → no advisory
    let ok = advs(
        "b.py",
        "class D:\n    def __eq__(self, o):\n        return True\n    def __hash__(self):\n        return 0\n",
    );
    assert!(
        !ok.iter().any(|(c, _)| c == "eq-without-hash"),
        "hash present → quiet: {ok:?}"
    );

    let cpp = advs(
        "a.cpp",
        "#define SQ(x) ((x)*(x))\nvoid f(){ char b[4]; strcpy(b,s); int* p = new int(3); free(malloc(8)); int y=(int)3.0; auto q=reinterpret_cast<long>(p); auto r=const_cast<int*>(p); delete p; }\n",
    );
    assert!(has(&cpp, "unsafe-str-fn", true), "strcpy: {cpp:?}");
    assert!(has(&cpp, "raw-new-delete", false), "new/delete: {cpp:?}");
    assert!(has(&cpp, "manual-memory", false), "malloc: {cpp:?}");
    assert!(has(&cpp, "c-style-cast", false), "c-cast: {cpp:?}");
    assert!(has(&cpp, "const-cast", false), "const_cast: {cpp:?}");
    assert!(has(&cpp, "function-macro", false), "macro: {cpp:?}");

    // using namespace std: advisory always, verdict only in a header
    let src = advs("a.cpp", "using namespace std;\n");
    assert!(
        has(&src, "using-namespace-std", false),
        "in .cpp → no verdict: {src:?}"
    );
    let hdr = advs("a.hpp", "using namespace std;\n");
    assert!(
        has(&hdr, "using-namespace-std", true),
        "in header → verdict: {hdr:?}"
    );
}

#[test]
fn p14_derived_python_cpp() {
    fn advs(path: &str, code: &str) -> Vec<(String, bool)> {
        let out = run_json(serde_json::json!({
            "changes": [{ "path": path, "old": "z", "new": code }]
        }));
        out.files
            .iter()
            .flat_map(|f| {
                f.hunks.iter().flat_map(|h| {
                    h.findings
                        .iter()
                        .filter(|a| a.source == FindingSource::Catalog)
                        .map(|a| (a.name.clone(), a.level == Level::Verdict))
                })
            })
            .collect()
    }
    let has = |v: &[(String, bool)], c: &str, verdict: bool| {
        v.iter().any(|(k, w)| k == c && *w == verdict)
    };

    let py = advs(
        "a.py",
        "import asyncio, yaml, functools\nfrom contextlib import suppress\nclass C:\n    def __enter__(self): return self\n    @functools.lru_cache\n    def m(self): return 1\n    def __getattribute__(self, n): return 1\nasync def h():\n    time.sleep(1)\ncur.execute(f'select {x}')\nrequests.get(u, verify=False)\nyaml.load(data)\nasyncio.create_task(bg())\nwith suppress(Exception):\n    pass\n",
    );
    for c in [
        ("blocking-in-async", true),
        ("lru-cache-on-method", true),
        ("sql-injection", true),
        ("tls-no-verify", true),
        ("yaml-load", true),
        ("fire-and-forget-task", true),
        ("half-context-manager", true),
        ("getattribute-override", false),
        ("broad-suppress", false),
    ] {
        assert!(has(&py, c.0, c.1), "python {}: {py:?}", c.0);
    }
    // negatives
    let pyn = advs("b.py", "class C:\n    def __enter__(self): return self\n    def __exit__(self, *a): pass\n    @cached_property\n    def p(self): return 1\n    @functools.cached_property\n    def q(self): return 1\ncur.execute('select 1', p)\nyaml.load(d, Loader=SafeLoader)\nx = asyncio.create_task(bg())\n");
    assert!(
        !pyn.iter().any(|(c, _)| c == "half-context-manager"
            || c == "lru-cache-on-method"
            || c == "sql-injection"
            || c == "yaml-load"
            || c == "fire-and-forget-task"),
        "py negatives: {pyn:?}"
    );

    let cpp = advs(
        "a.cpp",
        "struct T { ~T() { throw 1; } };\nbool operator&&(T a, T b) { return true; }\nvoid f() {\n  volatile int v = 0;\n  auto g = [&]() { return v; };\n  std::memcpy(p, q, 8);\n  system(cmd);\n  alloca(64);\n  rand();\n  setjmp(buf);\n  auto d = dynamic_cast<T*>(pp);\n  try { g(); } catch (std::exception e) {}\n}",
    );
    for c in [
        ("throw-in-destructor", true),
        ("operator-logical", true),
        ("setjmp-longjmp", true),
        ("volatile", false),
        ("lambda-ref-capture", false),
        ("mem-family", false),
        ("shell-exec", false),
        ("alloca", false),
        ("non-reentrant", false),
        ("dynamic-cast", false),
        ("catch-by-value", false),
    ] {
        assert!(has(&cpp, c.0, c.1), "cpp {}: {cpp:?}", c.0);
    }
    // negatives
    let cppn = advs("b.cpp", "void ok() { throw 1; }\nvoid f() {\n  auto a = [=]() { return 1; };\n  auto b = [&x]() { return x; };\n  try { f(); } catch (const std::exception& e) {}\n  try { f(); } catch (int e) {}\n}");
    assert!(
        !cppn.iter().any(|(c, _)| c == "throw-in-destructor"
            || c == "lambda-ref-capture"
            || c == "catch-by-value"),
        "cpp negatives: {cppn:?}"
    );
}

#[test]
fn rust_const_and_static_are_definitions() {
    let out = run_json(serde_json::json!({
        "changes": [ { "path": "a.rs", "old": "pub fn go() -> u64 {\n    1\n}\n", "new": "const WINDOW_MINS: u64 = 24 * 60;\nstatic NAME: &str = \"x\";\n\npub fn go() -> u64 {\n    WINDOW_MINS\n}\n" } ]
    }));
    let hunks = &out.files[0].hunks;
    let const_hunk = &hunks[0];
    assert_eq!(const_hunk.category, ordo_diff::model::Category::Definition);
    assert_eq!(const_hunk.defines, vec!["NAME", "WINDOW_MINS"]);
    assert!(!const_hunk.uses.contains(&"WINDOW_MINS".to_string()));
    assert!(
        const_hunk.rationale.starts_with("adds"),
        "const/static def → adds: {}",
        const_hunk.rationale
    );
    let use_hunk = &hunks[1];
    assert!(use_hunk.uses.contains(&"WINDOW_MINS".to_string()));
    assert!(
        out.edges
            .iter()
            .any(|e| e.from == const_hunk.id && e.to == use_hunk.id),
        "expected def→use edge from const hunk to consumer: {:?}",
        out.edges
    );
}

#[test]
fn java_field_is_a_definition() {
    let out = run_json(serde_json::json!({
        "changes": [ { "path": "A.java", "old": "class A {\n  int go() {\n    return 1;\n  }\n}\n", "new": "class A {\n  private static final int WINDOW = 1440;\n\n  int go() {\n    return WINDOW;\n  }\n}\n" } ]
    }));
    let hunks = &out.files[0].hunks;
    let field_hunk = &hunks[0];
    assert_eq!(field_hunk.category, ordo_diff::model::Category::Definition);
    assert_eq!(field_hunk.defines, vec!["WINDOW"]);
    assert!(!field_hunk.uses.contains(&"WINDOW".to_string()));
    let use_hunk = &hunks[1];
    assert!(use_hunk.uses.contains(&"WINDOW".to_string()));
    assert!(
        out.edges
            .iter()
            .any(|e| e.from == field_hunk.id && e.to == use_hunk.id),
        "expected def→use edge from java field hunk to consumer: {:?}",
        out.edges
    );
}

#[test]
fn rationale_long_symbol_list_is_capped() {
    // a whole-new file where every top-level def lands in one hunk — worst
    // case for an uncapped "adds a, b, c, ..." rationale.
    let new = (0..20)
        .map(|i| format!("def fn_{i}():\n    pass\n"))
        .collect::<Vec<_>>()
        .join("\n");
    let rats = rationales(serde_json::json!({
        "changes": [ { "path": "a.py", "old": "", "new": new } ]
    }));
    assert_eq!(rats.len(), 1);
    let r = &rats[0];
    assert!(r.starts_with("adds fn_0, fn_1, fn_10, and 17 more"), "{r}");
    assert!(
        r.len() < 80,
        "rationale should stay short: {} chars: {r}",
        r.len()
    );
}

#[test]
fn comment_only_gets_comment_wording_code_edit_unaffected() {
    // a top-level comment inserted before f: no enclosing def, no defines/uses
    // → used to fall through to the bare "change" fallback; should now say so.
    // g's body edit is ordinary code and must keep its usual "edits g" wording.
    let rats = rationales(serde_json::json!({
        "changes": [ { "path": "a.py",
            "old": "def f():\n    return 1\n\ndef g():\n    return 2\n",
            "new": "# note about f\ndef f():\n    return 1\n\ndef g():\n    return 3\n" } ]
    }));
    assert_eq!(rats, vec!["adds comment", "changes 2 → 3 in g"]);
}

#[test]
fn comment_only_inside_definition_names_container() {
    // a comment-only edit inside f used to be reported as "edits f" (as if the
    // code changed); it must now say it's a comment edit and still name f.
    let rats = rationales(serde_json::json!({
        "changes": [ { "path": "a.py",
            "old": "def f():\n    # note\n    return 1\n",
            "new": "def f():\n    # updated note\n    return 1\n" } ]
    }));
    assert_eq!(rats, vec!["edits comment in f"]);
}

#[test]
fn comment_and_code_together_is_not_comment_wording() {
    // the comment line and the return line change in the same contiguous
    // hunk — real code changed too, so the comment-only wording must not fire.
    let rats = rationales(serde_json::json!({
        "changes": [ { "path": "a.py",
            "old": "def f():\n    # note\n    return 1\n",
            "new": "def f():\n    # updated note\n    return 2\n" } ]
    }));
    assert_eq!(rats, vec!["edits f"]);
}

#[test]
fn code_with_a_trailing_comment_is_not_a_comment_edit() {
    // only the code before the comment changed; the comment shares its row
    let rats = rationales(serde_json::json!({
        "changes": [ { "path": "a.c",
            "old": "int f(void) {\n    return g(1); /* keep */\n}\n",
            "new": "int f(void) {\n    return h(1); /* keep */\n}\n" } ]
    }));
    assert_eq!(rats, vec!["calls h instead of g in f"]);
}

#[test]
fn the_line_after_a_rust_doc_comment_is_code() {
    // a `///` node ends at column 0 of the next row, the `fn` line
    let rats = rationales(serde_json::json!({
        "changes": [ { "path": "a.rs",
            "old": "struct S;\nimpl S {\n    /// doc\n    fn m(&self) {}\n}\n",
            "new": "struct S;\nimpl S {\n    /// doc\n    pub(crate) fn m(&self) {}\n}\n" } ]
    }));
    assert!(rats.iter().all(|r| !r.contains("comment")), "{rats:?}");
}

#[test]
fn a_deleted_test_is_named_not_counted() {
    let rats = rationales(serde_json::json!({
        "changes": [ { "path": "a.test.js",
            "old": "import test from 'ava';\n\ntest('keeps', t => {\n  t.pass();\n});\n\ntest('goes', t => {\n  t.pass();\n});\n",
            "new": "import test from 'ava';\n\ntest('keeps', t => {\n  t.pass();\n});\n" } ]
    }));
    assert_eq!(rats, vec!["removes test 'goes'"]);
}

#[test]
fn a_removed_field_is_named_not_counted() {
    // no tracked definition left: the detail layer's member name is the headline
    let rats = rationales(serde_json::json!({
        "changes": [ { "path": "a.rs",
            "old": "struct S {\n    a: u8,\n    b: u8,\n    c: u8,\n}\n",
            "new": "struct S {\n    a: u8,\n    c: u8,\n}\n" } ]
    }));
    assert_eq!(rats, vec!["removes b from S"]);
}

#[test]
fn python_multiline_docstring_only_change_is_a_comment_change() {
    // interior prose lines of a multi-line docstring match no `#`-style
    // textual prefix — the tree-sitter path (a `string` node that's the
    // sole child of the first `expression_statement` in f's body) is what
    // recognizes this as a comment change, not a code change.
    let old =
        "def f():\n    \"\"\"\n    Old line one.\n    Old line two.\n    \"\"\"\n    return 1\n";
    let new =
        "def f():\n    \"\"\"\n    New line one.\n    New line two.\n    \"\"\"\n    return 1\n";
    let rats = rationales(serde_json::json!({
        "changes": [ { "path": "a.py", "old": old, "new": new } ]
    }));
    assert_eq!(rats, vec!["edits comment in f"]);
}

#[test]
fn python_docstring_and_code_together_is_not_comment_wording() {
    // the docstring line and the return line change in the same contiguous
    // hunk — real code changed too, so the comment-only wording must not fire.
    let old = "def f():\n    \"\"\"Old text.\"\"\"\n    return 1\n";
    let new = "def f():\n    \"\"\"New text.\"\"\"\n    return 2\n";
    let rats = rationales(serde_json::json!({
        "changes": [ { "path": "a.py", "old": old, "new": new } ]
    }));
    assert_eq!(rats, vec!["edits f"]);
}

#[test]
fn only_comments_keeps_just_the_comment_hunks_with_a_consistent_order() {
    // a.py mixes a comment-only hunk (f's docstring) with a code hunk (g's
    // body); b.py is pure code. With only_comments on, only f's hunk survives,
    // it carries comment: true, and `order` names exactly that one hunk.
    let out = run_json(serde_json::json!({
        "changes": [
            { "path": "a.py",
              "old": "def f():\n    \"\"\"old.\"\"\"\n    return 1\n\ndef g():\n    return 2\n",
              "new": "def f():\n    \"\"\"new.\"\"\"\n    return 1\n\ndef g():\n    return 3\n" },
            { "path": "b.py", "old": "def h():\n    return 1\n", "new": "def h():\n    return 2\n" }
        ],
        "options": { "only_comments": true }
    }));
    let all_hunks: Vec<&ordo_diff::model::HunkOut> =
        out.files.iter().flat_map(|f| f.hunks.iter()).collect();
    assert_eq!(
        all_hunks.len(),
        1,
        "only the comment hunk remains: {all_hunks:?}"
    );
    assert!(
        all_hunks[0].comment,
        "surviving hunk is marked comment: true"
    );
    assert_eq!(out.order.len(), 1, "order lists exactly that one hunk");
    assert_eq!(out.order[0].hunk, all_hunks[0].id);
}

#[test]
fn comment_field_is_set_on_exactly_the_comment_hunks() {
    // without only_comments, every hunk survives; `comment` distinguishes the
    // docstring-only hunk in f from the ordinary body edit in g.
    let out = run_json(serde_json::json!({
        "changes": [ { "path": "a.py",
            "old": "def f():\n    \"\"\"old.\"\"\"\n    return 1\n\ndef g():\n    return 2\n",
            "new": "def f():\n    \"\"\"new.\"\"\"\n    return 1\n\ndef g():\n    return 3\n" } ]
    }));
    let f = &out.files[0];
    assert_eq!(f.hunks.len(), 2);
    let by_range = |lo: usize| f.hunks.iter().find(|h| h.new_range[0] == lo).unwrap();
    assert!(by_range(2).comment, "f's docstring hunk is comment: true");
    assert!(!by_range(6).comment, "g's body hunk is comment: false");
}

#[test]
fn unsupported_extension_flagged() {
    let out = run_json(serde_json::json!({
        "changes": [
            { "path": "logo.gif", "old": "abc", "new": "abd" },
            { "path": "a.py", "old": "x = 1\n", "new": "x = 2\n" }
        ]
    }));
    let gif = out.files.iter().find(|f| f.path == "logo.gif").unwrap();
    let py = out.files.iter().find(|f| f.path == "a.py").unwrap();
    assert!(gif.unsupported, "no grammar → unsupported: true");
    assert!(!py.unsupported, "known language → unsupported: false");
}

#[test]
fn rust_impl_blocks_name_their_type_not_a_lifetime_or_trait() {
    // `impl<'s> Worker<'s>` used to name itself `<anonymous>` (its first named
    // child is the lifetime list), and `impl Display for Work` named itself
    // after the *trait* (the first identifier it found). Both found by the
    // corpus sweep over ripgrep.
    let rats = rationales(serde_json::json!({
        "changes": [
            { "path": "a.rs", "old": "struct W;\n",
              "new": "struct W;\nimpl<'s> Worker<'s> {\n    fn go(&self) -> u8 { 1 }\n}\n" },
            { "path": "b.rs", "old": "struct W;\n",
              "new": "struct W;\nimpl Display for Work {\n    fn fmt(&self) -> u8 { 2 }\n}\n" }
        ]
    }));
    assert_eq!(rats, vec!["adds Worker, go", "adds Work, fmt"]);
}

#[test]
fn a_qualified_name_split_across_lines_is_joined() {
    // OpenFOAM's house style wraps a qualified name at the `::`, which put a
    // newline into `enclosing`, `defines` and the rationale — the last of which
    // is contractually one line. Found by the corpus sweep.
    let rats = rationales(serde_json::json!({
        "changes": [{ "path": "a.C",
            "old": "namespace Foam { namespace kt { } }\n",
            "new": "namespace Foam { namespace kt {\nFoam::scalar Foam::kt::\nSchaeffer::nu\n(\n    int a\n) const\n{\n    return 1;\n}\n} }\n" }]
    }));
    // the qualifier is the symbol's scope (tests/symbols.rs), not its name;
    // the rationale names its last segment, the class
    assert_eq!(rats, vec!["adds Schaeffer::nu"]);
}

#[test]
fn a_qualified_def_keeps_its_class_in_every_phrase() {
    let rat = |old: &str, new: &str| {
        rationales(serde_json::json!({
            "changes": [{ "path": "a.C", "old": old, "new": new }]
        }))
    };
    assert_eq!(
        rat("int a;\nint A::x = 3;\n", "int a;\nint A::x = 5;\n"),
        vec!["changes A::x: 3 → 5"]
    );
    assert_eq!(
        rat(
            "int a;\nint A::f(int a)\n{\n    return a;\n}\n",
            "int a;\nint A::f(int a, int b = 0)\n{\n    return a;\n}\n"
        ),
        vec!["adds optional parameter b to A::f"]
    );
    // a free `f` and the member `A::f` are two names
    assert_eq!(
        rat(
            "int a;\n",
            "int a;\nint f()\n{\n    return 1;\n}\nint A::f()\n{\n    return 2;\n}\n"
        ),
        vec!["adds f, A::f"]
    );
    // a member `B::f` beside them hides neither
    assert_eq!(
        rat(
            "int a;\n",
            "int a;\nint f()\n{\n    return 1;\n}\nint A::f()\n{\n    return 2;\n}\nint B::f = 3;\n"
        ),
        vec!["adds f, A::f, B::f; adds f (2 uses)"]
    );
}

#[test]
fn several_extraction_sources_name_the_relation_once() {
    // Grouping was per source but not across sources, so two sources each said
    // "extracted from" — the same shape as the multi-scope binding case. Found
    // by raising curl's corpus cap.
    let old = "\
def alpha():
    part_one = 1
    part_two = 2
    return part_one + part_two


def beta():
    other_one = 3
    other_two = 4
    return other_one + other_two
";
    let new = "\
def helper_a():
    part_one = 1
    part_two = 2
    return part_one + part_two


def helper_b():
    other_one = 3
    other_two = 4
    return other_one + other_two


def alpha():
    return helper_a()


def beta():
    return helper_b()
";
    let rats = rationales(serde_json::json!({
        "changes": [{ "path": "m.py", "old": old, "new": new }]
    }));
    for r in &rats {
        assert!(
            r.matches(", extracted from ").count() <= 1,
            "the relation must be named once however many sources: {r}"
        );
    }
}

#[test]
fn tail_fragment_of_a_multiline_import_is_an_import_not_a_bare_change() {
    // only the closing "} from '...'" line changes — the import node's own
    // start row is several lines above the hunk, so a row-based check that
    // only recognizes an import by its *start* row would miss this hunk
    // entirely and fall through to a bare "change".
    let old = "import {\n\ta,\n\tb,\n} from './x';\n";
    let new = "import {\n\ta,\n\tb,\n} from './y';\n";
    let rats = rationales(serde_json::json!({
        "changes": [ { "path": "a.ts", "old": old, "new": new } ]
    }));
    assert_eq!(
        rats,
        vec!["changes import a, b"],
        "a fragment of an import is still an import hunk"
    );
}

#[test]
fn middle_fragment_of_a_multiline_import_list_is_an_import_not_a_bare_change() {
    // a name inserted in the middle of a parenthesized `from x import (...)`
    // list — its row sits well after the import statement's own start row.
    let old = "from a.b import (\n    c,\n    d,\n)\n";
    let new = "from a.b import (\n    c,\n    e,\n    d,\n)\n";
    let rats = rationales(serde_json::json!({
        "changes": [ { "path": "a.py", "old": old, "new": new } ]
    }));
    assert_eq!(
        rats,
        vec!["adds import e"],
        "a fragment of an import is still an import hunk"
    );
}

#[test]
fn python_block_comment_string_outside_first_statement_position_is_a_comment() {
    // the "attribute docstring" convention (Sphinx/attrs): a bare triple-quoted
    // string immediately after the module-level assignment it documents, not
    // in first-statement position, so the old first-statement-only rule missed
    // it and this hunk fell through to a bare "change".
    let old = "import os\n\nN = 5\n\"\"\"Old note about N.\nMore old detail.\"\"\"\n\ndef f():\n    return N\n";
    let new = "import os\n\nN = 5\n\"\"\"New note about N.\nMore old detail.\"\"\"\n\ndef f():\n    return N\n";
    let rats = rationales(serde_json::json!({
        "changes": [ { "path": "a.py", "old": old, "new": new } ]
    }));
    assert_eq!(rats, vec!["edits comment"]);
}

#[test]
fn multiline_data_string_assigned_to_a_variable_is_not_a_comment() {
    // a bare string statement right after an assignment is the docstring
    // convention this widening targets — but a string that IS the assignment's
    // own right-hand side (SQL, an HTML template, …) is data, not documentation,
    // and must not be swept in by the same rule.
    let old = "QUERY = \"\"\"SELECT *\nFROM t\nWHERE x = 1\"\"\"\n";
    let new = "QUERY = \"\"\"SELECT *\nFROM t\nWHERE x = 2\"\"\"\n";
    let rats = rationales(serde_json::json!({
        "changes": [ { "path": "a.py", "old": old, "new": new } ]
    }));
    assert_eq!(
        rats,
        vec!["changes \"WHERE x = 1\" → \"WHERE x = 2\" in QUERY"]
    );
}

#[test]
fn a_lone_unrelated_pair_is_not_a_rename() {
    // one def removed, one added, bodies with nothing in common: the lone-pair
    // fallback used to call this a rename on arity alone, and the removal is
    // named, not folded into the addition
    let rats = rationales(serde_json::json!({
        "changes": [ { "path": "a.py",
            "old": "def foo():\n    total = 0\n    for r in rows:\n        total += r\n    return total\n",
            "new": "def bar():\n    conn = connect()\n    conn.send(payload)\n    conn.close()\n" } ]
    }));
    assert_eq!(rats, vec!["removes foo", "adds bar"]);
}

#[test]
fn removed_helpers_are_not_lined_up_with_unrelated_new_ones() {
    // the line diff paired each removed helper with a new definition on their
    // blank lines and closing brackets: the change read as the new ones edited
    // and named no removal
    let old = "def shrink(mesh):\n    \"\"\"Own points.\"\"\"\n    return mesh.shrink(1.0)\n\n\n\
               def clip(\n    mesh,\n    y_range=None,\n):\n    \"\"\"Shave the rims.\"\"\"\n    xs = mesh.points[:, 0]\n    bounds = (\n        xs.min(),\n        xs.max(),\n    )\n    return mesh.clip_box(bounds)\n\n\n\
               def unroll(\n    plane,\n    y_range=None,\n):\n    \"\"\"Unroll the slice.\"\"\"\n    mesh = clip(shrink(plane), y_range)\n    return mesh\n";
    let new = "@dataclass(frozen=True)\nclass Overlay:\n    \"\"\"Curves.\"\"\"\n\n    hub: list\n    tip: list\n\n\n\
               def write_png(\n    overlay,\n    path,\n    title=None,\n):\n    \"\"\"Write the PNG.\"\"\"\n    fig, ax = plt.subplots()\n    ax.plot(\n        overlay.hub,\n        overlay.tip,\n    )\n    fig.savefig(path)\n    return path\n\n\n\
               def unroll(\n    plane,\n    y_range=None,\n):\n    \"\"\"Unroll the structured slice.\"\"\"\n    out = plane.copy()\n    return out\n";
    let rats =
        rationales(serde_json::json!({ "changes": [{ "path": "m.py", "old": old, "new": new }] }));
    assert_eq!(
        rats,
        vec![
            "removes shrink",
            "adds type Overlay",
            "removes clip",
            "adds write_png",
            "replaces local mesh with out (1 use)",
        ]
    );
}

#[test]
fn a_lone_pair_with_an_edited_line_is_a_rename_and_an_edit() {
    // same body, one line edited: still the same code under a new name
    let rats = rationales(serde_json::json!({
        "changes": [ { "path": "a.py",
            "old": "def foo():\n    total = 0\n    for r in rows:\n        total += r\n    return total\n",
            "new": "def bar():\n    total = 1\n    for r in rows:\n        total += r\n    return total\n" } ]
    }));
    assert_eq!(rats, vec!["renames foo → bar; edits bar"]);
}

/// The last-resort rationale used to be the bare word "change", which tells a
/// reviewer nothing. Every hunk the grammar finds no construct in still knows
/// what it did to the file — a `#define` (macros are not definitions), a
/// continuation line inside a shell command, the prose ahead of a document's
/// first heading.
#[test]
fn a_hunk_with_no_construct_still_says_what_it_did() {
    let rat = |path: &str, old: &str, new: &str| -> Vec<String> {
        run_json(serde_json::json!({
            "changes": [{ "path": path, "old": old, "new": new }]
        }))
        .files
        .iter()
        .flat_map(|f| f.hunks.iter().map(|h| h.rationale.clone()))
        .collect()
    };

    // an inserted continuation line inside a command: nothing is declared
    let added = rat(
        "ci.sh",
        "run \\\n  --a \\\n  --b\n",
        "run \\\n  --a \\\n  --new \\\n  --b\n",
    );
    assert!(added.iter().all(|r| r != "change"), "{added:?}");
    assert!(
        added.iter().any(|r| r.starts_with("adds 1 line")),
        "{added:?}"
    );

    // the prose ahead of an added document's first named section — the shape
    // that made ordo say "change" about 64 lines of a new README
    let body: String = (0..70).map(|i| format!("line {i}\n")).collect();
    let doc = rat("doc.md", "", &format!("#\n\n{body}\n## Real\n\ncontent\n"));
    assert!(doc.iter().all(|r| r != "change"), "{doc:?}");
    assert!(
        doc.iter().any(|r| r.starts_with("adds 73 lines")),
        "{doc:?}"
    );
}

#[test]
fn a_member_dropped_from_a_multiline_import_is_named() {
    // the removal is recorded against the statement's row; the deleted line
    // sits below it, so the name is matched from the deleted text instead
    let rats = rationales(serde_json::json!({
        "changes": [ {
            "path": "a.js",
            "old": "import {\n  a,\n  b,\n} from './m';\nconsole.log(a);\n",
            "new": "import {\n  a,\n} from './m';\nconsole.log(a);\n"
        } ]
    }));
    assert_eq!(rats, vec!["removes import b"]);
}

#[test]
fn a_hunk_on_the_return_annotation_is_a_signature_change() {
    // the `def` line is outside the hunk, so `defines` is empty; the hunk
    // still lies above the body, which is what a signature edit looks like
    let rats = rationales(serde_json::json!({
        "changes": [ {
            "path": "a.py",
            "old": "def f(\n    a,\n) -> int:\n    return a\n",
            "new": "def f(\n    a,\n) -> str:\n    return a\n"
        } ]
    }));
    assert_eq!(rats, vec!["changes signature of f"]);
}

#[test]
fn a_touched_module_constant_is_named_not_its_identifiers() {
    let rats = rationales(serde_json::json!({
        "changes": [ {
            "path": "a.py",
            "old": "import typing as t\nX = 1\nY = 2\n",
            "new": "import typing as t\nX: t.Final = 1\nY = 2\n"
        } ]
    }));
    assert_eq!(rats, vec!["changes X"]);
}

#[test]
fn a_file_scope_call_reads_its_details_not_its_identifiers() {
    // "uses action, add_argument, help" said nothing; the detail layer does
    let rats = rationales(serde_json::json!({
        "changes": [ {
            "path": "a.py",
            "old": "p.add_argument(\"--a\", help=\"x\")\n",
            "new": "p.add_argument(\"--a\", help=\"y\")\np.add_argument(\"--b\", help=\"z\", action=\"store_true\")\n"
        } ]
    }));
    assert_eq!(rats.len(), 1, "{rats:?}");
    assert!(
        rats[0].contains("add_argument") && !rats[0].starts_with("uses "),
        "{rats:?}"
    );
}

#[test]
fn a_use_below_its_definition_says_defined_above() {
    // the use sits in the same function as the nested def, whose group starts
    // above both; the direction is from the use's own line
    let old = "def outer(a):\n    x = 1\n\n\n\n\n\n    def fetch(c):\n        return c\n\n\n\n\n\n    return fetch(a)\n";
    let new = "def outer(a, b=None):\n    x = 1\n\n\n\n\n\n    def fetch(c, d=None):\n        return c\n\n\n\n\n\n    return fetch(a) or fetch(a)\n";
    let rats = rationales(serde_json::json!({
        "changes": [{ "path": "a.py", "old": old, "new": new }]
    }));
    assert_eq!(
        rats.last().map(String::as_str),
        Some("uses fetch, defined above"),
        "{rats:?}"
    );
}

#[test]
fn two_uses_on_one_line_count_as_two() {
    let rats = rationales(serde_json::json!({
        "changes": [{ "path": "a.py",
            "old": "def f(h, c):\n    return h\n",
            "new": "def f(h, c):\n    m = 'x'\n    return h + m if c else m\n" }]
    }));
    assert!(rats.iter().any(|r| r.contains("m (2 uses)")), "{rats:?}");
}

#[test]
fn an_annotation_swap_changes_annotations_not_signature() {
    let rats = rationales(serde_json::json!({
        "changes": [{ "path": "T.java",
            "old": "class T {\n  @Test\n  void runs(int a) {\n  }\n}\n",
            "new": "class T {\n  @ParameterizedTest\n  @ValueSource(ints = { 1 })\n  void runs(int a) {\n  }\n}\n" }]
    }));
    assert_eq!(rats, vec!["changes annotations of runs"]);
}

#[test]
fn a_cast_keeps_its_spaces_in_a_name() {
    let rats = rationales(serde_json::json!({
        "changes": [{ "path": "a.ts",
            "old": "const w = 1;\n",
            "new": "const w = 1;\n(window as any).resolve = () => w;\n" }]
    }));
    assert!(
        rats.iter().any(|r| r.contains("(window as any).resolve")),
        "{rats:?}"
    );
}

#[test]
fn a_go_package_var_is_not_a_local_of_itself() {
    let rats = rationales(serde_json::json!({
        "changes": [{ "path": "a.go",
            "old": "package a\n\nfunc f() string {\n\treturn \"\"\n}\n",
            "new": "package a\n\nvar tmpl = `x\ny\nz`\n\nfunc f() string {\n\treturn tmpl\n}\n" }]
    }));
    assert!(
        rats.iter().all(|r| !r.contains("adds local tmpl")),
        "{rats:?}"
    );
}

#[test]
fn a_go_type_is_a_definition() {
    let rats = rationales(serde_json::json!({
        "changes": [{ "path": "a.go",
            "old": "package a\n",
            "new": "package a\n\ntype Fn func(a int) int\n\nfunc use(f Fn) {}\n" }]
    }));
    assert_eq!(rats, vec!["adds type Fn, use"]);
}

#[test]
fn a_multi_line_local_is_scoped_by_its_function_not_itself() {
    let rats = rationales(serde_json::json!({
        "changes": [{ "path": "a.cpp",
            "old": "#include <x>\nint f() {\n  return 1;\n}\n",
            "new": "#include <x>\nint f() {\n  const Foo<int>\n      value = make(1);\n  return 1;\n}\n" }]
    }));
    assert_eq!(
        rats,
        vec!["adds local value, no uses in f — check nested scopes"]
    );
}

#[test]
fn a_one_token_edit_says_what_changed() {
    let body = |line: &str| format!("def f(x):\n    a = 1\n    b = 2\n    {line}\n    return a\n");
    for (old, new, want) in [
        ("t = 3", "t = 5", "changes 3 → 5 in f"),
        (
            "print(\"hi there\")",
            "print(\"hi you\")",
            "changes \"hi there\" → \"hi you\" in f",
        ),
        (
            "load(x)",
            "safe_load(x)",
            "calls safe_load instead of load in f",
        ),
        (
            "y.unsafe_load(x)",
            "y.safe_load(x)",
            "calls safe_load instead of unsafe_load in f",
        ),
        ("y = a", "y = b", "replaces a with b in f"),
        ("g(a)", "g(a, x)", "adds argument x in f"),
        ("g(a, x)", "g(a)", "removes argument x in f"),
        ("g(a)", "g(a, key=x)", "adds argument key=x in f"),
    ] {
        let rats = rationales(serde_json::json!({
            "changes": [{ "path": "a.py", "old": body(old), "new": body(new) }]
        }));
        assert_eq!(rats, vec![want], "{old} -> {new}");
    }
}

#[test]
fn a_one_token_edit_it_cannot_name_stays_an_edit() {
    let body = |line: &str| format!("function f() {{\n  const a = 1;\n  {line}\n}}\n");
    for (old, new) in [
        // the receiver of a call is not what it calls
        ("document.on(\"x\", g);", "doc.on(\"x\", g);"),
        // an element deep inside an argument is not an argument
        ("useEffect(g, [a]);", "useEffect(g, [a, b]);"),
        // an arithmetic operator is none of the named kinds
        ("const c = a + 1;", "const c = a - 1;"),
    ] {
        let rats = rationales(serde_json::json!({
            "changes": [{ "path": "a.ts", "old": body(old), "new": body(new) }]
        }));
        assert!(
            rats.iter()
                .all(|r| !r.starts_with("calls") && !r.starts_with("adds argument")),
            "{old} -> {new}: {rats:?}"
        );
    }
}

#[test]
fn a_literal_value_change_names_the_key_and_both_values() {
    for (path, old, new, want) in [
        (
            "a.py",
            "import os\n\nTIMEOUT = 30  # seconds\n",
            "import os\n\nTIMEOUT = 60  # seconds\n",
            "changes TIMEOUT: 30 → 60",
        ),
        (
            "a.py",
            "import os\n\nDEBUG = False\n",
            "import os\n\nDEBUG = True\n",
            "changes DEBUG: False → True",
        ),
        (
            "a.rs",
            "use std::io;\npub const MAX: usize = 4096;\n",
            "use std::io;\npub const MAX: usize = 8192;\n",
            "changes MAX: 4096 → 8192",
        ),
        (
            "a.js",
            "import x from 'y';\nexport const GAP = 10;\n",
            "import x from 'y';\nexport const GAP = 5;\n",
            "changes GAP: 10 → 5",
        ),
        (
            "c.yaml",
            "server:\n  host: localhost\n  timeout: 30\n",
            "server:\n  host: localhost\n  timeout: 60\n",
            "changes timeout: 30 → 60",
        ),
        (
            "c.yaml",
            "server:\n  tls: true\n",
            "server:\n  tls: false\n",
            "changes tls: true → false",
        ),
        (
            "Cargo.toml",
            "[package]\nname = \"x\"\nversion = \"0.4.26\"  #:version\n",
            "[package]\nname = \"x\"\nversion = \"0.4.27\"  #:version\n",
            "changes version: \"0.4.26\" → \"0.4.27\"",
        ),
        (
            "c.json",
            "{\n  \"name\": \"x\",\n  \"retries\": 2\n}\n",
            "{\n  \"name\": \"x\",\n  \"retries\": 3\n}\n",
            "changes retries: 2 → 3",
        ),
        (
            "Cargo.toml",
            "[profile.release]\nlto = true\nopt-level = 3\n",
            "[profile.release]\nlto = false\nopt-level = 3\n",
            "changes lto: true → false",
        ),
        // a value holding double quotes keeps them readable
        (
            "a.py",
            "import os\n\nGREETING = 'say \"hi\"'\n",
            "import os\n\nGREETING = 'say \"bye\"'\n",
            "changes GREETING: 'say \"hi\"' → 'say \"bye\"'",
        ),
        // a long value is clipped, not dropped
        (
            "a.py",
            "import os\n\nGREETING = 'stress tests for streams and pipes'\n",
            "import os\n\nGREETING = 'high-iteration stress tests for streams'\n",
            "changes GREETING: \"stress tests for streams and…\" → \"high-iteration stress tests…\"",
        ),
    ] {
        let rats = rationales(serde_json::json!({
            "changes": [{ "path": path, "old": old, "new": new }]
        }));
        assert_eq!(rats, vec![want], "{path}: {old:?} -> {new:?}");
    }
}

#[test]
fn a_literal_that_is_not_the_whole_value_names_only_the_key() {
    for (old, new, want) in [
        // an argument inside the value, not the value
        ("X = compute(3)\n", "X = compute(5)\n", "changes X"),
        // an entry of a dict the name holds
        ("X = {'t': 3}\n", "X = {'t': 5}\n", "changes X"),
        // part of an expression
        ("X = 3 == 3\n", "X = 3 == 5\n", "changes X"),
        // what a lambda returns, not what the name holds
        ("X = lambda: 3\n", "X = lambda: 5\n", "changes X"),
        // the two values differ only past where they are clipped
        (
            "URL = 'https://github.com/nvm-sh/nvmrc-long-name.git'\n",
            "URL = 'https://github.com/nvm-sh/nvmrc-long-name-2.git'\n",
            "changes URL",
        ),
    ] {
        let rats = rationales(serde_json::json!({
            "changes": [{ "path": "a.py",
                "old": format!("import os\n\n{old}"), "new": format!("import os\n\n{new}") }]
        }));
        assert_eq!(rats, vec![want], "{old:?} -> {new:?}");
    }
}

#[test]
fn a_boolean_literal_is_a_literal() {
    let body = |line: &str| format!("def f():\n    a = 1\n    {line}\n    return a\n");
    let rats = rationales(serde_json::json!({
        "changes": [{ "path": "a.py", "old": body("x = True"), "new": body("x = False") }]
    }));
    assert_eq!(rats, vec!["changes True → False in f"]);
    // an added boolean argument is still an argument
    let body = |line: &str| format!("int f(void) {{\n  {line}\n  return 0;\n}}\n");
    let rats = rationales(serde_json::json!({
        "changes": [{ "path": "a.c", "old": body("g(a);"), "new": body("g(a, TRUE);") }]
    }));
    assert_eq!(rats, vec!["adds argument TRUE in f"]);
    // a `boolean` type keyword is not a boolean literal
    let rats = rationales(serde_json::json!({
        "changes": [{ "path": "a.ts",
            "old": "type X = {\n  a: boolean;\n  b: number;\n};\n",
            "new": "type X = {\n  a: false;\n  b: number;\n};\n" }]
    }));
    assert_eq!(rats, vec!["edits X"]);
}

#[test]
fn a_type_alias_or_typedef_is_a_type_definition() {
    let rats = rationales(serde_json::json!({
        "changes": [{ "path": "a.H",
            "old": "namespace Foam\n{\nclass A;\n}\n",
            "new": "namespace Foam\n{\nclass A;\n\ntypedef Field<tensor> tensorField;\n\ntemplate<class Type>\nusing BoundaryField = FieldField<Type>;\n}\n" }]
    }));
    assert_eq!(rats, vec!["adds type BoundaryField, tensorField"]);
    let rats = rationales(serde_json::json!({
        "changes": [{ "path": "a.h",
            "old": "int x;\n",
            "new": "int x;\n\ntypedef struct { int a; } point_t;\n" }]
    }));
    assert_eq!(rats, vec!["adds type point_t"]);
}

#[test]
fn a_lone_conditional_directive_is_named() {
    let old = "int a;\n#ifdef HAVE_X\nint b;\n#endif // HAVE_X\nint c;\n";
    let new = "int a;\nint b;\nint c;\n";
    let rats = rationales(serde_json::json!({
        "changes": [{ "path": "a.c", "old": old, "new": new }]
    }));
    assert_eq!(rats, vec!["removes #ifdef HAVE_X", "removes #endif"]);
}

#[test]
fn a_conditional_block_added_inside_a_function_is_named() {
    let old = "int f(int p)\n{\n  int a = 1;\n  return a;\n}\n";
    let rats = |body: &str| {
        let new = format!("int f(int p)\n{{\n  int a = 1;\n{body}  return a;\n}}\n");
        rationales(serde_json::json!({
            "changes": [{ "path": "a.c", "old": old, "new": new }]
        }))
    };
    assert_eq!(
        rats("#ifdef NO_PROXY /* off */\n  if(p)\n    a = 2;\n  a++;\n#endif\n"),
        vec!["adds #ifdef NO_PROXY to f"]
    );
    assert_eq!(
        rats("#if defined(A) && \\\n    defined(B)\n  a = 2;\n#else\n  a = 3;\n#endif\n"),
        vec!["adds an #if block to f"]
    );
    // two conditionals side by side are not one block
    assert_eq!(
        rats("#ifdef A\n  a = 2;\n#endif\n#ifdef B\n  a = 3;\n#endif\n"),
        vec!["adds 6 lines to f"]
    );
    // a block that ends before the insertion does is not the whole insertion
    assert_eq!(
        rats("#ifdef A\n  a = 2;\n#endif\n  a++;\n"),
        vec!["adds 4 lines to f"]
    );
}

#[test]
fn a_conditional_opened_around_existing_lines_is_not_an_added_block() {
    let old = "int f(int p)\n{\n  int a = 1;\n  a++;\n  a--;\n  return a;\n}\n";
    let new = "int f(int p)\n{\n  int a = 1;\n#ifdef A\n  a++;\n  a--;\n#endif\n  return a;\n}\n";
    let rats = rationales(serde_json::json!({
        "changes": [{ "path": "a.c", "old": old, "new": new }]
    }));
    assert!(rats.iter().all(|r| !r.contains("#ifdef A to")), "{rats:?}");
}

#[test]
fn a_function_local_typedef_stays_the_functions() {
    let old = "int f(void)\n{\n    typedef int a_t;\n    return 1;\n}\n";
    let new = "int f(void)\n{\n    typedef long a_t;\n    return 1;\n}\n";
    let rats = rationales(serde_json::json!({
        "changes": [{ "path": "a.c", "old": old, "new": new }]
    }));
    assert!(
        rats.iter().all(|r| r.contains(" f") || r.ends_with("f")),
        "{rats:?}"
    );
    assert!(rats.iter().all(|r| !r.contains("a_t")), "{rats:?}");
}

#[test]
fn a_prototype_turned_into_a_definition_gets_a_body() {
    let old = "int a;\n\ntemplate<>\nint S::size(const label) const;\n\nint b;\n";
    let new = "int a;\n\ntemplate<>\ninline int S::size(const label&) const\n{\n    return 1;\n}\n\nint b;\n";
    let rats = rationales(serde_json::json!({
        "changes": [{ "path": "a.H", "old": old, "new": new }]
    }));
    assert_eq!(rats, vec!["adds body to S::size"]);
}

#[test]
fn a_prototype_edited_into_another_is_not_given_a_body() {
    let old = "int a;\n\nint size(const label);\n\nint b;\n";
    let new = "int a;\n\nint size(const label, int);\n\nint b;\n";
    let rats = rationales(serde_json::json!({
        "changes": [{ "path": "a.h", "old": old, "new": new }]
    }));
    assert_eq!(rats, vec!["changes signature of size"]);
}

#[test]
fn a_local_replacing_another_names_both() {
    let old = "int f(void)\n{\n  char *cp2;\n  cp2 = g();\n  return h();\n}\n";
    let new = "int f(void)\n{\n  struct dynbuf db;\n  cp2 = g();\n  return h(&db);\n}\n";
    let rats = rationales(serde_json::json!({
        "changes": [{ "path": "a.c", "old": old, "new": new }]
    }));
    assert_eq!(rats, vec!["replaces local cp2 with db (1 use)", "edits f"]);
}

#[test]
fn a_css_value_with_a_unit_changes_as_a_whole() {
    let rats = rationales(serde_json::json!({
        "changes": [{ "path": "a.css", "old": ".btn {\n  top: 0;\n}\n", "new": ".btn {\n  top: 1px;\n}\n" }]
    }));
    assert_eq!(rats, vec!["changes 0 → 1px in .btn"]);
}

#[test]
fn a_def_nested_in_a_function_is_not_used_by_another_files() {
    let b = |arg: &str| {
        format!("def test_y(runner):\n    def cli(c):\n        return c\n\n    runner.invoke(cli, [{arg}])\n")
    };
    let rats = rationales(serde_json::json!({
        "options": {"cross_file": true},
        "changes": [
            { "path": "tests/test_a.py",
              "old": "def test_x(runner):\n    runner.invoke(None)\n",
              "new": "def test_x(runner):\n    def cli(a):\n        return a\n\n    runner.invoke(cli)\n" },
            { "path": "tests/test_b.py", "old": b(""), "new": b("'x'") },
        ]
    }));
    assert_eq!(rats, vec!["adds cli", "edits test_y"]);
}

#[test]
fn a_def_nested_in_a_function_is_still_used_inside_it() {
    let old = "def outer(a):\n    def fetch(c):\n        return c\n\n\n\n\n\n    return a\n";
    let new = "def outer(a):\n    def fetch(c, d=None):\n        return c\n\n\n\n\n\n    return fetch(a)\n";
    let rats = rationales(serde_json::json!({
        "changes": [{ "path": "a.py", "old": old, "new": new }]
    }));
    assert!(
        rats.iter()
            .any(|r| r.contains("used by") || r.contains("defined above")),
        "{rats:?}"
    );
}

#[test]
fn an_object_literal_method_is_not_a_bare_name() {
    let old = "test('a', () => {\n  const mounted = [];\n  run(mounted);\n});\n\ntest('b', () => {\n  mount(defineComponent({\n    render() {},\n  }));\n});\n";
    let new = "test('a', () => {\n  const mounted = [1];\n  run(mounted);\n});\n\ntest('b', () => {\n  mount(defineComponent({\n    render() {},\n    mounted() {\n      go();\n    },\n  }));\n});\n";
    let rats = rationales(serde_json::json!({
        "changes": [{ "path": "a.spec.ts", "old": old, "new": new }]
    }));
    assert_eq!(rats, vec!["edits test 'a'", "adds mounted"]);
}

#[test]
fn a_constructor_is_not_what_a_use_of_its_class_name_means() {
    let old = "void check(const Box<int>& b)\n{\n    b.size();\n}\n\ntemplate<class T>\nint Box<T>::size() const\n{\n    return 1;\n}\n";
    let new = "void check(const Box<int>& b, const Box<int>& c)\n{\n    b.size();\n}\n\ntemplate<class T>\nint Box<T>::size() const\n{\n    return 1;\n}\n\ntemplate<class T>\nBox<T>::Box(const Box<T>& b)\n{\n}\n";
    let rats = rationales(serde_json::json!({
        "changes": [{ "path": "Box.C", "old": old, "new": new }]
    }));
    assert_eq!(rats, vec!["changes signature of check", "adds Box::Box"]);
}

/// Each `(path, old, new)` edit's one rationale.
fn edit_rationales(cases: &[(&str, &str, &str)]) -> Vec<String> {
    cases
        .iter()
        .map(|(path, old, new)| {
            let rats = rationales(serde_json::json!({
                "changes": [{ "path": path, "old": old, "new": new }]
            }));
            assert_eq!(rats.len(), 1, "{path}: {old:?} -> {new:?}: {rats:?}");
            rats[0].clone()
        })
        .collect()
}

#[test]
fn an_inserted_guard_clause_says_when_it_leaves() {
    let rats = edit_rationales(&[
        (
            "a.py",
            "def f(x):\n    y = 1\n    return g(x)\n",
            "def f(x):\n    y = 1\n    if x is None:\n        return\n    return g(x)\n",
        ),
        (
            "a.py",
            "def f(x):\n    return g(x)\n",
            "def f(x):\n    if not x:\n        raise ValueError('x')\n    return g(x)\n",
        ),
        (
            "a.go",
            "package a\n\nfunc f() error {\n\terr := g()\n\th()\n\treturn nil\n}\n",
            "package a\n\nfunc f() error {\n\terr := g()\n\tif err != nil {\n\t\treturn err\n\t}\n\th()\n\treturn nil\n}\n",
        ),
        (
            "a.ts",
            "function f(a) {\n  const b = 1;\n  g(a);\n}\n",
            "function f(a) {\n  const b = 1;\n  if (!a) return;\n  g(a);\n}\n",
        ),
        (
            "a.rs",
            "fn f(a: u32) -> u32 {\n    let b = 1;\n    a + b\n}\n",
            "fn f(a: u32) -> u32 {\n    let b = 1;\n    if a == 0 {\n        return 0;\n    }\n    a + b\n}\n",
        ),
        (
            "a.c",
            "int f(int *p) {\n  int a = 1;\n  return *p + a;\n}\n",
            "int f(int *p) {\n  int a = 1;\n  if(!p)\n    return -1;\n  return *p + a;\n}\n",
        ),
        (
            "a.java",
            "class A {\n  void f(Object x) {\n    int a = 1;\n    g(x);\n  }\n}\n",
            "class A {\n  void f(Object x) {\n    int a = 1;\n    if (x == null) {\n      throw new IllegalArgumentException();\n    }\n    g(x);\n  }\n}\n",
        ),
        (
            "a.lua",
            "local function f(t)\n  local a = 1\n  return t.x\nend\n",
            "local function f(t)\n  local a = 1\n  if not t then return nil end\n  return t.x\nend\n",
        ),
        (
            "a.py",
            "def f(xs):\n    for x in xs:\n        y = 1\n        g(x)\n",
            "def f(xs):\n    for x in xs:\n        y = 1\n        if x < 0:\n            continue\n        g(x)\n",
        ),
    ]);
    assert_eq!(
        rats,
        vec![
            "returns early when x is None in f",
            "raises when not x in f",
            "returns early when err != nil in f",
            "returns early when !a in f",
            "returns early when a == 0 in f",
            "returns early when !p in f",
            "throws when x == null in A.f",
            "returns early when not t in f",
            "skips the iteration when x < 0 in f",
        ]
    );
}

#[test]
fn a_guard_leads_over_the_helper_it_calls() {
    // "uses is_blank, added above" would hide that the hunk is a guard; the
    // guard's own quote names the helper anyway
    let rats = rationales(serde_json::json!({
        "changes": [ { "path": "a.py",
            "old": "def f(x):\n    y = 1\n    return g(x)\n",
            "new": "def is_blank(x):\n    return not x.strip()\n\n\n\n\n\n\ndef f(x):\n    y = 1\n    if is_blank(x):\n        return None\n    return g(x)\n" } ]
    }));
    assert_eq!(
        rats,
        vec![
            "adds is_blank, used by f below",
            "returns early when is_blank(x) in f"
        ]
    );
}

#[test]
fn a_let_else_and_a_forward_goto_are_guards() {
    let rats = edit_rationales(&[
        (
            "a.rs",
            "fn f(a: Option<u32>) -> u32 {\n    let b = 1;\n    g(b);\n    b\n}\n",
            "fn f(a: Option<u32>) -> u32 {\n    let b = 1;\n    let Some(x) = a else {\n        return 0;\n    };\n    g(b);\n    b\n}\n",
        ),
        (
            "a.rs",
            "fn f(xs: &[u32]) {\n    for a in xs {\n        k();\n        g(a);\n    }\n}\n",
            "fn f(xs: &[u32]) {\n    for a in xs {\n        let Ok(n) = h(a) else { continue };\n        k();\n        g(a);\n    }\n}\n",
        ),
        (
            "a.c",
            "int f(int *p) {\n  int a = 1;\n  a = g(p);\nout:\n  return a;\n}\n",
            "int f(int *p) {\n  int a = 1;\n  if(!p)\n    goto out;\n  a = g(p);\nout:\n  return a;\n}\n",
        ),
    ]);
    assert_eq!(
        rats,
        vec![
            "returns early when a is not Some(x) in f",
            "skips the iteration when h(a) is not Ok(n) in f",
            "jumps to out when !p in f",
        ]
    );
}

#[test]
fn a_backward_goto_or_a_panicking_let_else_is_no_guard() {
    let rats = edit_rationales(&[
        // a jump back is a loop, not an early exit
        (
            "a.c",
            "int f(int *p) {\nretry:\n  int a = 1;\n  a = g(p);\n  return a;\n}\n",
            "int f(int *p) {\nretry:\n  int a = 1;\n  if(!p)\n    goto retry;\n  a = g(p);\n  return a;\n}\n",
        ),
        // the label is in another function
        (
            "a.c",
            "int f(int *p) {\n  int a = 1;\n  return a;\n}\nint g(void) {\nout:\n  return 0;\n}\n",
            "int f(int *p) {\n  int a = 1;\n  if(!p)\n    goto out;\n  return a;\n}\nint g(void) {\nout:\n  return 0;\n}\n",
        ),
        (
            "a.rs",
            "fn f(a: Option<u32>) -> u32 {\n    let b = 1;\n    g(b);\n    b\n}\n",
            "fn f(a: Option<u32>) -> u32 {\n    let b = 1;\n    let Some(x) = a else {\n        panic!();\n    };\n    g(b);\n    b\n}\n",
        ),
    ]);
    assert!(rats.iter().all(|r| !r.contains(" when ")), "{rats:?}");
}

#[test]
fn an_if_that_does_more_than_leave_is_no_guard() {
    let rats = edit_rationales(&[
        // two statements under the condition
        (
            "a.py",
            "def f(x):\n    y = 1\n    return g(x)\n",
            "def f(x):\n    y = 1\n    if x is None:\n        log()\n        return\n    return g(x)\n",
        ),
        // an else branch
        (
            "a.py",
            "def f(x):\n    y = 1\n    return g(x)\n",
            "def f(x):\n    y = 1\n    if x is None:\n        return\n    else:\n        h()\n    return g(x)\n",
        ),
        // the condition calls what it tests
        (
            "a.go",
            "package a\n\nfunc f() error {\n\tx := 1\n\treturn nil\n}\n",
            "package a\n\nfunc f() error {\n\tx := 1\n\tif err := g(); err != nil {\n\t\treturn err\n\t}\n\treturn nil\n}\n",
        ),
    ]);
    assert_eq!(
        rats,
        vec!["edits f", "adds 4 lines to f", "adds local err (2 uses)"]
    );
}

#[test]
fn statements_wrapped_in_a_try_name_the_call_and_what_it_catches() {
    let rats = edit_rationales(&[
        (
            "a.py",
            "def f(x):\n    y = 1\n    data = load(x)\n    return data\n",
            "def f(x):\n    y = 1\n    try:\n        data = load(x)\n    except (OSError, ValueError) as e:\n        data = None\n    return data\n",
        ),
        (
            "a.ts",
            "function f(a) {\n  const b = 1;\n  g(a);\n  h(b);\n}\n",
            "function f(a) {\n  const b = 1;\n  try {\n    g(a);\n    h(b);\n  } catch (e) {\n    log(e);\n  }\n}\n",
        ),
        (
            "a.java",
            "class A {\n  void f() {\n    int a = 1;\n    in.read();\n  }\n}\n",
            "class A {\n  void f() {\n    int a = 1;\n    try {\n      in.read();\n    } catch (IOException e) {\n      log(e);\n    }\n  }\n}\n",
        ),
        (
            "a.cpp",
            "void f() {\n  int a = 1;\n  run(a);\n}\n",
            "void f() {\n  int a = 1;\n  try {\n    run(a);\n  } catch (const std::exception& e) {\n    log(e);\n  }\n}\n",
        ),
        // the call sits in a nested statement: the try wraps the if
        (
            "a.ts",
            "function f(a) {\n  const b = 1;\n  if (a) g(a);\n}\n",
            "function f(a) {\n  const b = 1;\n  try {\n    if (a) g(a);\n  } catch (e) {\n    log(e);\n  }\n}\n",
        ),
        // the wrapped lines changed too: a rewrite, not a wrap
        (
            "a.py",
            "def f(x):\n    y = 1\n    data = load(x)\n    return data\n",
            "def f(x):\n    y = 1\n    try:\n        data = load(x, strict=True)\n    except OSError:\n        data = None\n    return data\n",
        ),
    ]);
    assert_eq!(
        rats,
        vec![
            "wraps load() in try/except OSError, ValueError in f",
            "wraps 2 lines in try/catch in f",
            "wraps in.read() in try/catch IOException in A.f",
            "wraps run() in try/catch std::exception in f",
            "wraps 1 line in try/catch in f",
            "edits f",
        ]
    );
}

#[test]
fn a_try_added_without_reindenting_is_still_a_wrap() {
    let two = |path: &str, old: &str, new: &str| {
        rationales(serde_json::json!({
            "changes": [{ "path": path, "old": old, "new": new }]
        }))
    };
    // the head and the handlers are two insertions around unchanged lines
    assert_eq!(
        two(
            "a.ts",
            "function f(a) {\n  const b = 1;\n  g(a);\n  h(b);\n  return b;\n}\n",
            "function f(a) {\n  const b = 1;\n  try {\n  g(a);\n  h(b);\n  } catch (e) {\n    log(e);\n  }\n  return b;\n}\n",
        ),
        ["wraps 2 lines in try/catch in f", "wraps 2 lines in try/catch in f"]
    );
    assert_eq!(
        two(
            "A.java",
            "class A {\n  void f() {\n    int a = 1;\n    in.read();\n    a++;\n  }\n}\n",
            "class A {\n  void f() {\n    int a = 1;\n    try {\n    in.read();\n    } catch (IOException e) {\n      log(e);\n    }\n    a++;\n  }\n}\n",
        ),
        [
            "wraps in.read() in try/catch IOException in A.f",
            "wraps in.read() in try/catch IOException in A.f"
        ]
    );
    // the head insertion adds a statement of its own besides the try
    assert!(two(
        "a.ts",
        "function f(a) {\n  const b = 1;\n  g(a);\n  return b;\n}\n",
        "function f(a) {\n  const b = 1;\n  log(a);\n  try {\n  g(a);\n  } catch (e) {\n    log(e);\n  }\n  return b;\n}\n",
    )
    .iter()
    .all(|r| !r.starts_with("wraps")));
}

#[test]
fn an_operand_added_to_or_dropped_from_a_condition_narrows_or_widens_it() {
    let rats = edit_rationales(&[
        (
            "a.py",
            "def f(a, b):\n    x = 1\n    if a:\n        g()\n",
            "def f(a, b):\n    x = 1\n    if a and b:\n        g()\n",
        ),
        (
            "a.ts",
            "function f(a, b) {\n  const x = 1;\n  if (a || b) g();\n}\n",
            "function f(a, b) {\n  const x = 1;\n  if (a) g();\n}\n",
        ),
        (
            "a.go",
            "package a\n\nfunc f() {\n\tx := 1\n\tif a {\n\t\tg()\n\t}\n}\n",
            "package a\n\nfunc f() {\n\tx := 1\n\tif a || b.c() {\n\t\tg()\n\t}\n}\n",
        ),
        // not a condition
        (
            "a.py",
            "def f(a, b):\n    x = 1\n    y = a\n",
            "def f(a, b):\n    x = 1\n    y = a and b\n",
        ),
        // the operand sits under a negation: which way it moves is not read
        (
            "a.py",
            "def f(a, b):\n    x = 1\n    if not (a):\n        g()\n",
            "def f(a, b):\n    x = 1\n    if not (a and b):\n        g()\n",
        ),
    ]);
    assert_eq!(
        rats,
        vec![
            "narrows condition with b in f",
            "narrows condition by dropping b in f",
            "widens condition with b.c() in f",
            "edits f",
            "edits f",
        ]
    );
}

#[test]
fn a_comparison_made_inclusive_or_negated_says_so() {
    let rats = edit_rationales(&[
        (
            "a.py",
            "def f(a, n):\n    x = 1\n    while a < n:\n        a += 1\n",
            "def f(a, n):\n    x = 1\n    while a <= n:\n        a += 1\n",
        ),
        (
            "a.rs",
            "fn f(v: &[u8]) -> bool {\n    let a = 1;\n    v.len() > a\n}\n",
            "fn f(v: &[u8]) -> bool {\n    let a = 1;\n    v.len() >= a\n}\n",
        ),
        (
            "a.py",
            "def f(x):\n    y = 1\n    if x is None:\n        g()\n",
            "def f(x):\n    y = 1\n    if x is not None:\n        g()\n",
        ),
        (
            "a.py",
            "def f(x):\n    y = 1\n    if x:\n        g()\n",
            "def f(x):\n    y = 1\n    if not x:\n        g()\n",
        ),
        (
            "a.c",
            "int f(int a) {\n  int b = 1;\n  if (a == b) g();\n}\n",
            "int f(int a) {\n  int b = 1;\n  if (a != b) g();\n}\n",
        ),
        (
            "a.rs",
            "fn f(a: bool) {\n    let b = 1;\n    if !a { g(); }\n}\n",
            "fn f(a: bool) {\n    let b = 1;\n    if a { g(); }\n}\n",
        ),
        // one operand negated is not the condition inverted
        (
            "a.py",
            "def f(x, y):\n    z = 1\n    if x and y:\n        g()\n",
            "def f(x, y):\n    z = 1\n    if x and not y:\n        g()\n",
        ),
        // a comparison turned round is neither
        (
            "a.ts",
            "function f(a) {\n  const b = 1;\n  if (a < b) g();\n}\n",
            "function f(a) {\n  const b = 1;\n  if (a > b) g();\n}\n",
        ),
    ]);
    assert_eq!(
        rats,
        vec![
            "changes boundary a < n → a <= n in f",
            "changes boundary v.len() > a → v.len() >= a in f",
            "inverts condition x is None → x is not None in f",
            "inverts condition x → not x in f",
            "inverts condition a == b → a != b in f",
            "inverts condition !a → a in f",
            "edits f",
            "edits f",
        ]
    );
}

#[test]
fn a_literal_replaced_by_a_constant_names_both() {
    let rats = edit_rationales(&[
        (
            "a.py",
            "def f():\n    x = 1\n    time.sleep(30)\n",
            "def f():\n    x = 1\n    time.sleep(TIMEOUT)\n",
        ),
        (
            "a.java",
            "class A {\n  void f() {\n    int a = 1;\n    g(\"utf-8\");\n  }\n}\n",
            "class A {\n  void f() {\n    int a = 1;\n    g(Charsets.UTF_8);\n  }\n}\n",
        ),
        // a variable, not a constant
        (
            "a.py",
            "def f():\n    x = 1\n    time.sleep(30)\n",
            "def f():\n    x = 1\n    time.sleep(timeout)\n",
        ),
        // NULL is no named value
        (
            "a.c",
            "int f(void) {\n  int a = 1;\n  g(\"x\");\n}\n",
            "int f(void) {\n  int a = 1;\n  g(NULL);\n}\n",
        ),
        // a string's text changed, shouting or not
        (
            "a.js",
            "function f() {\n  const a = 1;\n  g({code: 'ABORT_ERR'});\n}\n",
            "function f() {\n  const a = 1;\n  g({code: 'ERR_CLOSED'});\n}\n",
        ),
    ]);
    assert_eq!(
        rats,
        vec![
            "replaces 30 with constant TIMEOUT in f",
            "replaces \"utf-8\" with constant Charsets.UTF_8 in A.f",
            "edits f",
            "edits f",
            "changes \"ABORT_ERR\" → \"ERR_CLOSED\" in f",
        ]
    );
}

#[test]
fn a_defaulted_parameter_appended_leaves_callers_unaffected() {
    let rats = edit_rationales(&[
        (
            "a.py",
            "def f(a):\n    return a\n",
            "def f(a, b=1):\n    return a\n",
        ),
        (
            "a.py",
            "def f(\n    a,\n    c=2,\n):\n    return a\n",
            "def f(\n    a,\n    c=2,\n    d: int = 3,\n):\n    return a\n",
        ),
        (
            "a.py",
            "def f(a, **kw):\n    return a\n",
            "def f(a, b=None, **kw):\n    return a\n",
        ),
        (
            "a.ts",
            "export function f(a: number) {\n  return a;\n}\n",
            "export function f(a: number, b?: string) {\n  return a;\n}\n",
        ),
        (
            "a.js",
            "function f(a) {\n  return a;\n}\n",
            "function f(a, b = 1) {\n  return a;\n}\n",
        ),
        (
            "a.cpp",
            "void f(int a);\nint g();\n",
            "void f(int a, int b = 0);\nint g();\n",
        ),
        // ahead of another parameter, it takes that one's positional argument
        (
            "a.py",
            "def f(a, c=2):\n    return a\n",
            "def f(a, b=1, c=2):\n    return a\n",
        ),
        // no default: every caller must pass it
        (
            "a.py",
            "def f(a):\n    return a\n",
            "def f(a, b):\n    return a\n",
        ),
    ]);
    assert_eq!(
        rats,
        vec![
            "adds optional parameter b to f",
            "adds optional parameter d to f",
            "adds optional parameter b to f",
            "adds optional parameter b to f",
            "adds optional parameter b to f",
            "adds optional parameter b to f",
            "changes signature of f",
            "changes signature of f",
        ]
    );
}

#[test]
fn a_function_made_async_is_named() {
    let rats = edit_rationales(&[
        (
            "a.py",
            "def f(a):\n    return a\n",
            "async def f(a):\n    return a\n",
        ),
        (
            "a.ts",
            "class K {\n  m(a) {\n    return a;\n  }\n}\n",
            "class K {\n  async m(a) {\n    return a;\n  }\n}\n",
        ),
        (
            "a.rs",
            "pub async fn f(a: u32) -> u32 {\n    a\n}\n",
            "pub fn f(a: u32) -> u32 {\n    a\n}\n",
        ),
        (
            "a.js",
            "function f(p) {\n  const a = 1;\n  p.then((x) => g(x));\n}\n",
            "function f(p) {\n  const a = 1;\n  p.then(async (x) => g(x));\n}\n",
        ),
    ]);
    assert_eq!(
        rats,
        vec![
            "makes f async",
            "makes m async",
            "makes f synchronous",
            "makes a callback async in f",
        ]
    );
}

#[test]
fn an_added_file_counts_every_import_in_its_more() {
    let new = "import {a, b, c} from 'x';\nimport {\n\td,\n\te,\n} from 'y';\n";
    let hs = fixture::hunks("a.ts", "", new);
    let rats: Vec<&str> = hs.iter().map(|h| h.rationale.as_str()).collect();
    assert_eq!(rats, vec!["adds import a, b, c, and 2 more"], "{hs:?}");
}

#[test]
fn an_import_swapped_in_place_replaces_rather_than_adds() {
    let old = "#include \"fvcDiv.H\"\n#include \"zeroGradient.H\"\n";
    let new = "#include \"fviDiv.H\"\n#include \"zeroGradient.H\"\n";
    let hs = fixture::hunks("a.C", old, new);
    let rats: Vec<&str> = hs.iter().map(|h| h.rationale.as_str()).collect();
    assert_eq!(
        rats,
        vec!["replaces import fvcDiv.H with fviDiv.H"],
        "{hs:?}"
    );
}

#[test]
fn a_new_file_with_code_under_its_imports_is_not_an_import_hunk() {
    let new = "import {a} from 'x';\n\nawait a();\nawait a();\n";
    let hs = fixture::hunks("a.js", "", new);
    assert!(hs.iter().all(|h| !h.rationale.contains("import")), "{hs:?}");
}

#[test]
fn a_package_line_and_imports_stay_an_import_hunk() {
    for (path, new) in [
        (
            "A.java",
            "package a.b;\n\nimport java.util.List;\nimport java.util.Map;\n",
        ),
        ("a.go", "package a\n\nimport (\n\t\"fmt\"\n\t\"os\"\n)\n"),
    ] {
        let hs = fixture::hunks(path, "", new);
        assert!(
            hs.iter().all(|h| h.rationale.starts_with("adds import")),
            "{path}: {hs:?}"
        );
    }
}

#[test]
fn a_header_include_guard_around_includes_stays_an_import_hunk() {
    let new = "#ifndef A_H\n#define A_H\n\n#include <stdio.h>\n#include <stdlib.h>\n\n#endif\n";
    let hs = fixture::hunks("a.h", "", new);
    assert!(
        hs.iter().all(|h| h.rationale.starts_with("adds import")),
        "{hs:?}"
    );
}
