//! cratestack#1448 for the SQLite emitter: a stored generated column is
//! written, and what SQLite cannot do is said in a comment.

use super::super::emit;
use super::{schema, with_models};
use crate::diff::diff;

fn migrate(from: &str, to: &str) -> String {
    emit(&diff(&schema(&with_models(from)), &schema(&with_models(to))).unwrap()).up
}

#[test]
fn create_table_writes_the_stored_clause_and_notes_the_missing_identity() {
    let sql = migrate(
        "",
        "model Job {\n  id Int @id @identity\n  a Int\n  t Int @generated(\"a + 1\")\n}\n",
    );
    assert!(
        sql.contains("t BLOB NOT NULL GENERATED ALWAYS AS (a + 1) STORED"),
        "{sql}"
    );
    assert!(sql.contains("SQLite has no identity column"), "{sql}");
    assert!(!sql.contains("IDENTITY"), "{sql}");
}

#[test]
fn adding_a_stored_column_says_sqlite_refuses_it() {
    let sql = migrate(
        "model Job {\n  id Int @id\n  a Int\n}\n",
        "model Job {\n  id Int @id\n  a Int\n  t Int @generated(\"a + 1\")\n}\n",
    );
    assert!(
        sql.contains("refuses to add a STORED generated column"),
        "{sql}"
    );
}
