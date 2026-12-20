//! The wire shape that core derives from a parsed schema, against the vectors of
//! the packed format: for every schema of `vectors.json` (81 different ones), parse
//! it with the real parser, derive the shape of each operation that an entry names,
//! and compare the text and the digest byte for byte. The digest is also the one
//! that `cratestack-codec-packed` computes from that text, which is how the two
//! crates meet: core never calls the codec.
//!
//! The real parser refuses 15 of the 81 schemas today: 66 go through it as they
//! are, and the other 15 are completed in code. A vector uses `@share` or `@@share`,
//! which the parser does not accept yet, or an attribute that it does not know, or a
//! form that it does not take. (`@no_share` is accepted: five vectors that used to be
//! completed in code go through the parser now.) Those are not left out and the parser is not bent:
//! `wire_shape_support` parses the schema without the refused part and puts the
//! part into the IR afterwards. `--nocapture` lists each with the parser's own error.

use std::collections::{BTreeMap, BTreeSet};

use cratestack_codec_packed::Shape;
use cratestack_core::{Schema, digest_hex, wire_shape};
use serde_json::Value;

mod wire_shape_support;
use wire_shape_support::{restore, set_attributes, strip};

const VECTORS: &str = include_str!("../../cratestack-codec-packed/tests/vectors/vectors.json");

/// How a schema got into the test.
enum Route {
    Parser,
    Bent(String),
}

/// The real parser, or the same schema built in code where the parser refuses it.
fn schema_of(source: &str) -> (Schema, Route) {
    let error = match cratestack_parser::parse_schema(source) {
        Ok(schema) => return (schema, Route::Parser),
        Err(e) => e.to_string(),
    };
    let mut src = source.to_owned();
    let mut fixes: Vec<(&str, &str, &[&str])> = Vec::new();
    // An MCP marker needs a block of its own, and the parser lifts it out of the
    // attributes before anything reads them: the shape never sees it.
    src = src
        .replace("  @mcp(tool)\n", "")
        .replace("  @mcp(tool)", "");
    if src.contains("Vector(") {
        src.push_str("\nextension pgvector {\n}\n");
    }
    // A relation that is `@computed` and has no `@relation`, and a bare `@relation`.
    if src.contains("b B @computed") {
        src = src.replace(
            "b B @computed",
            "b B @relation(fields: [id], references: [id])",
        );
        fixes.push(("A", "b", &["@computed"]));
    }
    if src.contains("b User[] @relation\n") || src.ends_with("b User[] @relation") {
        src = src.replace(
            "b User[] @relation",
            "b User[] @relation(fields: [id], references: [id])",
        );
        fixes.push(("Job", "b", &["@relation"]));
    }
    let (stripped, moved) = strip(&src);
    let mut schema = cratestack_parser::parse_schema(&stripped).unwrap_or_else(|e| {
        panic!("the schema without its refused part must parse: {e}\n{stripped}")
    });
    restore(&mut schema, &moved);
    for (model, field, raws) in fixes {
        set_attributes(&mut schema, model, field, raws);
    }
    (schema, Route::Bent(error))
}

/// Every `(schema, key, canonical, digest if the entry has one)` that the vectors name.
fn cases(data: &Value) -> Vec<(String, String, String, Option<String>, String)> {
    let mut out = Vec::new();
    for section in ["vectors", "shapes", "counterexamples", "unwritable"] {
        for e in data[section].as_array().expect("a section") {
            let schema = e["schema"].as_str().expect("a schema").to_owned();
            let id = e["id"].as_str().expect("an id").to_owned();
            if let Some(shapes) = e.get("shapes").and_then(Value::as_array) {
                for s in shapes {
                    let digest = None;
                    out.push((
                        schema.clone(),
                        s["key"].as_str().expect("key").to_owned(),
                        s["canonical"].as_str().expect("canonical").to_owned(),
                        digest,
                        id.clone(),
                    ));
                }
            } else {
                out.push((
                    schema,
                    e["op"].as_str().expect("op").to_owned(),
                    e["canonical"].as_str().expect("canonical").to_owned(),
                    e["digest"].as_str().map(str::to_owned),
                    id,
                ));
            }
        }
    }
    out
}

#[test]
fn every_vector_schema_gives_the_text_and_the_digest_of_the_vectors() {
    let data: Value = serde_json::from_str(VECTORS).expect("vectors.json");
    let all = cases(&data);
    let mut schemas: BTreeMap<String, (Schema, Route)> = BTreeMap::new();
    let mut compared = BTreeSet::new();
    let mut wrong = Vec::new();
    for (source, key, canonical, digest, id) in &all {
        let (schema, _) = schemas
            .entry(source.clone())
            .or_insert_with(|| schema_of(source));
        if !compared.insert((source.clone(), key.clone())) {
            continue;
        }
        match wire_shape(schema, key) {
            Err(e) => wrong.push(format!("{id} {key}: {e}")),
            Ok(shape) => {
                if &shape.canonical != canonical {
                    wrong.push(format!(
                        "{id} {key}\n  vector: {canonical}\n  core:   {}",
                        shape.canonical
                    ));
                    continue;
                }
                // The digest that the codec computes from the same text.
                let from_codec = Shape::from_canonical(canonical)
                    .expect("a canonical text")
                    .digest();
                if shape.digest != from_codec {
                    wrong.push(format!("{id} {key}: digest differs from the codec's"));
                }
                if let Some(d) = digest
                    && &digest_hex(&shape.digest) != d
                {
                    wrong.push(format!("{id} {key}: digest differs from the vector's"));
                }
            }
        }
    }
    let bent: Vec<_> = schemas
        .iter()
        .filter_map(|(source, (_, route))| match route {
            Route::Bent(e) => Some((source, e)),
            Route::Parser => None,
        })
        .collect();
    for (source, error) in &bent {
        println!("PARSER REFUSES: {error}\n---\n{source}\n===");
    }
    println!(
        "{} schemas, {} of them built in code, {} shapes compared",
        schemas.len(),
        bent.len(),
        compared.len()
    );
    assert!(
        wrong.is_empty(),
        "{} shapes differ:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    assert_eq!(schemas.len(), 81, "the schemas of vectors.json");
    // What is left refuses `@share` or `@@share`, which are not accepted yet, or an
    // attribute that the parser does not know, or a form that it does not take.
    assert_eq!(
        bent.len(),
        15,
        "the parser accepted more or less over time; update the note, not the parser"
    );
    assert_eq!(
        compared.len(),
        89,
        "the shapes that vectors.json names, one for each schema and key"
    );
}
