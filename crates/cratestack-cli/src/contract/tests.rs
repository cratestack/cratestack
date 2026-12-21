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
    let out = shape_report(&schema(SCHEMA), None, false).unwrap().out;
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
    let text = shape_report(&schema(SCHEMA), Some("procedure.ping"), false)
        .unwrap()
        .out;
    assert!(
        text.starts_with(r#"{"key":"procedure.ping","kind":"unary""#),
        "{text}"
    );
    let doc: serde_json::Value =
        serde_json::from_str(&shape_report(&schema(SCHEMA), None, true).unwrap().out).unwrap();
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
        shape_report(&schema(SCHEMA), None, false).unwrap().out,
        shape_report(&schema(&edited), None, false).unwrap().out
    );
}

const COMPOSITE: &str = "transport rpc\n\nmodel Pair {\n  a Int\n  b Int\n  @@id([a, b])\n}\n\n\
    type Ping {\n  note String\n}\n\nprocedure ping(args: Ping): Ping\n";

#[test]
fn shape_of_one_op_as_json_has_its_key_digest_and_text() {
    let doc: serde_json::Value = serde_json::from_str(
        &shape_report(&schema(SCHEMA), Some("procedure.ping"), true)
            .unwrap()
            .out,
    )
    .unwrap();
    assert_eq!(doc["key"], "procedure.ping");
    assert_eq!(doc["digest"].as_str().unwrap().len(), 64);
    let text = shape_report(&schema(SCHEMA), Some("procedure.ping"), false)
        .unwrap()
        .out;
    assert_eq!(doc["shape"].as_str().unwrap(), text.trim_end());
}

#[test]
fn an_unknown_op_lists_the_known_ones_like_print_does() {
    let err = shape_report(&schema(SCHEMA), Some("procedure.nope"), true)
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("procedure.nope") && err.contains("procedure.ping"),
        "{err}"
    );
}

#[test]
fn an_op_that_was_asked_for_and_has_no_shape_is_an_error_and_a_listing_is_not() {
    let composite = schema(COMPOSITE);
    // The shape was asked for: exit 2 (an error), and the reason is named.
    for verb in ["list", "get", "create", "update", "delete"] {
        let err = shape_report(&composite, Some(&format!("model.Pair.{verb}")), false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("composite keys are not covered yet"), "{err}");
    }
    // A listing gives what it can, says why for the rest, and succeeds.
    let report = shape_report(&composite, None, false).unwrap();
    let out = &report.out;
    assert!(
        out.lines().filter(|l| l.starts_with("- ")).count() == 5,
        "{out}"
    );
    assert!(out.contains("procedure.ping"), "{out}");
    // The note is apart from the listing, so that a script can read the listing.
    assert!(!out.contains("note:"), "{out}");
    let note = report.note.expect("a note");
    assert!(
        note.starts_with("note: 5 ops above have no wire shape"),
        "{note}"
    );
    assert!(
        shape_report(&schema(SCHEMA), None, false)
            .unwrap()
            .note
            .is_none()
    );
    let doc: serde_json::Value =
        serde_json::from_str(&shape_report(&composite, None, true).unwrap().out).unwrap();
    assert!(doc["ops"]["model.Pair.get"]["error"].is_string());
    assert!(doc["ops"]["procedure.ping"]["digest"].is_string());
}
