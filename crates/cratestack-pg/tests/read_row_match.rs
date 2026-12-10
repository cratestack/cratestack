//! cratestack#1450: the null-safe whole-row match on the read builders
//! (`find_unique`, `find_many`), under the read policy; and the fixed
//! `COLLATE "C"` ordering from cratestack#1447.
//!
//! Skips quietly without a database (see `tests/support/pg.rs`).

mod support;

use cratestack::include_server_schema;
use cratestack::sqlx::{AssertSqlSafe, PgPool, query};
use cratestack::{Collation, CratestackContext, IntoSqlValue, SqlColumnValue, SqlValue, Value};
use support::pg;

include_server_schema!("tests/fixtures/read_row_match.cstack", db = Postgres);

use cratestack_schema::row_match;

fn ctx(owner: i64) -> CratestackContext {
    CratestackContext::authenticated([("id".to_owned(), Value::Int(owner))])
}

/// Whether the label column got an ICU collation that differs from byte
/// order, so the collation test can tell `COLLATE "C"` from no collation.
async fn reset(pool: &PgPool, labels: &[(i64, i64, &str, Option<&str>)]) -> bool {
    query("DROP TABLE IF EXISTS row_match_rows")
        .execute(pool)
        .await
        .expect("drop");
    let mut icu = true;
    for label_type in ["TEXT COLLATE \"und-x-icu\"", "TEXT"] {
        let create = format!(
            "CREATE TABLE row_match_rows (id BIGINT PRIMARY KEY, owner_id BIGINT NOT NULL, \
             label {label_type} NOT NULL, note TEXT)"
        );
        if query(AssertSqlSafe(create)).execute(pool).await.is_ok() {
            break;
        }
        icu = false;
    }
    for (id, owner, label, note) in labels {
        query("INSERT INTO row_match_rows (id, owner_id, label, note) VALUES ($1, $2, $3, $4)")
            .bind(id)
            .bind(owner)
            .bind(label)
            .bind(note)
            .execute(pool)
            .await
            .expect("seed");
    }
    icu
}

fn row(label: &str, note: Option<&str>) -> Vec<SqlColumnValue> {
    vec![
        SqlColumnValue {
            column: "label",
            value: label.into_sql_value(),
        },
        SqlColumnValue {
            column: "note",
            value: note.map_or(SqlValue::NullString, |n| n.into_sql_value()),
        },
    ]
}

#[tokio::test]
async fn row_match_on_find_unique_and_find_many_is_null_safe_and_keeps_the_read_policy() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let pool = &test_pg.pool;
    reset(
        pool,
        &[(1, 1, "a", None), (2, 1, "b", Some("x")), (3, 2, "c", None)],
    )
    .await;
    let db = cratestack_schema::Cratestack::builder(pool.clone()).build();

    // A NULL in the match compares equal to a NULL column.
    let hit = db
        .row_match()
        .bind(ctx(1))
        .find_unique(1)
        .where_row_not_distinct_from(row("a", None))
        .run()
        .await
        .expect("find_unique");
    assert_eq!(hit.map(|r| r.id), Some(1));
    // A differing value reads as absent, not as an error.
    let miss = db
        .row_match()
        .bind(ctx(1))
        .find_unique(1)
        .where_row_not_distinct_from(row("a", Some("x")))
        .run()
        .await
        .expect("find_unique miss");
    assert!(miss.is_none());

    // The read policy still applies: row 3 is owner 2's, and an exact
    // match does not make it readable by owner 1. Owner 2 sees it.
    let hidden = db
        .row_match()
        .bind(ctx(1))
        .find_unique(3)
        .where_row_not_distinct_from(row("c", None))
        .run()
        .await
        .expect("hidden");
    assert!(
        hidden.is_none(),
        "an exact match must not bypass the policy"
    );
    let own = db
        .row_match()
        .bind(ctx(2))
        .find_unique(3)
        .where_row_not_distinct_from(row("c", None))
        .run()
        .await
        .expect("own");
    assert_eq!(own.map(|r| r.id), Some(3));

    // The builder also carries it through `select` and into a transaction.
    let mut tx = pool.begin().await.expect("begin");
    let projected = db
        .row_match()
        .bind(ctx(1))
        .find_unique(2)
        .where_row_not_distinct_from(row("b", Some("x")))
        .select([row_match::label()])
        .run_in_tx(&mut tx)
        .await
        .expect("projected");
    assert_eq!(projected.map(|p| p.value.label), Some("b".to_owned()));
    tx.rollback().await.expect("rollback");

    // `find_many`: the NULL-note rows readable by owner 1 are just row 1.
    let rows = db
        .row_match()
        .bind(ctx(1))
        .find_many()
        .where_row_not_distinct_from([SqlColumnValue {
            column: "note",
            value: SqlValue::NullString,
        }])
        .order_by(row_match::id().asc())
        .run()
        .await
        .expect("find_many");
    assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), vec![1]);

    let sql = db
        .row_match()
        .bind(ctx(1))
        .find_unique(1)
        .where_row_not_distinct_from(row("a", None))
        .preview_scoped_sql();
    assert!(sql.contains("label IS NOT DISTINCT FROM"), "{sql}");
    assert!(sql.contains("note IS NOT DISTINCT FROM"), "{sql}");
}

#[tokio::test]
async fn collate_c_orders_by_bytes_where_the_column_collation_does_not() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let pool = &test_pg.pool;
    let icu = reset(
        pool,
        &[
            (1, 1, "a", None),
            (2, 1, "B", None),
            (3, 1, "A", None),
            (4, 1, "c", None),
        ],
    )
    .await;
    let db = cratestack_schema::Cratestack::builder(pool.clone()).build();

    let ids =
        |rows: Vec<cratestack_schema::RowMatch>| rows.iter().map(|r| r.id).collect::<Vec<_>>();
    let by_bytes = db
        .row_match()
        .bind(ctx(1))
        .find_many()
        .order_by(row_match::label().asc().collate(Collation::C))
        .run()
        .await
        .expect("collate C");
    // Byte order: "A" < "B" < "a" < "c".
    assert_eq!(ids(by_bytes), vec![3, 2, 1, 4]);

    if icu {
        let natural = db
            .row_match()
            .bind(ctx(1))
            .find_many()
            .order_by(row_match::label().asc())
            .run()
            .await
            .expect("column collation");
        // ICU puts "a" < "A" < "B" < "c": the clause is what changed it.
        assert_eq!(ids(natural), vec![1, 3, 2, 4]);
    }

    let sql = db
        .row_match()
        .bind(ctx(1))
        .find_many()
        .order_by(row_match::label().desc().collate(Collation::C))
        .preview_scoped_sql();
    assert!(sql.contains("ORDER BY label COLLATE \"C\" DESC"), "{sql}");
}
