//! cratestack#1450: `set_expr` on `update_many`, bounded
//! `update_many`/`delete_many` (`order_by` + `limit`) and null-safe
//! filters (`is_not_distinct_from`, `where_row_not_distinct_from`).
//!
//! Skips quietly without a database (see `tests/support/pg.rs`).

mod support;

use cratestack::include_server_schema;
use cratestack::sqlx::{PgPool, Row, query};
use cratestack::{CratestackContext, SqlColumnValue, SqlValue, Value, ValueExpr};
use support::pg;

include_server_schema!("tests/fixtures/bulk_writes.cstack", db = Postgres);

use cratestack_schema::{UpdateItemInput, item};

fn operator() -> CratestackContext {
    CratestackContext::authenticated([("id".to_owned(), Value::Int(1))])
        .with_request_id("issue-1450")
}

async fn reset(pool: &PgPool, n: i64) {
    query("DROP TABLE IF EXISTS bulk_write_items")
        .execute(pool)
        .await
        .expect("drop");
    query(
        "CREATE TABLE bulk_write_items (id BIGINT PRIMARY KEY, attempts BIGINT NOT NULL, \
         score BIGINT NOT NULL, note TEXT, version BIGINT NOT NULL DEFAULT 0)",
    )
    .execute(pool)
    .await
    .expect("create");
    for id in 1..=n {
        // Even ids carry a note, odd ids a NULL note; score = id * 10.
        let note = (id % 2 == 0).then(|| format!("n{id}"));
        query("INSERT INTO bulk_write_items (id, attempts, score, note) VALUES ($1, 0, $2, $3)")
            .bind(id)
            .bind(id * 10)
            .bind(note)
            .execute(pool)
            .await
            .expect("seed");
    }
}

async fn count(pool: &PgPool) -> i64 {
    query("SELECT count(*) FROM bulk_write_items")
        .fetch_one(pool)
        .await
        .unwrap()
        .get(0)
}

#[tokio::test]
async fn set_expr_computes_from_the_row_and_combines_with_set() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let pool = &test_pg.pool;
    reset(pool, 4).await;
    let db = cratestack_schema::Cratestack::builder(pool.clone()).build();
    let ctx = operator();

    let update = db
        .item()
        .update_many()
        .where_(item::id().in_([1_i64, 2, 3]))
        .set_expr(item::attempts(), item::attempts() + 1)
        .set_expr(
            item::score(),
            ValueExpr::greatest([ValueExpr::column(item::score()), ValueExpr::bind(15_i64)]),
        );
    let preview = update.clone().preview_sql();
    assert!(preview.contains("attempts = $1"), "{preview}");

    let summary = update.run(&ctx).await.expect("set_expr update");
    assert_eq!((summary.total, summary.ok), (3, 3));
    let rows = query("SELECT id, attempts, score, version FROM bulk_write_items ORDER BY id")
        .fetch_all(pool)
        .await
        .unwrap();
    let got: Vec<(i64, i64, i64, i64)> = rows
        .iter()
        .map(|r| (r.get(0), r.get(1), r.get(2), r.get(3)))
        .collect();
    // greatest(score, 15): 10 -> 15, 20 and 30 stay. Row 4 untouched.
    assert_eq!(
        got,
        vec![(1, 1, 15, 1), (2, 1, 20, 1), (3, 1, 30, 1), (4, 0, 40, 0)]
    );

    // Expressions combine with plain values from `.set(input)`; the
    // right-hand side reads the pre-update value.
    let summary = db
        .item()
        .update_many()
        .where_(item::id().eq(4_i64))
        .set(UpdateItemInput {
            note: Some(Some("patched".to_owned())),
            ..Default::default()
        })
        .set_expr(item::attempts(), item::attempts() - 5)
        .run(&ctx)
        .await
        .expect("mixed update");
    assert_eq!(summary.total, 1);
    let row = query("SELECT attempts, note FROM bulk_write_items WHERE id = 4")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(row.get::<i64, _>(0), -5);
    assert_eq!(row.get::<Option<String>, _>(1).as_deref(), Some("patched"));

    // A column set twice is refused before any SQL runs.
    let err = db
        .item()
        .update_many()
        .where_(item::id().eq(1_i64))
        .set_expr(item::attempts(), item::attempts() + 1)
        .set_expr(item::attempts(), item::attempts() + 2)
        .run(&ctx)
        .await
        .expect_err("duplicate column");
    assert!(err.to_string().contains("more than once"), "{err}");
}

