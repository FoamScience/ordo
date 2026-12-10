//! lean 4: a `theorem` (or `lemma`), `def`, `abbrev`, `instance`, `structure`
//! and `inductive` are each a definition named by their `name` field, wrapped
//! with their attributes and modifiers in a `declaration`.
mod fixture;
use fixture::{hunks as one, run_file as run};

fn defines(path: &str, old: &str, new: &str) -> Vec<String> {
    one(path, old, new)
        .into_iter()
        .flat_map(|h| h.defines)
        .collect()
}

fn details(path: &str, old: &str, new: &str) -> Vec<String> {
    one(path, old, new)
        .into_iter()
        .flat_map(|h| h.details)
        .collect()
}

#[test]
fn a_theorem_and_a_def_are_units() {
    let old = "import Mathlib.Data.Nat.Basic\n\nnamespace Demo\n\nend Demo\n";
    let new = "import Mathlib.Data.Nat.Basic\n\nnamespace Demo\n\ndef double (n : Nat) : Nat := n + n\n\ntheorem double_eq (n : Nat) : double n = 2 * n := by\n  unfold double\n  omega\n\nend Demo\n";
    let out = run("Demo.lean", old, new);
    assert!(
        !out.files[0].degraded && !out.files[0].unsupported,
        "{out:?}"
    );
    let d = defines("Demo.lean", old, new);
    assert!(d.contains(&"double".to_string()), "{d:?}");
    assert!(d.contains(&"double_eq".to_string()), "{d:?}");
}

#[test]
fn a_lemma_and_an_abbrev_are_named() {
    let d = defines(
        "A.lean",
        "def keep := 1\n",
        "def keep := 1\n\nabbrev Pt := Nat\n\nlemma pt_eq (n : Pt) : n = n := rfl\n",
    );
    assert_eq!(d, vec!["Pt", "pt_eq"]);
}

// known upstream gap: the grammar parses `namespace Demo` as a lone header,
// not a block holding what follows, so `t` is not scoped as `Demo.t`. Should
// upstream nest it, this assertion changes for the better.
#[test]
fn known_gap_a_namespace_does_not_scope_its_declarations() {
    let hs = one(
        "N.lean",
        "namespace Demo\n\ntheorem t (n : Nat) : n = n := rfl\n\nend Demo\n",
        "namespace Demo\n\ntheorem t (n : Nat) : n = n := by rfl\n\nend Demo\n",
    );
    let enclosing: Vec<Option<&str>> = hs.iter().map(|h| h.enclosing.as_deref()).collect();
    assert_eq!(enclosing, vec![Some("t")], "{hs:?}");
}

#[test]
fn an_axiom_and_an_opaque_are_named() {
    let d = defines(
        "X.lean",
        "def keep := 1\n",
        "def keep := 1\n\naxiom ax : 1 = 1\n\nopaque secret : Nat\n",
    );
    assert_eq!(d, vec!["ax", "secret"]);
}

#[test]
fn a_named_instance_defines_its_name_and_an_anonymous_one_defines_nothing() {
    let d = defines(
        "I.lean",
        "structure P where\n  x : Nat\n",
        "structure P where\n  x : Nat\n\ninstance : Inhabited P := ⟨⟨0⟩⟩\n\ninstance instReprP : Repr P where\n  reprPrec _ _ := \"p\"\n",
    );
    assert_eq!(d, vec!["instReprP"]);
}

#[test]
fn structure_fields_and_inductive_constructors_are_members() {
    let d = details(
        "S.lean",
        "structure Point where\n  x : Nat\n  w : Nat := 0\n",
        "structure Point where\n  x : Nat\n  w : Nat := 0\n  h : Nat\n",
    );
    assert_eq!(d, vec!["adds h to Point"]);
    let d = details(
        "C.lean",
        "inductive Color where\n  | red\n  | green\n",
        "inductive Color where\n  | red\n  | green\n  | blue\n",
    );
    assert_eq!(d, vec!["adds blue to Color"]);
}

// the grammar's gaps: only the first of `x y : T` names a field, and an
// attributed field fails to parse
#[test]
fn a_multi_name_field_is_named_by_its_first_name_only() {
    let d = details(
        "M.lean",
        "structure P3 where\n  a : Nat\n",
        "structure P3 where\n  a : Nat\n  x y : Nat\n",
    );
    assert_eq!(d, vec!["adds x to P3"]);
}

// particode's ParticodeProofs/Waves.lean: the grammar cannot read `set … with`
// or the multi-line `nlinarith [...]`, so the proof body holds an ERROR node.
// The theorem node around it survives: the hunk still names it, and the file
// is neither degraded nor unsupported
#[test]
fn a_tactic_block_the_grammar_cannot_read_keeps_its_theorem() {
    let thm = |hint: &str| {
        format!(
            "theorem sponge (dt sigma w u : ℝ)\n    (hdt : 0 < dt) (hs : 0 ≤ sigma) (hw : 0 ≤ w) :\n    (f dt sigma w * u) * (f dt sigma w * u) ≤ u * u := by\n  have hpos := f_pos dt sigma w hdt hs hw\n  have hle := f_le_one dt sigma w hdt hs hw\n  set d := f dt sigma w with hd\n  nlinarith [mul_self_nonneg u, hpos, hle,\n    mul_nonneg (sub_nonneg.2 hle) (add_pos (by linarith : (0:ℝ) < 1) {hint}).le]\n"
        )
    };
    let out = run("W.lean", &thm("hpos"), &thm("hle"));
    assert!(
        !out.files[0].degraded && !out.files[0].unsupported,
        "{out:?}"
    );
    let h = &out.files[0].hunks[0];
    assert_eq!(h.enclosing.as_deref(), Some("sponge"), "{h:?}");
}

#[test]
fn commenting_out_lean_code_says_so() {
    for (old, new) in [
        (
            "def f : Nat :=\n  let a := 1\n  a\n",
            "def f : Nat :=\n  -- let a := 1\n  a\n",
        ),
        (
            "def f : Nat :=\n  let a := 1\n  a\n",
            "def f : Nat :=\n  /- let a := 1 -/\n  a\n",
        ),
    ] {
        let out = run("F.lean", old, new);
        assert_eq!(
            out.files[0].hunks[0].rationale, "comments out code in f",
            "{new}"
        );
    }
}
