//! C++ qualified names: the scope an out-of-class `a::Foo::f` names, read
//! past a macro tree-sitter took for its return type, and the classes a file
//! defines, which tell a member `Foo::f` (closed to other files) from a
//! namespace's function (open to them).

use crate::extract::tidy_ident;
use crate::lang;
use std::collections::HashSet;
use tree_sitter::Node;

/// The qualified names (`a::Outer::Inner`) of the c/c++ classes, structs and
/// unions a file defines (with a body: `class A;` only declares one), and the
/// names a `typedef` gives one.
pub(crate) fn class_names(root: Node, src: &[u8]) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut todo = vec![(root, String::new())];
    let join = |path: &str, name: String| {
        if path.is_empty() {
            name
        } else {
            format!("{path}::{name}")
        }
    };
    while let Some((n, path)) = todo.pop() {
        if let Some(alias) = typedef_alias(n, src) {
            out.insert(join(&path, alias));
        }
        let name = scope_name(n, src);
        let class = n.kind() != "namespace_definition"
            && name.is_some()
            && n.child_by_field_name("body").is_some();
        let inner = match name {
            Some(name) => join(&path, name),
            None => path,
        };
        if class {
            out.insert(inner.clone());
        }
        let mut cur = n.walk();
        todo.extend(n.named_children(&mut cur).map(|c| (c, inner.clone())));
    }
    out
}

fn text(m: Node, src: &[u8]) -> Option<String> {
    let t = m.utf8_text(src).ok()?;
    Some(tidy_ident(t.split('<').next().unwrap_or(t).trim()))
}

fn is_specifier(kind: &str) -> bool {
    matches!(
        kind,
        "class_specifier" | "struct_specifier" | "union_specifier"
    )
}

/// `T` in `typedef struct [S] { … } T;`.
fn typedef_alias(n: Node, src: &[u8]) -> Option<String> {
    if n.kind() != "type_definition" {
        return None;
    }
    n.child_by_field_name("type")
        .filter(|t| is_specifier(t.kind()) && t.child_by_field_name("body").is_some())?;
    n.child_by_field_name("declarator")
        .filter(|d| d.kind() == "type_identifier")
        .and_then(|d| text(d, src))
}

/// The name a c/c++ namespace, class, struct or union `n` is known by. An
/// unnamed `typedef struct { … } T` is `T`; `class API Foo { … }`, which
/// tree-sitter reads as a function `Foo` returning `class API`, is `Foo`.
fn scope_name(n: Node, src: &[u8]) -> Option<String> {
    match n.kind() {
        "namespace_definition" => n.child_by_field_name("name").and_then(|m| text(m, src)),
        k if is_specifier(k) => n
            .child_by_field_name("name")
            .and_then(|m| text(m, src))
            .or_else(|| {
                let p = n.parent()?;
                p.child_by_field_name("type").filter(|t| *t == n)?;
                typedef_alias(p, src)
            }),
        "function_definition" => exported_class_name(n, src),
        _ => None,
    }
}

/// `Foo` in `class API Foo { … }`: the first identifier after `class API`, an
/// ERROR's included, since tree-sitter takes `Foo : public B` or `Foo final`
/// apart in more than one way. A function returning a struct
/// (`struct stat f() { … }`) has a function declarator, and no such name.
fn exported_class_name(n: Node, src: &[u8]) -> Option<String> {
    let ty = n
        .child_by_field_name("type")
        .filter(|t| is_specifier(t.kind()) && t.child_by_field_name("body").is_none())?;
    n.child_by_field_name("declarator")
        .filter(|d| d.kind() == "identifier")?;
    let mut cur = n.walk();
    let first = n
        .named_children(&mut cur)
        .skip_while(|c| *c != ty)
        .skip(1)
        .find_map(|c| match c.kind() {
            "identifier" => Some(c),
            "ERROR" => c.named_child(0).filter(|i| i.kind() == "identifier"),
            _ => None,
        });
    first.and_then(|f| text(f, src))
}

/// What a c++ declarator holds past the return type tree-sitter folded into
/// it, when a macro it took for the type (`Mac std::uint64_t f(…)`) is not
/// blanked (see cpp_macro.rs). Three shapes, pinned in tests/symbols.rs: an
/// invented `::` (`uint64_t f`), an ERROR holding the first class segment
/// (`uint64_t Foo::f`), or that ERROR inside a template type
/// (`uint64_t G<T>::f`).
pub(crate) struct PastReturn<'t> {
    /// the first class segment, when an ERROR holds it
    lead: Option<(Node<'t>, bool)>,
    /// the declarator after the return type: `f`, or `Bar::f`
    pub(crate) rest: Node<'t>,
}

fn error_ident(n: Node) -> Option<Node> {
    let mut cur = n.walk();
    let err = n.children(&mut cur).find(|c| c.kind() == "ERROR")?;
    (err.named_child_count() == 1)
        .then(|| err.named_child(0))
        .flatten()
        .filter(|i| lang::is_ident(i.kind()))
}

/// `A` for the `x` of a c++ `int A::x = 3;`.
pub(crate) fn qualifier_of(id: Node, src: &[u8]) -> Option<String> {
    let q = id.parent().filter(|p| p.kind() == "qualified_identifier")?;
    let t = q.child_by_field_name("scope")?.utf8_text(src).ok()?;
    Some(tidy_ident(t.split('<').next().unwrap_or(t).trim()))
}

