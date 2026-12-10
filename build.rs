use serde_json::Value;
use std::fmt::Write;

fn main() {
    go_template();
    lean();
    foam();
    hunch_model();
}

// Compiles the one grammar this crate vendors rather than takes as a
// dependency: Go templates (Helm), which no crate publishes for a current
// tree-sitter. See grammars/tree-sitter-go-template/README.md.
fn go_template() {
    let dir = std::path::Path::new("grammars/tree-sitter-go-template/src");
    println!("cargo:rerun-if-changed={}", dir.join("parser.c").display());
    cc::Build::new()
        .include(dir)
        .file(dir.join("parser.c"))
        // generated parsers trip these; upstream ships them the same way
        .flag_if_supported("-Wno-unused-parameter")
        .flag_if_supported("-Wno-unused-but-set-variable")
        .compile("tree-sitter-go-template");
}

// Lean 4, behind the `lean` feature. The parser is vendored compressed (see
// grammars/tree-sitter-lean/README.md), so it is inflated into OUT_DIR first.
#[cfg(feature = "lean")]
fn lean() {
    use std::io::Read;
    let dir = std::path::Path::new("grammars/tree-sitter-lean/src");
    let packed = dir.join("parser.c.zst");
    println!("cargo:rerun-if-changed={}", packed.display());
    println!("cargo:rerun-if-changed={}", dir.join("scanner.c").display());
    println!(
        "cargo:rerun-if-changed={}",
        dir.join("tree_sitter").display()
    );
    let file =
        std::fs::File::open(&packed).unwrap_or_else(|e| panic!("open {}: {e}", packed.display()));
    let mut parser = Vec::new();
    ruzstd::decoding::StreamingDecoder::new(file)
        .unwrap_or_else(|e| panic!("{} is not zstd: {e}", packed.display()))
        .read_to_end(&mut parser)
        .unwrap_or_else(|e| panic!("inflate {}: {e}", packed.display()));
    let out =
        std::path::Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("lean-parser.c");
    std::fs::write(&out, parser).unwrap_or_else(|e| panic!("write {}: {e}", out.display()));
    cc::Build::new()
        .include(dir)
        .file(out)
        .file(dir.join("scanner.c"))
        .flag_if_supported("-Wno-unused-parameter")
        .flag_if_supported("-Wno-unused-but-set-variable")
        // upstream's scanner discards `array_pop`'s value
        .flag_if_supported("-Wno-unused-value")
        .compile("tree-sitter-lean");
}
#[cfg(not(feature = "lean"))]
fn lean() {}

// OpenFOAM dictionaries, behind the `foam` feature; see
// grammars/tree-sitter-foam/README.md.
#[cfg(feature = "foam")]
fn foam() {
    let dir = std::path::Path::new("grammars/tree-sitter-foam/src");
    println!("cargo:rerun-if-changed={}", dir.join("parser.c").display());
    println!("cargo:rerun-if-changed={}", dir.join("scanner.c").display());
    println!(
        "cargo:rerun-if-changed={}",
        dir.join("tree_sitter").display()
    );
    cc::Build::new()
        .include(dir)
        .file(dir.join("parser.c"))
        .file(dir.join("scanner.c"))
        .flag_if_supported("-Wno-unused-parameter")
        .flag_if_supported("-Wno-unused-but-set-variable")
        // upstream's keyword lexer never jumps to START_LEXER's `next_state`
        .flag_if_supported("-Wno-unused-label")
        .compile("tree-sitter-foam");
}
#[cfg(not(feature = "foam"))]
fn foam() {}

