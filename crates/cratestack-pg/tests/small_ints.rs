//! cratestack#1448: `Int @db.SmallInt` / `Int @db.Integer` bind a model to an
//! existing `smallint` / `integer` column, against a real Postgres. The table
//! is written by hand, as a table that already exists would be: the model
//! binds to it without a schema change. Boundary values round-trip, a filter
//! compares against the narrow column, and `@range` and `@default` hold.
//!
//! Run with `CRATESTACK_REQUIRE_DB=1`: a skipped PG binary prints `ok` in `0.00s`.

use cratestack::sqlx::{self, Row};
use cratestack::{CratestackContext, Value, include_server_schema};

include_server_schema!("tests/fixtures/small_ints.cstack", db = Postgres);

mod bigint_support;
mod support;

use bigint_support::{emitted_up, reset};
use cratestack_schema::{CreateSiRowInput, UpdateSiRowInput, si_row};
use support::pg;

const SCHEMA: &str = include_str!("fixtures/small_ints.cstack");

fn ctx() -> CratestackContext {
    CratestackContext::authenticated([("id".to_owned(), Value::Int(1))])
}

fn input(id: i64, kind: i16, seq: i32) -> CreateSiRowInput {
    CreateSiRowInput {
        id,
        kind,
        seq,
        note: None,
        big: i64::MAX,
        label: format!("row{id}"),
    }
}

#[test]
fn the_emitted_ddl_declares_the_narrow_columns() {
    let up = emitted_up(SCHEMA);
    for clause in [
        "kind SMALLINT NOT NULL",
        "seq INTEGER NOT NULL",
        "note SMALLINT",
        "capped SMALLINT NOT NULL DEFAULT 7",
        "big BIGINT NOT NULL",
    ] {
        assert!(up.contains(clause), "missing `{clause}` in:\n{up}");
    }
}

#[tokio::test]
async fn the_model_binds_to_existing_narrow_columns_and_round_trips_the_bounds() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    // A table that already exists, with the types the model must bind to.
    sqlx::query("DROP TABLE IF EXISTS si_rows CASCADE")
        .execute(&test_pg.pool)
        .await
        .expect("drop");
    sqlx::query(
        "CREATE TABLE si_rows (id BIGINT PRIMARY KEY, kind SMALLINT NOT NULL, \
         seq INTEGER NOT NULL, note SMALLINT, capped SMALLINT NOT NULL DEFAULT 7, \
         big BIGINT NOT NULL, label TEXT NOT NULL)",
    )
    .execute(&test_pg.pool)
    .await
    .expect("create the existing table");
    let db = cratestack_schema::Cratestack::builder(test_pg.pool.clone()).build();
    let ctx = ctx();

    for (id, kind, seq) in [
        (1, i16::MIN, i32::MIN),
        (2, i16::MAX, i32::MAX),
        (3, 0, 0),
        (4, -1, 1),
    ] {
        let created = db
            .si_row()
            .create(input(id, kind, seq))
            .run(&ctx)
            .await
            .expect("create");
        assert_eq!((created.kind, created.seq), (kind, seq), "create echoes");
        let fetched = db
            .si_row()
            .find_unique(id)
            .run(&ctx)
            .await
            .expect("find")
            .expect("row");
        assert_eq!((fetched.kind, fetched.seq), (kind, seq), "read back");
        assert_eq!(fetched.big, i64::MAX, "a plain Int stays 64-bit");
        assert_eq!(fetched.note, None);
    }

    // The database stored the narrow types, not widened copies.
    let row = sqlx::query(
        "SELECT pg_typeof(kind)::text AS kind_ty, pg_typeof(seq)::text AS seq_ty FROM si_rows \
         WHERE id = 1",
    )
    .fetch_one(&test_pg.pool)
    .await
    .expect("typeof");
    assert_eq!(row.get::<String, _>("kind_ty"), "smallint");
    assert_eq!(row.get::<String, _>("seq_ty"), "integer");
    let raw: (i16, i32) = sqlx::query_as("SELECT kind, seq FROM si_rows WHERE id = 2")
        .fetch_one(&test_pg.pool)
        .await
        .expect("raw");
    assert_eq!(raw, (i16::MAX, i32::MAX));

    // The column default fills an omitted `capped`; an explicit one is kept.
    let default = db.si_row().find_unique(3).run(&ctx).await.unwrap().unwrap();
    assert_eq!(default.capped, 7, "the DEFAULT 7 applied");
}

