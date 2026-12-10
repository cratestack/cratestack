//! cratestack#1448 / #1450: list-valued scalar fields as Postgres array
//! columns, against a real Postgres. The table comes from the migration
//! emitter. Every element type round-trips, an empty list stays an empty
//! list (never `NULL`), and the `has` / `any_of` filters and the array
//! `set_expr` forms run.
//!
//! Run with `CRATESTACK_REQUIRE_DB=1`: a skipped PG binary prints `ok` in `0.00s`.

use cratestack::sqlx::{self, Row};
use cratestack::{BigInt, CratestackContext, DateTime, Value, ValueExpr, include_server_schema};

include_server_schema!("tests/fixtures/array_columns.cstack", db = Postgres);

mod bigint_support;
mod support;

use bigint_support::{emitted_up, reset};
use cratestack_schema::{CreateArRowInput, UpdateArRowInput, ar_row};
use support::pg;

const SCHEMA: &str = include_str!("fixtures/array_columns.cstack");

fn ctx() -> CratestackContext {
    CratestackContext::authenticated([("id".to_owned(), Value::Int(1))])
}

fn uuid(n: u128) -> cratestack::uuid::Uuid {
    cratestack::uuid::Uuid::from_u128(n)
}

fn stamp(s: &str) -> DateTime {
    DateTime::parse_rfc3339(s).expect("rfc3339")
}

fn full(id: i64) -> CreateArRowInput {
    CreateArRowInput {
        id,
        tags: vec!["a".into(), "b,c".into(), "with \"quote\"".into(), "".into()],
        counts: vec![1, -2, i64::MAX],
        bigs: vec![BigInt::new(i64::MIN), BigInt::new(9_007_199_254_740_993)],
        refs: vec![uuid(1), uuid(2)],
        flags: vec![true, false],
        ratios: vec![0.5, -1.25],
        stamps: vec![stamp("2026-01-02T03:04:05Z")],
        ext: uuid(id as u128 + 100),
        seq: BigInt::new(id * 1000),
        label: format!("row{id}"),
    }
}

fn empty(id: i64) -> CreateArRowInput {
    CreateArRowInput {
        id,
        tags: vec![],
        counts: vec![],
        bigs: vec![],
        refs: vec![],
        flags: vec![],
        ratios: vec![],
        stamps: vec![],
        ext: uuid(id as u128 + 100),
        seq: BigInt::new(id * 1000),
        label: format!("row{id}"),
    }
}

#[test]
fn the_emitted_ddl_declares_not_null_array_columns() {
    let up = emitted_up(SCHEMA);
    for clause in [
        "tags TEXT[] NOT NULL",
        "counts BIGINT[] NOT NULL",
        "bigs BIGINT[] NOT NULL",
        "refs UUID[] NOT NULL",
        "flags BOOLEAN[] NOT NULL",
        "ratios DOUBLE PRECISION[] NOT NULL",
        "stamps TIMESTAMPTZ[] NOT NULL",
    ] {
        assert!(up.contains(clause), "missing `{clause}` in:\n{up}");
    }
}

#[tokio::test]
async fn every_element_type_round_trips_and_an_empty_list_is_not_null() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    reset(&test_pg.pool, SCHEMA, "ar_rows").await;
    let db = cratestack_schema::Cratestack::builder(test_pg.pool.clone()).build();
    let ctx = ctx();

    let created = db.ar_row().create(full(1)).run(&ctx).await.expect("create");
    let fetched = db
        .ar_row()
        .find_unique(1)
        .run(&ctx)
        .await
        .expect("find")
        .expect("row");
    for row in [&created, &fetched] {
        assert_eq!(row.tags, ["a", "b,c", "with \"quote\"", ""]);
        assert_eq!(row.counts, [1, -2, i64::MAX]);
        assert_eq!(
            row.bigs,
            [BigInt::new(i64::MIN), BigInt::new(9_007_199_254_740_993)]
        );
        assert_eq!(row.refs, [uuid(1), uuid(2)]);
        assert_eq!(row.flags, [true, false]);
        assert_eq!(row.ratios, [0.5, -1.25]);
        assert_eq!(row.stamps, [stamp("2026-01-02T03:04:05Z")]);
    }

    // An empty list is stored as `{}`, not NULL, and reads back empty.
    let e = db.ar_row().create(empty(2)).run(&ctx).await.expect("empty");
    assert!(e.tags.is_empty() && e.refs.is_empty() && e.stamps.is_empty());
    let (is_null, len): (bool, i32) =
        sqlx::query_as("SELECT tags IS NULL, cardinality(tags) FROM ar_rows WHERE id = 2")
            .fetch_one(&test_pg.pool)
            .await
            .unwrap();
    assert_eq!((is_null, len), (false, 0), "empty is `{{}}`, never NULL");

    // The column is NOT NULL: a NULL list has no representation.
    let null = sqlx::query(
        "INSERT INTO ar_rows (id, tags, counts, bigs, refs, flags, ratios, stamps, label) \
         VALUES (3, NULL, '{}', '{}', '{}', '{}', '{}', '{}', 'x')",
    )
    .execute(&test_pg.pool)
    .await;
    assert!(null.is_err(), "a list column refuses NULL");

    // Patch: a given list replaces the column; an absent one leaves it.
    let updated = db
        .ar_row()
        .update(1)
        .set(UpdateArRowInput {
            tags: Some(vec!["z".into()]),
            counts: Some(vec![]),
            ..Default::default()
        })
        .run(&ctx)
        .await
        .expect("update");
    assert_eq!(updated.tags, ["z"]);
    assert!(updated.counts.is_empty(), "set to an empty list");
    assert_eq!(updated.refs, [uuid(1), uuid(2)], "untouched");
}