// hunch's trained heads (scripts/hunch-train.py) as static arrays, so the
// engine never parses JSON for them: each head's trees become one node list
// with indices made absolute and a root per tree, a logistic head its four
// vectors. All heads read the one feature schema. See `crate::hunch::Model`.
fn hunch_model() {
    let path = "src/hunch.json";
    println!("cargo:rerun-if-changed={path}");
    let doc: Value = serde_json::from_str(&std::fs::read_to_string(path).expect("src/hunch.json"))
        .expect("src/hunch.json is JSON");
    let names: Vec<&str> = doc["feature_schema"]["names"]
        .as_array()
        .expect("feature_schema.names")
        .iter()
        .map(|n| n.as_str().expect("a feature name"))
        .collect();
    let hash = doc["feature_schema"]["hash"]
        .as_str()
        .expect("feature_schema.hash");
    // absent from a model trained before fingerprints: tests/hunch.rs then
    // asks for a retrain rather than the build failing
    let fingerprint = doc["fingerprint"].as_str();
    let mut out = format!(
        "static NAMES: [&str; {}] = {names:?};\nstatic SCHEMA_HASH: &str = {hash:?};\n\
         static FINGERPRINT: Option<&str> = {fingerprint:?};\n",
        names.len()
    );
    let head = |name: &str| {
        let h = &doc["heads"][name];
        assert!(h.is_object(), "hunch: no head {name}");
        h
    };
    // the policy `--hunch` applies to the noise flag, only once the trainer's
    // promotion gate passed it; absent, the guess stays a shadow
    let skip = head("should_skip");
    let policy = &skip["policy"];
    if policy["passes"].as_bool() == Some(true) {
        let at = |k: &str| policy[k].as_f64().unwrap_or_else(|| panic!("policy.{k}"));
        writeln!(
            out,
            "static POLICY: Option<Policy> = Some(Policy {{ unhide: {:?}, hide: {:?} }});",
            at("unhide"),
            at("hide")
        )
        .unwrap();
    } else {
        out.push_str("static POLICY: Option<Policy> = None;\n");
    }
    // the faithful head stays a shadow: its doubt gate has not passed
    model(&mut out, "SKIP", &skip["model"], &names);
    model(&mut out, "FAITHFUL", &head("faithful")["model"], &names);
    // `--hunch` orders freed groups by attention only once its gate passed
    let attention = head("attention");
    writeln!(
        out,
        "static ATTENTION_ORDERS: bool = {};",
        attention["policy"]["passes"].as_bool() == Some(true)
    )
    .unwrap();
    model(&mut out, "ATTENTION", &attention["model"], &names);
    let dest =
        std::path::Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("hunch_model.rs");
    std::fs::write(dest, out).expect("write hunch_model.rs");
}

/// One head's model as `static {prefix}: Model`.
fn model(out: &mut String, prefix: &str, model: &Value, names: &[&str]) {
    match model["type"].as_str() {
        Some("lightgbm") => {
            assert_eq!(model["link"], "sigmoid", "hunch: only a sigmoid link");
            let (mut nodes, mut roots) = (String::new(), vec![]);
            let mut n = 0;
            for tree in model["trees"].as_array().expect("model.trees") {
                let tree = tree.as_array().expect("a tree is a node list");
                roots.push(n);
                for node in tree {
                    if let Some(v) = node.get("leaf_value") {
                        writeln!(nodes, "Node::Leaf({}),", f32_lit(v)).unwrap();
                        continue;
                    }
                    let feature = node["feature"].as_u64().expect("feature") as usize;
                    assert!(feature < names.len(), "hunch: split on feature {feature}");
                    let child = |k: &str| {
                        let c = node[k].as_u64().expect(k) as usize;
                        assert!(c < tree.len(), "hunch: {k} child {c} outside its tree");
                        n + c
                    };
                    writeln!(
                        nodes,
                        "Node::Split {{ feature: {feature}, threshold: {}, left: {}, right: {}, value: {} }},",
                        f32_lit(&node["threshold"]),
                        child("left"),
                        child("right"),
                        f32_lit(&node["internal_value"]),
                    )
                    .unwrap();
                }
                n += tree.len();
            }
            writeln!(
                out,
                "static {prefix}_NODES: [Node; {n}] = [\n{nodes}];\n\
                 static {prefix}_ROOTS: [u32; {}] = {roots:?};\n\
                 static {prefix}: Model = Model::Trees {{ nodes: &{prefix}_NODES, roots: &{prefix}_ROOTS }};",
                roots.len()
            )
            .unwrap();
        }
        Some("logistic") => {
            let vector = |k: &str| {
                let v = model[k].as_array().expect(k);
                assert_eq!(v.len(), names.len(), "hunch: {k} has one value per feature");
                let items: Vec<String> = v.iter().map(f32_lit).collect();
                format!("[{}]", items.join(", "))
            };
            writeln!(
                out,
                "static {prefix}: Model = Model::Logistic {{ mean: &{}, scale: &{}, coef: &{}, intercept: {} }};",
                vector("mean"),
                vector("scale"),
                vector("coef"),
                f32_lit(&model["intercept"]),
            )
            .unwrap();
        }
        other => panic!("hunch: unknown model type {other:?}"),
    }
}

/// A JSON number as an f32 literal; `{:?}` prints the shortest form that
/// reads back to the same f32.
fn f32_lit(v: &Value) -> String {
    format!("{:?}f32", v.as_f64().expect("a number") as f32)
}
