//! Every operation of every committed `.cstack` that parses gives a shape text
//! that the codec reads back as it is, with the digest that core computed.
//!
//! This is the check that core writes only texts that the reader of the format
//! accepts: the rules of the text (the order of the fields, the numbers of the
//! structs, where an `apart` may stand) live in the codec, and the derivation lives
//! in core. A schema that is refused on purpose is skipped; so is a multi-file
//! schema that this walk cannot load from one file.

use std::path::{Path, PathBuf};
use std::process::Command;

use cratestack_codec_packed::Shape;
use cratestack_core::{WireShapeError, wire_shapes};

fn repository_root() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    root.join("crates/cratestack-macros/src")
        .is_dir()
        .then_some(root)
}

fn committed_schemas(root: &Path) -> Vec<PathBuf> {
    let listed = Command::new("git")
        .args(["ls-files", "-z", "--", "*.cstack"])
        .current_dir(root)
        .output()
        .ok()
        .filter(|o| o.status.success() && root.join(".git").exists());
    let Some(output) = listed else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = String::from_utf8(output.stdout)
        .expect("git prints UTF-8 paths")
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(|p| root.join(p))
        .collect();
    found.sort();
    found
}

#[test]
fn every_operation_of_every_committed_schema_has_a_shape_that_the_codec_reads() {
    let Some(root) = repository_root() else {
        return;
    };
    let (mut schemas, mut shapes, mut skipped) = (0usize, 0usize, 0usize);
    let mut broken: Vec<String> = Vec::new();
    let mut unsupported: Vec<String> = Vec::new();
    for path in committed_schemas(&root) {
        let source = std::fs::read_to_string(&path).expect("a readable schema");
        let name = path.display().to_string();
        let Ok(schema) = cratestack_parser::parse_schema_named(&name, &source) else {
            skipped += 1;
            continue;
        };
        schemas += 1;
        for (key, made) in wire_shapes(&schema) {
            let shape = match made {
                Ok(shape) => shape,
                Err(e @ WireShapeError::NoSingleId { .. }) => {
                    unsupported.push(format!("{name} {key}: {e}"));
                    continue;
                }
                Err(e) => {
                    broken.push(format!("{name} {key}: {e}"));
                    continue;
                }
            };
            shapes += 1;
            match Shape::from_canonical(&shape.canonical) {
                Ok(read)
                    if read.canonical() == shape.canonical && read.digest() == shape.digest => {}
                Ok(_) => broken.push(format!(
                    "{name} {}: the codec changes the text or the digest",
                    shape.key
                )),
                Err(e) => broken.push(format!(
                    "{name} {}: the codec refuses it: {e}\n  {}",
                    shape.key, shape.canonical
                )),
            }
        }
    }
    println!(
        "{schemas} schemas, {shapes} shapes, {skipped} files that the parser refuses or that need an import"
    );
    for u in &unsupported {
        println!("not covered yet: {u}");
    }
    assert!(
        broken.is_empty(),
        "{} shapes are not read back:\n{}",
        broken.len(),
        broken.join("\n")
    );
    assert!(
        shapes > 100,
        "{shapes} shapes: is the walk finding the schemas?"
    );
}
