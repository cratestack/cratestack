//! `@share`, `@@share` and the `packed` switch change no op contract digest and
//! no wire shape (they say nothing about a byte of a body), and each moves the
//! schema's own digest as any edit does. Proved on every committed schema that
//! parses, at every place where `@share` may stand, one at a time.

mod common;
use common::*;

use std::path::{Path, PathBuf};
use std::process::Command;

use cratestack_core::schema::{Attribute, SourceSpan};
use cratestack_core::{Schema, digest_hex, op_contract_digests, schema_digest_hex, wire_shapes};

fn attribute(raw: &str) -> Attribute {
    Attribute {
        raw: raw.to_owned(),
        span: SourceSpan {
            start: 0,
            end: raw.len(),
            line: 1,
        },
    }
}

fn op_digests(schema: &Schema) -> Vec<(String, String)> {
    op_contract_digests(schema)
        .into_iter()
        .map(|(key, digest)| (key, digest_hex(&digest)))
        .collect()
}

fn shapes(schema: &Schema) -> Vec<(String, String)> {
    wire_shapes(schema)
        .into_iter()
        .map(|(key, shape)| (key, shape.map(|s| s.canonical).unwrap_or_default()))
        .collect()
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

/// Every schema with `@share` on one procedure or `@@share` on one model, and
/// the schema itself with the switch on.
fn variants(schema: &Schema) -> Vec<Schema> {
    let mut out = Vec::new();
    for p in 0..schema.procedures.len() {
        let mut s = schema.clone();
        s.procedures[p].attributes.push(attribute("@share"));
        out.push(s);
    }
    for p in 0..schema.subscription_procedures.len() {
        let mut s = schema.clone();
        s.subscription_procedures[p]
            .attributes
            .push(attribute("@share"));
        out.push(s);
    }
    for m in 0..schema.models.len() {
        let mut s = schema.clone();
        s.models[m].attributes.push(attribute("@@share"));
        out.push(s);
    }
    let mut switched = schema.clone();
    // Flipped, not set: some committed schemas switch it on already.
    switched.packed = !schema.packed;
    out.push(switched);
    out
}

#[test]
fn no_op_digest_and_no_shape_moves_on_any_committed_schema() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    if !root.join("crates/cratestack-macros/src").is_dir() {
        return;
    }
    let (mut schemas, mut added) = (0usize, 0usize);
    let (mut moved, mut same_sha) = (Vec::new(), Vec::new());
    for path in committed(&root) {
        let source = std::fs::read_to_string(&path).expect("a readable schema");
        let name = path.display().to_string();
        let Ok(schema) = cratestack_parser::parse_schema_named(&name, &source) else {
            continue;
        };
        schemas += 1;
        let (ops, shape, sha) = (
            op_digests(&schema),
            shapes(&schema),
            schema_digest_hex(&schema),
        );
        for (i, edited) in variants(&schema).iter().enumerate() {
            added += 1;
            if op_digests(edited) != ops || shapes(edited) != shape {
                moved.push(format!("{name} #{i}"));
            }
            if schema_digest_hex(edited) == sha {
                same_sha.push(format!("{name} #{i}"));
            }
        }
    }
    assert!(
        moved.is_empty(),
        "an op digest or a shape moved:\n{}",
        moved.join("\n")
    );
    assert!(
        same_sha.is_empty(),
        "the schema's own digest must move with every edit:\n{}",
        same_sha.join("\n")
    );
    assert!(
        schemas > 100 && added > 500,
        "{schemas} schemas, {added} additions"
    );
}

#[test]
fn a_written_schema_keeps_its_op_digests_through_the_parser() {
    let procedure = format!("{BASE}  @share\n");
    assert_eq!(digests(&procedure), digests(BASE));
    assert_unchanged(&edit(
        "  @@allow(\"read\", auth() != null)\n}",
        "  @@allow(\"read\", auth() != null)\n  @@share\n}",
    ));
    let switched = BASE.replace("transport rpc\n", "transport rpc packed\n");
    assert_ne!(switched, BASE);
    // Unvalidated: with the switch on, `check` would ask these models for an answer.
    let on = cratestack_parser::parse_schema_unvalidated(&switched).expect("parses");
    assert!(on.packed);
    let off = cratestack_parser::parse_schema_unvalidated(BASE).expect("parses");
    assert_eq!(
        op_digests(&on),
        op_digests(&off),
        "the switch moves no op digest"
    );
    assert_eq!(shapes(&on), shapes(&off), "nor a shape");
    assert_ne!(schema_digest_hex(&on), schema_digest_hex(&off));
}