#[tokio::test]
async fn bounded_update_many_and_delete_many_take_the_first_rows_in_order() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let pool = &test_pg.pool;
    reset(pool, 10).await;
    let db = cratestack_schema::Cratestack::builder(pool.clone()).build();
    let ctx = operator();

    // Highest scores first: ids 10, 9, 8.
    let summary = db
        .item()
        .update_many()
        .where_(item::attempts().eq(0_i64))
        .order_by(item::score().desc())
        .limit(3)
        .set_expr(item::attempts(), item::attempts() + 1)
        .run(&ctx)
        .await
        .expect("bounded update");
    assert_eq!(summary.total, 3);
    let bumped: Vec<i64> = query("SELECT id FROM bulk_write_items WHERE attempts = 1 ORDER BY id")
        .fetch_all(pool)
        .await
        .unwrap()
        .iter()
        .map(|r| r.get(0))
        .collect();
    assert_eq!(bumped, vec![8, 9, 10]);

    // The oldest (lowest-score) four of the rest are deleted; the bumped
    // rows no longer match `attempts = 0`.
    let summary = db
        .item()
        .delete_many()
        .where_(item::attempts().eq(0_i64))
        .order_by(item::score().asc())
        .limit(4)
        .run(&ctx)
        .await
        .expect("bounded delete");
    assert_eq!(summary.total, 4);
    let left: Vec<i64> = query("SELECT id FROM bulk_write_items ORDER BY id")
        .fetch_all(pool)
        .await
        .unwrap()
        .iter()
        .map(|r| r.get(0))
        .collect();
    assert_eq!(left, vec![5, 6, 7, 8, 9, 10]);

    // A limit larger than the match count deletes just the matches.
    let summary = db
        .item()
        .delete_many()
        .where_(item::attempts().eq(1_i64))
        .order_by(item::id().asc())
        .limit(100)
        .run(&ctx)
        .await
        .expect("short batch");
    assert_eq!(summary.total, 3);
    assert_eq!(count(pool).await, 3);

    // An ordering without a limit, and a zero limit, are refused.
    let err = db
        .item()
        .delete_many()
        .where_(item::attempts().eq(0_i64))
        .order_by(item::id().asc())
        .run(&ctx)
        .await
        .expect_err("order without limit");
    assert!(err.to_string().contains("limit"), "{err}");
    let err = db
        .item()
        .update_many()
        .where_(item::attempts().eq(0_i64))
        .limit(0)
        .set_expr(item::attempts(), item::attempts() + 1)
        .run(&ctx)
        .await
        .expect_err("zero limit");
    assert!(err.to_string().contains("n >= 1"), "{err}");
    assert_eq!(count(pool).await, 3, "refused writes changed nothing");
}

#[tokio::test]
async fn null_safe_filters_match_null_columns_and_whole_rows() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let pool = &test_pg.pool;
    reset(pool, 6).await;
    let db = cratestack_schema::Cratestack::builder(pool.clone()).build();
    let ctx = operator();

    // `= NULL` matches nothing; `IS NOT DISTINCT FROM NULL` matches the
    // odd ids, whose note is NULL.
    let eq_null = db
        .item()
        .update_many()
        .where_(item::note().eq(SqlValue::NullString))
        .set_expr(item::attempts(), item::attempts() + 1)
        .run(&ctx)
        .await
        .expect("eq null");
    assert_eq!(eq_null.total, 0);
    let summary = db
        .item()
        .update_many()
        .where_(item::note().is_not_distinct_from(SqlValue::NullString))
        .set_expr(item::attempts(), item::attempts() + 1)
        .run(&ctx)
        .await
        .expect("null-safe");
    assert_eq!(summary.total, 3);

    // Whole-row compare: (note NULL, attempts 1) matches ids 1, 3, 5;
    // a non-null note does not match the NULL pair.
    let null_row = || {
        vec![
            SqlColumnValue {
                column: "note",
                value: SqlValue::NullString,
            },
            SqlColumnValue {
                column: "attempts",
                value: SqlValue::Int(1),
            },
        ]
    };
    let summary = db
        .item()
        .delete_many()
        .where_row_not_distinct_from(null_row())
        .order_by(item::id().asc())
        .limit(2)
        .run(&ctx)
        .await
        .expect("row compare delete");
    assert_eq!(summary.total, 2);
    let ids: Vec<i64> = query("SELECT id FROM bulk_write_items ORDER BY id")
        .fetch_all(pool)
        .await
        .unwrap()
        .iter()
        .map(|r| r.get(0))
        .collect();
    assert_eq!(ids, vec![2, 4, 5, 6]);

    // A non-null value matches by equality, as before.
    let summary = db
        .item()
        .delete_many()
        .where_(item::note().is_not_distinct_from("n2"))
        .run(&ctx)
        .await
        .expect("non-null");
    assert_eq!(summary.total, 1);
}
