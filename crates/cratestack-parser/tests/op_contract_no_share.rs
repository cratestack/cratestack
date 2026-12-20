//! `@no_share` and `@@no_share` show in the wire shape, and the schema's own digest
//! moves with them as with any edit, but the op
//! contract digest, which signed clients are locked to, must not move when one is
//! added. Proved on every committed schema that parses, at every place where the
//! attribute may stand, one place at a time, and on a written schema through the
//! parser. The control is the wire shape: the same additions do move it, so the
//! test cannot pass for an attribute that nothing reads.

mod common;
use common::*;

use std::path::{Path, PathBuf};
use std::process::Command;

use cratestack_core::schema::{Attribute, SourceSpan};
use cratestack_core::{Schema, digest_hex, op_contract_digests, wire_shapes};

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

/// Where `@no_share` may stand, as a way to add it to a copy of the schema.
#[derive(Debug, Clone)]
enum Place {
    Model(usize),
    ModelField(usize, usize),
    TypeField(usize, usize),
    Procedure(usize),
    Subscription(usize),
}

fn places(schema: &Schema) -> Vec<Place> {
    let mut out = Vec::new();
    for (m, model) in schema.models.iter().enumerate() {
        out.push(Place::Model(m));
        out.extend((0..model.fields.len()).map(|f| Place::ModelField(m, f)));
    }
    for (t, ty) in schema.types.iter().enumerate() {
        out.extend((0..ty.fields.len()).map(|f| Place::TypeField(t, f)));
    }
    out.extend((0..schema.procedures.len()).map(Place::Procedure));
    out.extend((0..schema.subscription_procedures.len()).map(Place::Subscription));
    out
}

fn with(schema: &Schema, place: &Place) -> Schema {
    let mut s = schema.clone();
    match *place {
        Place::Model(m) => s.models[m].attributes.push(attribute("@@no_share")),
        Place::ModelField(m, f) => s.models[m].fields[f]
            .attributes
            .push(attribute("@no_share")),
        Place::TypeField(t, f) => s.types[t].fields[f].attributes.push(attribute("@no_share")),
        Place::Procedure(p) => s.procedures[p].attributes.push(attribute("@no_share")),
        Place::Subscription(p) => s.subscription_procedures[p]
            .attributes
            .push(attribute("@no_share")),
    }
    s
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

#[test]
fn no_op_digest_moves_on_any_committed_schema_at_any_place() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    if !root.join("crates/cratestack-macros/src").is_dir() {
        return;
    }
    let (mut schemas, mut added, mut shape_moved) = (0usize, 0usize, 0usize);
    let mut moved = Vec::new();
    let mut inert = Vec::new();
    for path in committed(&root) {
        let source = std::fs::read_to_string(&path).expect("a readable schema");
        let name = path.display().to_string();
        let Ok(schema) = cratestack_parser::parse_schema_named(&name, &source) else {
            continue;
        };
        schemas += 1;
        let (before, shape_before) = (op_digests(&schema), shapes(&schema));
        for place in places(&schema) {
            let edited = with(&schema, &place);
            added += 1;
            if op_digests(&edited) != before {
                moved.push(format!("{name} {place:?}"));
            }
            if shapes(&edited) != shape_before {
                shape_moved += 1;
            } else {
                inert.push(format!("{name} {place:?}"));
            }
        }
    }
    println!("{schemas} schemas, {added} additions, {shape_moved} of them move a wire shape");
    for line in &inert {
        println!("changes no shape: {line}");
    }
    assert!(
        moved.is_empty(),
        "the op contract moved:\n{}",
        moved.join("\n")
    );
    assert!(
        schemas > 100 && added > 1000,
        "{schemas} schemas, {added} additions"
    );
    assert!(
        shape_moved > 100,
        "the control: the attribute must be read by the shape"
    );
}

#[test]
fn a_written_schema_keeps_its_op_digests_through_the_parser() {
    for (from, to) in [
        ("body String\n}", "body String @no_share\n}"),
        (
            "name   String @length(min: 1, max: 40)",
            "name   String @length(min: 1, max: 40) @no_share",
        ),
        (
            "  @@allow(\"read\", auth() != null)\n}",
            "  @@allow(\"read\", auth() != null)\n  @@no_share\n}",
        ),
        ("message String\n}", "message String @no_share\n}"),
    ] {
        assert_unchanged(&edit(from, to));
    }
    let on_procedure = format!("{BASE}  @no_share\n");
    assert_eq!(digests(&on_procedure), digests(BASE));
}
