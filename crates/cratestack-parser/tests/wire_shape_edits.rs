//! What moves the wire-shape digest and what leaves it alone: an edit that no byte
//! of a body shows (a permission, a limit, an index, a comment, the order of the
//! file, the name of a type) leaves it, and an edit that changes how a body is read
//! (a renamed field, a changed type, a field added or removed) moves the operations
//! that read it. A policy edit must never end the apps that are installed.

use std::collections::{BTreeMap, BTreeSet};

use cratestack_core::{digest_hex, wire_shapes};

mod common;
use common::{BASE, edit, ops_of};

fn digests(source: &str) -> BTreeMap<String, String> {
    let schema = cratestack_parser::parse_schema(source).expect("schema parses");
    wire_shapes(&schema)
        .into_iter()
        .map(|made| {
            let shape = made.expect("a shape");
            (shape.key, digest_hex(&shape.digest))
        })
        .collect()
}

fn assert_unchanged(source: &str) {
    assert_eq!(digests(source), digests(BASE));
}

/// The keys that are in both and whose digest differs.
fn moved(source: &str) -> BTreeSet<String> {
    let (before, after) = (digests(BASE), digests(source));
    before
        .iter()
        .filter(|(key, digest)| after.get(*key).is_some_and(|d| d != *digest))
        .map(|(key, _)| key.clone())
        .collect()
}

#[test]
fn a_permission_leaves_every_digest_alone() {
    assert_unchanged(&edit(
        r#"@@allow("read", auth() != null)"#,
        "@@allow(\"read\", auth().id == 1)\n  @@deny(\"update\", true)",
    ));
    assert_unchanged(&edit(
        "  @allow(auth() != null)\n",
        "  @allow(auth().id == 2)\n  @deny(auth().id == 0)\n",
    ));
}

#[test]
fn a_limit_an_index_and_a_marker_leave_every_digest_alone() {
    assert_unchanged(&edit(
        "@length(min: 1, max: 40)",
        "@length(min: 2, max: 400)",
    ));
    assert_unchanged(&edit(
        r#"@@allow("read", auth() != null)"#,
        "@@allow(\"read\", auth() != null)\n  @@index([name])\n  @@audit\n  @@soft_delete",
    ));
    assert_unchanged(&edit(
        "  @allow(auth() != null)\n",
        "  @allow(auth() != null)\n  @no_idempotency\n",
    ));
}

#[test]
fn a_comment_the_order_of_the_file_and_the_name_of_a_type_leave_every_digest_alone() {
    let reordered = format!(
        "// a comment\n{}\n// another\n",
        edit(
            "  id     Int    @id\n  name   String @length(min: 1, max: 40)\n",
            "  name   String @length(min: 1, max: 40)\n  id     Int    @id\n"
        )
    );
    assert_unchanged(&reordered);
    // A type and an enum are named in no shape.
    let renamed = edit("type PingReply {", "type Pong {").replace("): PingReply", "): Pong");
    assert_unchanged(&renamed);
    assert_unchanged(
        &edit("enum Status {", "enum State {").replace("status Status", "status State"),
    );
}

#[test]
fn a_renamed_field_moves_the_operations_that_read_it_and_no_other() {
    let account = ops_of(&["Account"]);
    let moved = moved(&edit("  name   String @length", "  title  String @length"));
    assert!(account.is_subset(&moved), "{moved:?}");
    assert!(
        moved
            .iter()
            .all(|k| !k.contains("Note") && k != "procedure.ping"),
        "{moved:?}"
    );
}

#[test]
fn a_renamed_argument_a_changed_type_and_a_field_added_or_removed_each_move_a_digest() {
    let ping = |m: &BTreeSet<String>| m.contains("procedure.ping");
    assert!(ping(&moved(&edit(
        "procedure ping(args: PingArgs)",
        "procedure ping(input: PingArgs)"
    ))));
    assert!(ping(&moved(&edit(
        "  message String\n",
        "  message Uuid\n"
    ))));
    assert!(ping(&moved(&edit(
        "  message String\n",
        "  message String\n  extra Int\n"
    ))));
    assert!(ping(&moved(&edit(
        "  message String\n",
        "  message String\n  extra Int?\n"
    ))));
    assert!(ping(&moved(&edit(
        "  echo String\n",
        "  echo String\n  more Int?\n"
    ))));
    assert!(
        moved(&edit("  body String\n", "  body String\n  extra Int\n"))
            .contains("model.Note.create")
    );
    assert!(moved(&edit("  body String\n", "")).contains("model.Note.get"));
}

#[test]
fn another_operation_leaves_the_digests_of_the_others_alone() {
    let source = format!("{BASE}\nprocedure pong(args: PingArgs): PingReply\n");
    let (before, after) = (digests(BASE), digests(&source));
    assert!(after.contains_key("procedure.pong"));
    assert!(before.iter().all(|(k, d)| after.get(k) == Some(d)));
}

#[test]
fn a_field_that_only_the_server_knows_leaves_the_digest_alone() {
    // `@server_only` is on no wire, so a field that gains it is gone from the shape:
    // that moves the operations that held it, and adding one that was never there moves none.
    let added = format!("{BASE}\n").replace(
        "  body String\n",
        "  body String\n  secret String @server_only\n",
    );
    assert!(moved(&added).is_empty(), "{:?}", moved(&added));
}