#[tokio::test]
async fn updates_filters_and_an_optional_narrow_column_work() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    reset(&test_pg.pool, SCHEMA, "si_rows").await;
    let db = cratestack_schema::Cratestack::builder(test_pg.pool.clone()).build();
    let ctx = ctx();
    for (id, kind, seq) in [(1, -5_i16, 10_i32), (2, 5, 20), (3, 32_000, 2_000_000_000)] {
        db.si_row()
            .create(input(id, kind, seq))
            .run(&ctx)
            .await
            .expect("create");
    }

    let updated = db
        .si_row()
        .update(1)
        .set(UpdateSiRowInput {
            kind: Some(i16::MAX),
            seq: Some(i32::MIN),
            note: Some(Some(i16::MIN)),
            ..Default::default()
        })
        .run(&ctx)
        .await
        .expect("update");
    assert_eq!(
        (updated.kind, updated.seq, updated.note),
        (i16::MAX, i32::MIN, Some(i16::MIN))
    );
    let cleared = db
        .si_row()
        .update(1)
        .set(UpdateSiRowInput {
            note: Some(None),
            ..Default::default()
        })
        .run(&ctx)
        .await
        .expect("clear");
    assert_eq!(
        cleared.note, None,
        "an optional narrow column goes back to NULL"
    );

    let ids = |rows: Vec<cratestack_schema::SiRow>| rows.iter().map(|r| r.id).collect::<Vec<_>>();
    let found = db
        .si_row()
        .find_many()
        .where_(si_row::kind().gt(0_i16))
        .order_by(si_row::id().asc())
        .run(&ctx)
        .await
        .expect("gt");
    assert_eq!(ids(found), [1, 2, 3], "row 1 now holds i16::MAX");
    let found = db
        .si_row()
        .find_many()
        .where_(si_row::seq().lt(15_i32))
        .run(&ctx)
        .await
        .expect("lt");
    assert_eq!(ids(found), [1], "row 1 holds i32::MIN");
    let found = db
        .si_row()
        .find_many()
        .where_(si_row::kind().eq(5_i16))
        .run(&ctx)
        .await
        .expect("eq");
    assert_eq!(ids(found), [2]);
    let found = db
        .si_row()
        .find_many()
        .where_(si_row::seq().any_of([20_i32, 2_000_000_000]))
        .order_by(si_row::id().asc())
        .run(&ctx)
        .await
        .expect("any_of");
    assert_eq!(ids(found), [2, 3]);
    let found = db
        .si_row()
        .find_many()
        .where_(si_row::kind().in_([5_i16, 32_000]))
        .order_by(si_row::id().asc())
        .run(&ctx)
        .await
        .expect("in");
    assert_eq!(ids(found), [2, 3]);
}

#[tokio::test]
async fn a_range_violation_is_refused_before_the_database() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    reset(&test_pg.pool, SCHEMA, "si_rows").await;
    let db = cratestack_schema::Cratestack::builder(test_pg.pool.clone()).build();
    let ctx = ctx();
    db.si_row()
        .create(input(1, 1, 1))
        .run(&ctx)
        .await
        .expect("create");
    let patch = |capped: i16| UpdateSiRowInput {
        capped: Some(capped),
        ..Default::default()
    };
    for bad in [101, -1, i16::MAX, i16::MIN] {
        let refused = db.si_row().update(1).set(patch(bad)).run(&ctx).await;
        assert!(
            matches!(refused, Err(cratestack::CratestackError::Validation(_))),
            "{bad}: {refused:?}"
        );
    }
    let ok = db.si_row().update(1).set(patch(100)).run(&ctx).await;
    assert_eq!(ok.expect("100 is in range").capped, 100);
}