#[tokio::test]
async fn has_any_of_and_in_filter_array_and_scalar_columns() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    reset(&test_pg.pool, SCHEMA, "ar_rows").await;
    let db = cratestack_schema::Cratestack::builder(test_pg.pool.clone()).build();
    let ctx = ctx();
    for id in 1..=3 {
        let mut input = empty(id);
        input.tags = vec![format!("t{id}"), "common".into()];
        input.refs = vec![uuid(id as u128)];
        input.counts = vec![id * 10];
        input.bigs = vec![BigInt::new(id * 100)];
        db.ar_row().create(input).run(&ctx).await.expect("create");
    }
    db.ar_row()
        .create(empty(4))
        .run(&ctx)
        .await
        .expect("empty row");
    let ids = |rows: Vec<cratestack_schema::ArRow>| rows.iter().map(|r| r.id).collect::<Vec<_>>();

    // `$1 = ANY(col)`: an array column has an element.
    let q = db.ar_row().find_many().where_(ar_row::tags().has("t2"));
    assert!(q.clone().preview_sql().contains("$1 = ANY(tags)"));
    assert_eq!(ids(q.run(&ctx).await.unwrap()), [2]);
    let common = db.ar_row().find_many().where_(ar_row::tags().has("common"));
    assert_eq!(
        ids(common.run(&ctx).await.unwrap()),
        [1, 2, 3],
        "the empty row has none"
    );
    for (filter, want) in [
        (ar_row::refs().has(uuid(3)), vec![3]),
        (ar_row::counts().has(20_i64), vec![2]),
        (ar_row::bigs().has(BigInt::new(100)), vec![1]),
    ] {
        let rows = db
            .ar_row()
            .find_many()
            .where_(filter)
            .run(&ctx)
            .await
            .unwrap();
        assert_eq!(ids(rows), want);
    }

    // `col = ANY($1)` with one array bind: uuid[], bigint[], text[].
    let any = ar_row::id().any_of([1_i64, 3, 99]);
    let q = db.ar_row().find_many().where_(any);
    assert!(q.clone().preview_sql().contains("id = ANY($1)"));
    assert_eq!(ids(q.run(&ctx).await.unwrap()), [1, 3]);
    let by_label = db
        .ar_row()
        .find_many()
        .where_(ar_row::label().any_of(["row2".to_owned(), "row4".to_owned()]));
    assert_eq!(ids(by_label.run(&ctx).await.unwrap()), [2, 4]);
    // The #1450 binds: `uuid[]` and `bigint[]` against scalar columns.
    let by_uuid =
        db.ar_row()
            .find_many()
            .where_(ar_row::ext().any_of([uuid(101), uuid(103), uuid(999)]));
    assert!(by_uuid.clone().preview_sql().contains("ext = ANY($1)"));
    assert_eq!(ids(by_uuid.run(&ctx).await.unwrap()), [1, 3]);
    let by_big = db
        .ar_row()
        .find_many()
        .where_(ar_row::seq().any_of([BigInt::new(2000), BigInt::new(4000)]));
    assert_eq!(ids(by_big.run(&ctx).await.unwrap()), [2, 4]);
    let none = db
        .ar_row()
        .find_many()
        .where_(ar_row::id().any_of(Vec::<i64>::new()));
    assert!(
        none.run(&ctx).await.unwrap().is_empty(),
        "= ANY('{{}}') matches nothing"
    );
}

#[tokio::test]
async fn set_expr_appends_an_element_and_concatenates_an_array() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    reset(&test_pg.pool, SCHEMA, "ar_rows").await;
    let db = cratestack_schema::Cratestack::builder(test_pg.pool.clone()).build();
    let ctx = ctx();
    db.ar_row()
        .create(empty(1))
        .run(&ctx)
        .await
        .expect("create");

    let summary = db
        .ar_row()
        .update_many()
        .where_(ar_row::id().eq(1_i64))
        .set_expr(
            ar_row::tags(),
            ValueExpr::array_append(ar_row::tags(), "one"),
        )
        .set_expr(
            ar_row::counts(),
            ValueExpr::array_cat(ar_row::counts(), ValueExpr::bind(vec![7_i64, 8])),
        )
        .run(&ctx)
        .await
        .expect("set_expr on array columns");
    assert_eq!(summary.ok, 1);
    let row = sqlx::query("SELECT tags, counts FROM ar_rows WHERE id = 1")
        .fetch_one(&test_pg.pool)
        .await
        .unwrap();
    assert_eq!(row.get::<Vec<String>, _>(0), ["one"]);
    assert_eq!(row.get::<Vec<i64>, _>(1), [7, 8]);
}
