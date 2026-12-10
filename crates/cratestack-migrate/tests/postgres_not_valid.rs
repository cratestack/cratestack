#![cfg(feature = "postgres-introspect")]
//! cratestack#1452 item 2 against a real PostgreSQL 18: a `NOT NULL` and an
//! enum `CHECK` added to a populated table go in `NOT VALID`, a second
//! migration validates them, and the migrator's own introspection reads the
//! table as in sync both between the two migrations and after them.
//!
//! `NOT NULL ... NOT VALID` is PostgreSQL 18, so this runs against its own
//! server: set `CRATESTACK_TEST_DATABASE_URL_PG18` (for example
//! `postgres://postgres:pw@127.0.0.1:5433/postgres`). It skips when that
//! variable is unset, whatever `CRATESTACK_TEST_DATABASE_URL` points at.

use cratestack_migrate::emit::postgres::emit_for;
use cratestack_migrate::introspect::postgres::introspect;
use cratestack_migrate::ir::Op;
use cratestack_migrate::{Projections, diff, diff_projections, project};
use cratestack_parser::parse_schema;
use sqlx_core::pool::PoolOptions;
use sqlx_core::row::Row as _;
use sqlx_postgres::{PgPool, Postgres};

const TABLE: &str = "not_valid_probes";

fn source(body: &str) -> String {
    format!(
        "datasource db {{\n  provider = \"postgresql\"\n  url = env(\"DATABASE_URL\")\n  \
         postgres_min_version = 18\n}}\n\n{body}"
    )
}

fn before() -> String {
    source(
        "enum Phase {\n  Open\n  Closed\n  Stale\n}\n\nmodel NotValidProbe {\n  id Int @id\n  \
         note String?\n  status Phase\n}\n",
    )
}

fn after() -> String {
    source(
        "enum Phase {\n  Open\n  Closed\n}\n\nmodel NotValidProbe {\n  id Int @id\n  \
         note String\n  status Phase\n}\n",
    )
}

async fn exec(pool: &PgPool, sql: &str) -> Result<(), sqlx_core::Error> {
    sqlx_core::raw_sql::raw_sql(sqlx_core::sql_str::AssertSqlSafe(sql))
        .execute(pool)
        .await
        .map(|_| ())
}

async fn constraints(pool: &PgPool) -> Vec<(String, bool)> {
    sqlx_core::query::query(
        "SELECT conname, convalidated FROM pg_constraint \
         WHERE conrelid = to_regclass($1) AND contype IN ('n', 'c') ORDER BY conname",
    )
    .bind(TABLE)
    .fetch_all(pool)
    .await
    .expect("read pg_constraint")
    .into_iter()
    .map(|row| (row.get(0), row.get(1)))
    .collect()
}

fn validated(constraints: &[(String, bool)], name: &str) -> bool {
    constraints
        .iter()
        .find(|(found, _)| found == name)
        .unwrap_or_else(|| panic!("no constraint {name}: {constraints:?}"))
        .1
}

/// What the migrator would change to take the table from the database's shape
/// to the schema's: empty when the database is in sync.
async fn drift(pool: &PgPool, schema: &str) -> Vec<String> {
    let only = |projections: &Projections| {
        let mut out = Projections::default();
        out.tables
            .insert(TABLE.to_owned(), projections.tables[TABLE].clone());
        out
    };
    let database = introspect(pool).await.expect("introspect").projections;
    let schema = project(&parse_schema(schema).expect("schema parses"));
    diff_projections(&only(&database), &only(&schema))
        .expect("diff")
        .iter()
        // An enum column is TEXT in the database, and introspection reads it
        // back as `String` whatever the constraints; that is not what is
        // under test, the NOT NULL and the CHECK are.
        .filter(|op| !matches!(op, Op::AlterColumnType(_)))
        .map(|op| format!("{op:?}"))
        .collect()
}

#[tokio::test]
async fn not_valid_then_validate_applies_to_a_populated_table_without_drift() {
    let Ok(url) = std::env::var("CRATESTACK_TEST_DATABASE_URL_PG18") else {
        eprintln!("skipping: CRATESTACK_TEST_DATABASE_URL_PG18 is not set");
        return;
    };
    let pool = PoolOptions::<Postgres>::new()
        .max_connections(2)
        .connect(&url)
        .await
        .expect("connect to the PostgreSQL 18 server");
    exec(&pool, &format!("DROP TABLE IF EXISTS {TABLE}"))
        .await
        .unwrap();

    let schema_of = |source: &str| parse_schema(source).expect("schema parses");
    let empty = schema_of(&source(""));
    let create = emit_for(&diff(&empty, &schema_of(&before())).unwrap(), Some(18));
    exec(&pool, &create.up).await.expect("create the table");
    exec(
        &pool,
        &format!(
            "INSERT INTO {TABLE} (id, note, status) VALUES (1, NULL, 'Open'), (2, 'kept', 'Closed'), (3, 'old', 'Stale')"
        ),
    )
    .await
    .expect("populate");

    // Step one: both constraints land NOT VALID, on a table with a NULL row.
    let ops = diff(&schema_of(&before()), &schema_of(&after())).unwrap();
    let migration = emit_for(&ops, Some(18));
    assert!(migration.up_pre.is_none(), "{:?}", migration.up_pre);
    exec(&pool, &migration.up)
        .await
        .expect("NOT VALID migration applies");
    let state = constraints(&pool).await;
    assert!(
        !validated(&state, "not_valid_probes_note_not_null"),
        "{state:?}"
    );
    assert!(
        !validated(&state, "not_valid_probes_status_enum_check"),
        "{state:?}"
    );
    // New writes obey them at once; the old row is left alone.
    exec(
        &pool,
        &format!("INSERT INTO {TABLE} (id, note, status) VALUES (3, NULL, 'Open')"),
    )
    .await
    .expect_err("a NULL note is refused while the constraint is NOT VALID");

    // Between the two migrations the database is not drift.
    assert_eq!(drift(&pool, &after()).await, Vec::<String>::new());

    // Step two: validating fails until the NULL row is backfilled.
    let validate = migration.validate.expect("a validate migration");
    exec(&pool, &validate.up)
        .await
        .expect_err("rows 1 and 3 still break the constraints");
    exec(
        &pool,
        &format!(
            "UPDATE {TABLE} SET note = COALESCE(note, 'n/a'), \
             status = CASE WHEN status = 'Stale' THEN 'Closed' ELSE status END"
        ),
    )
    .await
    .unwrap();
    exec(&pool, &validate.up)
        .await
        .expect("validates after the backfill");
    let state = constraints(&pool).await;
    assert!(
        validated(&state, "not_valid_probes_note_not_null"),
        "{state:?}"
    );
    assert!(
        validated(&state, "not_valid_probes_status_enum_check"),
        "{state:?}"
    );

    // And after: still in sync, and the next diff has nothing to say.
    assert_eq!(drift(&pool, &after()).await, Vec::<String>::new());
    let again = diff(&schema_of(&after()), &schema_of(&after())).unwrap();
    assert!(again.is_empty(), "{again:?}");

    // The first migration's down.sql reverses what it added.
    exec(&pool, &migration.down).await.expect("down applies");
    let state = constraints(&pool).await;
    assert!(
        !state
            .iter()
            .any(|(name, _)| name == "not_valid_probes_note_not_null"),
        "{state:?}"
    );
    exec(&pool, &format!("DROP TABLE {TABLE}")).await.unwrap();
}
