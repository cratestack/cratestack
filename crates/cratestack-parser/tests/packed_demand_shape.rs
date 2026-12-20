//! The packed answer is asked by the wire shape, and the shape is read by
//! nobody else's idea of where lists are. Held three ways: on every committed
//! schema, with the switch on, the operations that `check` asks to answer are
//! exactly those whose answer holds a list, judged here by reading the canonical
//! text of the shape on its own (a second reader, not the core's walk); the
//! same on every schema of the format's test vectors; and a field's `@no_share`
//! wins over its model's `@@share`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use cratestack_core::{OpTarget, client_ops, wire_shapes};
use serde_json::Value;

/// Operations whose answer could not be judged at all: none is expected.
static SKIPPED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

const VECTORS: &str = include_str!("../../cratestack-codec-packed/tests/vectors/vectors.json");

/// Whether the answer of a shape holds a list, read from the canonical text.
fn list_in(node: &Value, structs: &[Value], seen: &mut BTreeSet<u64>, top: bool) -> bool {
    let Some(parts) = node.as_array() else {
        return false;
    };
    match parts.first().and_then(Value::as_str) {
        Some("list") => {
            let inner = &parts[1];
            let is_struct = matches!(
                inner
                    .as_array()
                    .and_then(|a| a.first())
                    .and_then(Value::as_str),
                Some("struct" | "model" | "one" | "many")
            );
            top || is_struct || list_in(inner, structs, seen, false)
        }
        Some("many") => true,
        Some("struct" | "model" | "one") => {
            let i = parts[1].as_u64().expect("a struct number");
            if !seen.insert(i) {
                return false;
            }
            let s = &structs[i as usize];
            s[0].as_array()
                .into_iter()
                .chain(s[1].as_array())
                .flatten()
                .any(|f| list_in(&f[1], structs, seen, false))
        }
        Some("opt" | "patch" | "apart") => list_in(&parts[1], structs, seen, top),
        _ => false,
    }
}

fn answer_holds_list(canonical: &str) -> bool {
    let shape: Value = serde_json::from_str(canonical).expect("canonical JSON");
    if shape["kind"] == "stream" {
        return true;
    }
    let structs = shape["structs"].as_array().expect("structs").clone();
    list_in(&shape["response"], &structs, &mut BTreeSet::new(), true)
}

/// The operations the check asks, read from its own messages, against the
/// oracle's list, per declaration.
fn compare(name: &str, source: &str) -> Option<usize> {
    let (schema, errors) = cratestack_parser::parse_schema_diagnostics(name, source);
    if schema.is_some() {
        return None;
    }
    let schema = cratestack_parser::parse_schema_unvalidated(source).ok()?;
    if !schema.packed {
        return None;
    }
    let asked: BTreeSet<String> = errors
        .iter()
        .filter_map(|e| {
            let m = e.to_string();
            let from = m
                .find("procedure `")
                .map(|i| (i, "procedure `"))
                .or_else(|| m.find("model `").map(|i| (i, "model `")))?;
            let rest = &m[from.0 + from.1.len()..];
            let kind = if from.1.starts_with("model") {
                "model"
            } else {
                "procedure"
            };
            let name = &rest[..rest.find('`')?];
            m.contains("must say").then(|| format!("{kind} {name}"))
        })
        .collect();
    let mut expected = BTreeSet::new();
    let shapes: Vec<_> = wire_shapes(&schema).into_iter().collect();
    for op in client_ops(&schema) {
        let found = shapes.iter().find(|(k, _)| *k == op.key);
        let holds = match found {
            Some((_, Ok(shape))) => answer_holds_list(&shape.canonical),
            // No shape: the only reason today is a composite key, and such a model
            // is asked all the same (cannot be told, so asked). Anything else
            // with no shape is counted as skipped, and the tests expect none.
            Some((_, Err(_))) => match op.target {
                OpTarget::Model(m, _)
                    if m.attributes.iter().any(|a| a.raw.starts_with("@@id(")) =>
                {
                    true
                }
                _ => {
                    SKIPPED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    continue;
                }
            },
            None => {
                SKIPPED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                continue;
            }
        };
        if holds {
            let who = match op.target {
                OpTarget::Model(m, _) => format!("model {}", m.name),
                OpTarget::Procedure(p) | OpTarget::SubscriptionProcedure(p) => {
                    format!("procedure {}", p.name)
                }
                _ => continue,
            };
            expected.insert(who);
        }
    }
    let lacking = |set: &BTreeSet<String>| {
        set.iter()
            .filter(|w| {
                let (kind, who) = w.split_once(' ').unwrap();
                let answered = if kind == "model" {
                    schema
                        .models
                        .iter()
                        .find(|m| m.name == who)
                        .is_some_and(|m| {
                            m.attributes
                                .iter()
                                .any(|a| a.raw == "@@share" || a.raw == "@@no_share")
                        })
                } else {
                    schema
                        .procedures
                        .iter()
                        .chain(&schema.subscription_procedures)
                        .find(|p| p.name == who)
                        .is_some_and(|p| {
                            p.attributes
                                .iter()
                                .any(|a| a.raw == "@share" || a.raw == "@no_share")
                        })
                };
                !answered
            })
            .cloned()
            .collect::<BTreeSet<_>>()
    };
    assert_eq!(
        asked,
        lacking(&expected),
        "{name}: the check and the shape disagree"
    );
    Some(asked.len())
}

