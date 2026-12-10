//! cratestack#1448: a list-valued scalar is a `NOT NULL` Postgres array.

use super::super::emit;
use super::{schema, with_models};
use crate::diff::diff;

const ELEMENTS: [(&str, &str); 8] = [
    ("String", "TEXT"),
    ("Cuid", "TEXT"),
    ("Int", "BIGINT"),
    ("BigInt", "BIGINT"),
    ("Float", "DOUBLE PRECISION"),
    ("Boolean", "BOOLEAN"),
    ("Uuid", "UUID"),
    ("DateTime", "TIMESTAMPTZ"),
];

#[test]
fn create_table_emits_a_not_null_array_per_element_type() {
    for (ty, sql) in ELEMENTS {
        let next = schema(&with_models(&format!(
            "model Bag {{\n  id Int @id\n  items {ty}[]\n}}\n"
        )));
        let up = emit(&diff(&schema(&with_models("")), &next).expect("diff")).up;
        let want = format!("items {sql}[] NOT NULL");
        assert!(up.contains(&want), "`{ty}[]`: missing `{want}` in:\n{up}");
    }
}

#[test]
fn adding_and_dropping_an_array_column_round_trips() {
    let prev = schema(&with_models("model Bag {\n  id Int @id\n}\n"));
    let next = schema(&with_models(
        "model Bag {\n  id Int @id\n  items Uuid[]\n}\n",
    ));
    let migration = emit(&diff(&prev, &next).expect("diff"));
    assert!(
        migration.up.contains("ADD COLUMN items UUID[] NOT NULL"),
        "{}",
        migration.up
    );
    assert!(
        migration.down.contains("DROP COLUMN items"),
        "{}",
        migration.down
    );
}

#[test]
fn an_array_column_without_changes_has_no_drift() {
    let source = with_models("model Bag {\n  id Int @id\n  items Int[]\n}\n");
    let ops = diff(&schema(&source), &schema(&source)).expect("diff");
    assert!(emit(&ops).up.trim().is_empty() || emit(&ops).up.contains("-- no changes"));
}