/// Whether the declaration a declarator sits in has a bare name for its
/// type, as a macro taken for one does, or none (`explicit MACRO Foo(…)`);
/// `int Foo::a b::f` is only broken.
fn typed_by_a_name(declarator: Node) -> bool {
    let mut p = declarator.parent();
    while let Some(n) = p.filter(|n| n.kind().ends_with("declarator")) {
        p = n.parent();
    }
    p.and_then(|d| d.child_by_field_name("type"))
        .is_none_or(|t| t.kind() == "type_identifier")
}

pub(crate) fn past_return_type(node: Node<'_>) -> Option<PastReturn<'_>> {
    if node.kind() != "qualified_identifier" || !typed_by_a_name(node) {
        return None;
    }
    let mut at = node;
    let mut past = None;
    while at.kind() == "qualified_identifier" {
        let (Some(name), Some(scope)) = (
            at.child_by_field_name("name"),
            at.child_by_field_name("scope"),
        ) else {
            break;
        };
        let mut cur = at.walk();
        let invented = at
            .children(&mut cur)
            .any(|c| c.kind() == "::" && c.is_missing());
        let lead = error_ident(at).map(|e| (e, false)).or_else(|| {
            (scope.kind() == "template_type")
                .then(|| error_ident(scope))
                .flatten()
                .map(|e| (e, true))
        });
        if invented || lead.is_some() {
            past = Some(PastReturn { lead, rest: name });
        }
        at = name;
    }
    past
}

/// The scope an out-of-class c++ definition names: every qualifier segment
/// (`a::b::Foo::f` gives `a`, `b`, `Foo`), joined like enclosing scopes
/// whether a segment is a class or a namespace.
#[derive(Default)]
pub(crate) struct Qualifier {
    pub(crate) segs: Vec<String>,
    /// the last segment is surely a class: `X<T>::f`, `X<T>::B::f`, or
    /// `X::X` / `X::~X`
    pub(crate) class: bool,
    /// spelled from the global namespace (`::a::f`): no enclosing scope
    pub(crate) global: bool,
    /// the first segment is a template, so a class (`Foo<T>::f`)
    lead_template: bool,
}

impl Qualifier {
    /// `own` as a rationale names it: `Foo::f`, its qualifier's last segment
    /// kept.
    pub(crate) fn shown(&self, own: &str) -> Option<String> {
        self.segs.last().map(|last| format!("{last}::{own}"))
    }

    /// Appends the segments to the enclosing `scope`. `Foam::kt::S::nu`
    /// inside `namespace Foam { namespace kt {` names Foam.kt.S: a qualifier
    /// that starts at an enclosing scope restarts there, unless it starts
    /// with a class (`Foo<T>::f`, `Foo::Foo()`, `Foo::~Foo()`), found before
    /// a namespace `Foo`.
    pub(crate) fn place(
        self,
        own: &str,
        ctor: bool,
        scope: &mut Vec<String>,
        classes: &HashSet<String>,
    ) {
        let lead_class = self.lead_template
            || ctor && self.segs.len() == 1 && self.segs[0] == own.trim_start_matches('~');
        if self.global {
            scope.clear();
        } else if let Some(i) = self
            .segs
            .first()
            .filter(|_| !lead_class)
            .and_then(|f| restart_at(scope, f, classes))
        {
            scope.truncate(i);
        }
        scope.extend(self.segs);
    }
}

/// Where c++ lookup finds a qualifier's first segment `seg` from inside
/// `scope`: the innermost level holding a namespace or a file's class so
/// named (`b` inside `namespace a::b { struct b` is a.b.b, not a.b).
fn restart_at(scope: &[String], seg: &str, classes: &HashSet<String>) -> Option<usize> {
    (0..=scope.len()).rev().find(|&i| {
        let class = match i {
            0 => seg.to_string(),
            _ => format!("{}::{seg}", scope[..i].join("::")),
        };
        scope.get(i).is_some_and(|s| s == seg) || classes.contains(&class)
    })
}

pub(crate) fn qualified_scope(node: Node, src: &[u8]) -> Qualifier {
    qualified_parts(node, src).unwrap_or_default()
}

fn qualified_parts(node: Node, src: &[u8]) -> Option<Qualifier> {
    let mut at = node.child_by_field_name("declarator")?;
    while at.kind() != "qualified_identifier" {
        at = match at.child_by_field_name("declarator") {
            Some(d) => d,
            None if at.kind() == "reference_declarator" => at.named_child(0)?,
            None => return None,
        };
    }
    // (segment, is a template, the name it qualifies)
    let mut levels = vec![];
    if let Some(past) = past_return_type(at) {
        if let Some((lead, templated)) = past.lead {
            levels.push((lead.utf8_text(src).ok()?.to_string(), templated, past.rest));
        }
        at = past.rest;
    }
    let mut global = false;
    while at.kind() == "qualified_identifier" {
        let name = at.child_by_field_name("name")?;
        let Some(scope) = at.child_by_field_name("scope") else {
            global = true;
            at = name;
            continue;
        };
        let text = scope.utf8_text(src).ok()?;
        let bare = tidy_ident(text.split('<').next().unwrap_or(text).trim());
        levels.push((bare, scope.kind() == "template_type", name));
        at = name;
    }
    let own = levels
        .last()
        .and_then(|(_, _, name)| name.utf8_text(src).ok())
        .map(|n| n.trim_start_matches('~'));
    let class = levels.iter().any(|(_, templated, _)| *templated)
        || levels
            .last()
            .is_some_and(|(b, _, _)| own == Some(b.as_str()));
    Some(Qualifier {
        lead_template: levels.first().is_some_and(|(_, templated, _)| *templated),
        segs: levels.into_iter().map(|(b, _, _)| b).collect(),
        class,
        global,
    })
}
