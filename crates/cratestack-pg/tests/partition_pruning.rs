//! cratestack#1447: a caller's `entry_id` bounds stay on the scan of the
//! shaped reads (`latest_per`, `where_latest`), so Postgres prunes the
//! partitions of a range-partitioned log table. Checked with `EXPLAIN`, on
//! the exact SQL the builder renders, planned with the real parameters.
//!
//! Skips quietly without a database (see `tests/support/pg.rs`).

mod support;

use cratestack::include_server_schema;
use cratestack::sqlx::{AssertSqlSafe, PgPool, Row, query};
use cratestack::{CratestackContext, Value};
use support::pg;

include_server_schema!("tests/fixtures/partition_pruning.cstack", db = Postgres);

use cratestack_schema::pruned_entry as e;

fn ctx() -> CratestackContext {
    CratestackContext::authenticated([("id".to_owned(), Value::Int(1))])
}

async fn seed(pool: &PgPool) {
    query("DROP TABLE IF EXISTS pruned_entries CASCADE")
        .execute(pool)
        .await
        .expect("drop");
    query(
        "CREATE TABLE pruned_entries (id BIGINT NOT NULL, subject_id BIGINT NOT NULL, \
         entry_id BIGINT NOT NULL, owner_id BIGINT NOT NULL) PARTITION BY RANGE (entry_id)",
    )
    .execute(pool)
    .await
    .expect("parent");
    for (n, lo, hi) in [(1, 0, 1000), (2, 1000, 2000), (3, 2000, 3000)] {
        query(AssertSqlSafe(format!(
            "CREATE TABLE pruned_entries_p{n} PARTITION OF pruned_entries \
             FOR VALUES FROM ({lo}) TO ({hi})"
        )))
        .execute(pool)
        .await
        .expect("partition");
    }
    // (id, subject, entry): two entries per subject in each partition.
    for (id, subject, entry) in [
        (1_i64, 10_i64, 100_i64),
        (2, 10, 150),
        (3, 10, 1100),
        (4, 10, 1200),
        (5, 20, 1300),
        (6, 10, 2100),
    ] {
        query("INSERT INTO pruned_entries VALUES ($1, $2, $3, 1)")
            .bind(id)
            .bind(subject)
            .bind(entry)
            .execute(pool)
            .await
            .expect("row");
    }
}

/// `EXPLAIN` the rendered SQL with its parameters bound in order.
async fn explain(pool: &PgPool, sql: &str, binds: &[i64]) -> String {
    let mut q = query(AssertSqlSafe(format!("EXPLAIN {sql}")));
    for bind in binds {
        q = q.bind(*bind);
    }
    q.fetch_all(pool)
        .await
        .unwrap_or_else(|err| panic!("explain {sql}: {err}"))
        .iter()
        .map(|row| row.get::<String, _>(0))
        .collect::<Vec<_>>()
        .join("\n")
}

fn scanned(plan: &str) -> Vec<u8> {
    (1..=3)
        .filter(|n| plan.contains(&format!("pruned_entries_p{n}")))
        .collect()
}

#[tokio::test]
async fn entry_id_bounds_prune_partitions_in_shaped_reads() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let pool = &test_pg.pool;
    seed(pool).await;
    let db = cratestack_schema::Cratestack::builder(pool.clone()).build();

    let bounded = || {
        db.pruned_entry()
            .bind(ctx())
            .find_many()
            .where_(e::entryId().gte(1000_i64))
            .where_(e::entryId().lt(2000_i64))
            .latest_per(e::subjectId(), e::entryId())
    };
    let unbounded = || {
        db.pruned_entry()
            .bind(ctx())
            .find_many()
            .latest_per(e::subjectId(), e::entryId())
    };

    // The result is the latest row per subject within the bounds only.
    let latest = bounded().run().await.expect("bounded latest");
    assert_eq!(latest.iter().map(|r| r.id).collect::<Vec<_>>(), vec![4, 5]);

    // Parameters in text order: the two bounds, then the policy's owner.
    let sql = bounded().preview_scoped_sql().expect("sql");
    let plan = explain(pool, &sql, &[1000, 2000, 1]).await;
    assert_eq!(
        scanned(&plan),
        vec![2],
        "bounded read must prune:\n{sql}\n{plan}"
    );

    // Control: without bounds every partition is scanned, so the check
    // above is the bounds' doing and not the table's shape.
    let sql = unbounded().preview_scoped_sql().expect("sql");
    let plan = explain(pool, &sql, &[1]).await;
    assert_eq!(scanned(&plan), vec![1, 2, 3], "{sql}\n{plan}");

    // `where_latest` wraps the read; the bounds stay inside it.
    let wrapped = bounded().where_latest(e::subjectId().eq(10_i64).into());
    let sql = wrapped.preview_scoped_sql().expect("sql");
    let plan = explain(pool, &sql, &[1000, 2000, 1, 10]).await;
    assert_eq!(
        scanned(&plan),
        vec![2],
        "where_latest must prune:\n{sql}\n{plan}"
    );
}
