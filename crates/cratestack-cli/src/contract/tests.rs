use super::reports::{digest_report, print_report, shape_report};
use cratestack_core::Schema;

const SCHEMA: &str = "transport rpc\n\nmodel Widget {\n  id Int @id\n}\n\n\
    type Ping {\n  note String\n}\n\nprocedure ping(args: Ping): Ping\n";

fn schema(source: &str) -> Schema {
    cratestack_parser::parse_schema(source).expect("schema parses")
}

#[test]
fn digest_lists_every_op_and_the_client_contract() {
    let out = digest_report(&schema(SCHEMA), false).unwrap();
    assert!(out.starts_with("client contract  "));
    for key in ["model.Widget.list", "model.Widget.delete", "procedure.ping"] {
        assert!(out.contains(key), "{out}");
    }
    assert_eq!(out.lines().count(), 1 + 6);
}

#[test]
fn json_digest_is_a_stable_document() {
    let out = digest_report(&schema(SCHEMA), true).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(doc["client_contract"].as_str().unwrap().len(), 64);
    assert_eq!(doc["ops"]["procedure.ping"].as_str().unwrap().len(), 64);
    assert_eq!(digest_report(&schema(SCHEMA), true).unwrap(), out);
}

#[test]
fn a_policy_edit_leaves_the_printed_digests_alone() {
    let edited = SCHEMA.replace(
        "model Widget {\n  id Int @id\n",
        "model Widget {\n  id Int @id\n\n  @@allow(\"read\", true)\n",
    );
    assert_eq!(
        digest_report(&schema(SCHEMA), false).unwrap(),
        digest_report(&schema(&edited), false).unwrap()
    );
}

#[test]
fn print_shows_the_canonical_json_and_names_the_ops_on_a_miss() {
    let json = print_report(&schema(SCHEMA), "procedure.ping").unwrap();
    assert!(json.contains(r#""key":"procedure.ping""#));
    let err = print_report(&schema(SCHEMA), "procedure.nope")
        .unwrap_err()
        .to_string();
    assert!(err.contains("procedure.ping"), "{err}");
}

#[test]
fn shape_lists_every_op_with_its_shape_digest() {
    let out = shape_report(&schema(SCHEMA), None, false).unwrap();
    assert_eq!(out.lines().count(), 6);
    for key in ["model.Widget.list", "model.Widget.delete", "procedure.ping"] {
        assert!(out.contains(key), "{out}");
    }
    // The shape digest is another number than the op contract's.
    assert_ne!(out, digest_report(&schema(SCHEMA), false).unwrap());
    let line = out.lines().find(|l| l.ends_with("procedure.ping")).unwrap();
    assert_eq!(line.split("  ").next().unwrap().len(), 64);
}

#[test]
fn shape_shows_the_canonical_text_of_one_op_and_a_json_document_of_all() {
    let text = shape_report(&schema(SCHEMA), Some("procedure.ping"), false).unwrap();
    assert!(
        text.starts_with(r#"{"key":"procedure.ping","kind":"unary""#),
        "{text}"
    );
    let doc: serde_json::Value =
        serde_json::from_str(&shape_report(&schema(SCHEMA), None, true).unwrap()).unwrap();
    assert_eq!(
        doc["ops"]["procedure.ping"]["shape"].as_str().unwrap(),
        text.trim_end()
    );
    assert_eq!(
        doc["ops"]["procedure.ping"]["digest"]
            .as_str()
            .unwrap()
            .len(),
        64
    );
    let err = shape_report(&schema(SCHEMA), Some("procedure.nope"), false).unwrap_err();
    assert!(err.to_string().contains("procedure.nope"), "{err}");
}

#[test]
fn a_policy_edit_leaves_the_printed_shape_digests_alone() {
    let edited = SCHEMA.replace(
        "model Widget {\n  id Int @id\n",
        "model Widget {\n  id Int @id\n\n  @@allow(\"read\", true)\n",
    );
    assert_eq!(
        shape_report(&schema(SCHEMA), None, false).unwrap(),
        shape_report(&schema(&edited), None, false).unwrap()
    );
}