fn committed(root: &Path) -> Vec<PathBuf> {
    let output = Command::new("git")
        .args(["ls-files", "-z", "--", "*.cstack"])
        .current_dir(root)
        .output()
        .ok()
        .filter(|o| o.status.success() && root.join(".git").exists());
    let Some(output) = output else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = String::from_utf8(output.stdout)
        .expect("UTF-8 paths")
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(|p| root.join(p))
        .collect();
    found.sort();
    found
}

/// The schema text with the switch put on its `transport` line (or added).
fn switched(source: &str) -> String {
    let mut lines: Vec<String> = source.lines().map(str::to_owned).collect();
    match lines
        .iter()
        .position(|l| l.trim_start().starts_with("transport "))
    {
        Some(i) if !lines[i].contains("packed") => lines[i].push_str(" packed"),
        Some(_) => {}
        None => lines.insert(0, "transport rest packed".to_owned()),
    }
    lines.join("\n") + "\n"
}

#[test]
fn on_every_committed_schema_the_check_asks_exactly_what_the_shape_holds() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    if !root.join("crates/cratestack-macros/src").is_dir() {
        return;
    }
    let (mut schemas, mut asked) = (0usize, 0usize);
    for path in committed(&root) {
        let source = std::fs::read_to_string(&path).expect("a readable schema");
        let name = path.display().to_string();
        // Imports and parts need the whole graph: skip what does not load alone.
        if cratestack_parser::parse_schema_named(&name, &source).is_err() {
            continue;
        }
        if let Some(n) = compare(&name, &switched(&source)) {
            schemas += 1;
            asked += n;
        }
    }
    assert!(
        schemas > 50 && asked > 100,
        "{schemas} schemas asked {asked} answers"
    );
}

#[test]
fn on_every_vector_schema_the_check_asks_exactly_what_the_shape_holds() {
    let data: Value = serde_json::from_str(VECTORS).expect("vectors.json");
    let mut seen = BTreeSet::new();
    let mut compared = 0;
    for section in ["vectors", "shapes", "counterexamples", "unwritable"] {
        for e in data[section].as_array().expect("a section") {
            let source = e["schema"].as_str().expect("a schema");
            // Only the vectors that the parser takes as they are can be asked.
            if cratestack_parser::parse_schema(source).is_err() {
                continue;
            }
            if seen.insert(source.to_owned()) && compare("vector", &switched(source)).is_some() {
                compared += 1;
            }
        }
    }
    assert!(compared > 20, "{compared} vector schemas compared");
    assert_eq!(
        SKIPPED.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "operations skipped for want of a shape"
    );
}

/// `@no_share` on a field is more specific than `@@share` on its model: the
/// shape keeps the field `apart`.
#[test]
fn a_fields_no_share_wins_over_its_models_double_share() {
    let source = "datasource db {\n  provider = \"postgresql\"\n  url = env(\"DATABASE_URL\")\n}\n\
                  transport rpc packed\nmodel M {\n  id Int @id\n  mail String @no_share\n  name String\n  @@share\n}\n";
    let schema = cratestack_parser::parse_schema(source).expect("parses");
    let shape = cratestack_core::wire_shape(&schema, "model.M.get").expect("a shape");
    assert!(
        shape.canonical.contains(r#"["mail",["apart","String"]]"#),
        "{}",
        shape.canonical
    );
    assert!(
        !shape.canonical.contains(r#"["name",["apart""#),
        "{}",
        shape.canonical
    );
}
