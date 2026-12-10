//! Array filters (`FieldRef::any_of`, `has`) are Postgres-only
//! (cratestack#1448). The parser refuses list columns on SQLite, but
//! `any_of` on a scalar column still reaches the embedded delegates through
//! `where_`: it must fail as an error, never panic.

use cratestack_rusqlite::{FromRusqliteRow, ModelDelegate, RusqliteRuntime};
use cratestack_sql::{FieldRef, ModelColumn, ModelDescriptor};
use rusqlite::Row;

#[derive(Debug, Clone, PartialEq)]
struct Item {
    id: i64,
}

impl FromRusqliteRow for Item {
    fn from_rusqlite_row(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self { id: row.get("id")? })
    }
}

static COLUMNS: &[ModelColumn] = &[ModelColumn {
    rust_name: "id",
    sql_name: "id",
}];

static ITEM_DESCRIPTOR: ModelDescriptor<Item, i64> = ModelDescriptor::new(
    "Item",
    "items",
    COLUMNS,
    "id",
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    None,
    false,
    &[],
    &[],
    None,
    None,
    &[],
);

#[test]
fn any_of_is_an_error_on_sqlite_not_a_panic() {
    let runtime = RusqliteRuntime::open_in_memory().expect("open in-memory sqlite");
    runtime
        .with_connection(|conn| {
            conn.execute_batch("CREATE TABLE items (id INTEGER PRIMARY KEY)")
                .expect("apply DDL");
            Ok(())
        })
        .unwrap();
    let delegate = ModelDelegate::new(&runtime, &ITEM_DESCRIPTOR);
    let id = FieldRef::<Item, i64>::new("id");
    let outcome = delegate.find_many().where_(id.any_of(vec![1i64, 2])).run();
    let error = outcome.expect_err("an array bind is refused on SQLite");
    assert!(
        format!("{error:?}").contains("array fields are not supported"),
        "{error:?}"
    );
}
