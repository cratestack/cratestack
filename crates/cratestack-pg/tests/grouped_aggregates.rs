//! Grouped aggregates (cratestack#1446): `GROUP BY` returning typed
//! rows, several aggregates per row, `FILTER`, exact wide sums, the
//! read policy / soft-delete scope, and the caller's transaction.

mod support;

use cratestack::include_server_schema;
use cratestack::sqlx::postgres::PgRow;
use cratestack::sqlx::{FromRow, Row, query};
use cratestack::{CratestackContext, HavingExpr, Value, WideInt, agg};
use support::pg;

include_server_schema!("tests/fixtures/grouped_aggregates.cstack", db = Postgres);

#[derive(Debug, PartialEq)]
struct Census {
    kind: String,
    count: i64,
    min_due_at: Option<i64>,
    overdue: i64,
}

#[derive(Debug, PartialEq)]
struct Wide {
    kind: String,
    total: Option<WideInt>,
}

// The sqlx derive is not re-exported by the `cratestack::sqlx` shim, so
// the typed rows implement `FromRow` by hand.
impl<'r> FromRow<'r, PgRow> for Census {
    fn from_row(row: &'r PgRow) -> Result<Self, cratestack::sqlx::Error> {
        Ok(Self {
            kind: row.try_get("kind")?,
            count: row.try_get("count")?,
            min_due_at: row.try_get("min_due_at")?,
            overdue: row.try_get("overdue")?,
        })
    }
}

impl<'r> FromRow<'r, PgRow> for Wide {
    fn from_row(row: &'r PgRow) -> Result<Self, cratestack::sqlx::Error> {
        Ok(Self {
            kind: row.try_get("kind")?,
            total: row.try_get("total")?,
        })
    }
}

fn ctx(owner: i64) -> CratestackContext {
    CratestackContext::authenticated([("id".to_owned(), Value::Int(owner))])
}

async fn reset_and_seed(pool: &cratestack::sqlx::PgPool) {
    query("DROP TABLE IF EXISTS grouped_jobs")
        .execute(pool)
        .await
        .expect("drop");
    query(
        "CREATE TABLE grouped_jobs (
            id BIGINT PRIMARY KEY, kind TEXT NOT NULL, owner_id BIGINT NOT NULL,
            due_at BIGINT NOT NULL, amount BIGINT NOT NULL, deleted_at TIMESTAMPTZ
        )",
    )
    .execute(pool)
    .await
    .expect("create");
    // (id, kind, owner, due_at, amount, deleted)
    let max = i64::MAX;
    let rows: &[(i64, &str, i64, i64, i64, bool)] = &[
        (1, "rent", 1, 50, max, false),
        (2, "rent", 1, 10, max, false),
        (3, "rent", 1, 5, 1, true), // soft-deleted: must not count
        (4, "fee", 1, 30, 7, false),
        (5, "rent", 2, 1, 999, false), // other owner: policy hides it
        (6, "tax", 2, 2, 5, false),
    ];
    for (id, kind, owner, due, amount, deleted) in rows {
        let del = if *deleted { "NOW()" } else { "NULL" };
        query(cratestack::sqlx::AssertSqlSafe(format!(
            "INSERT INTO grouped_jobs VALUES ($1, $2, $3, $4, $5, {del})"
        )))
        .bind(id)
        .bind(*kind)
        .bind(owner)
        .bind(due)
        .bind(amount)
        .execute(pool)
        .await
        .expect("seed");
    }
}

#[tokio::test]
async fn grouped_census_applies_policy_soft_delete_filter_and_runs_in_caller_tx() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let pool = &test_pg.pool;
    reset_and_seed(pool).await;
    let db = cratestack_schema::Cratestack::builder(pool.clone()).build();
    use cratestack_schema::grouped_job as job;

    // The caller's own read-only REPEATABLE READ snapshot.
    let mut tx = pool.begin().await.expect("begin");
    query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await
        .expect("snapshot");

    let rows: Vec<Census> = db
        .grouped_job()
        .bind(ctx(1))
        .aggregate()
        .group_by([job::kind()])
        .select([
            agg::count_all(),
            agg::min(job::dueAt()),
            agg::count_all()
                .filter(job::dueAt().lt(20))
                .alias("overdue"),
        ])
        .run_in_tx(&mut tx)
        .await
        .expect("grouped aggregate");

    assert_eq!(
        rows,
        vec![
            Census {
                kind: "fee".into(),
                count: 1,
                min_due_at: Some(30),
                overdue: 0
            },
            Census {
                kind: "rent".into(),
                count: 2,
                min_due_at: Some(10),
                overdue: 1
            },
        ],
        "owner 2's rows and the tombstone must not appear; groups are ordered",
    );

    // Exact sum beyond i64: 2 * i64::MAX.
    let wide: Vec<Wide> = db
        .grouped_job()
        .bind(ctx(1))
        .aggregate()
        .group_by([job::kind()])
        .select([agg::sum(job::amount()).as_text().alias("total")])
        .where_(job::kind().eq("rent"))
        .run_in_tx(&mut tx)
        .await
        .expect("wide sum");
    assert_eq!(
        wide,
        vec![Wide {
            kind: "rent".into(),
            total: Some(WideInt(2 * i128::from(i64::MAX)))
        }]
    );
    tx.rollback().await.expect("rollback");

    // The same builder on the pool path, and a no-group single row.
    let none: Vec<(i64,)> = db
        .grouped_job()
        .bind(ctx(99))
        .aggregate()
        .group_by(Vec::<&'static str>::new())
        .select([agg::count_all()])
        .run()
        .await
        .expect("empty group_by");
    assert_eq!(none, vec![(0,)], "no admitted rows -> one zero count row");
}

#[tokio::test]
async fn grouped_aggregate_rejects_empty_select_and_duplicate_names() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let db = cratestack_schema::Cratestack::builder(test_pg.pool.clone()).build();
    use cratestack_schema::grouped_job as job;

    let empty = db
        .grouped_job()
        .bind(ctx(1))
        .aggregate()
        .group_by([job::kind()])
        .preview_scoped_sql();
    assert!(empty.is_err(), "no select() is a validation error");

    let dup = db
        .grouped_job()
        .bind(ctx(1))
        .aggregate()
        .group_by([job::kind()])
        .select([agg::count_all(), agg::count_all()])
        .preview_scoped_sql();
    assert!(dup.is_err(), "duplicate output names are rejected");

    let sql = db
        .grouped_job()
        .bind(ctx(1))
        .aggregate()
        .group_by([job::kind()])
        .select([agg::count_all()
            .filter(job::dueAt().lt(20))
            .alias("overdue")])
        .preview_scoped_sql()
        .expect("valid");
    assert!(sql.starts_with("SELECT kind, COUNT(*) FILTER (WHERE due_at < $1) AS overdue FROM"));
    assert!(sql.contains("GROUP BY kind ORDER BY kind"));
}

#[tokio::test]
async fn having_filters_groups_with_bound_values_over_policy_scoped_rows() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let pool = &test_pg.pool;
    reset_and_seed(pool).await;
    let db = cratestack_schema::Cratestack::builder(pool.clone()).build();
    use cratestack_schema::grouped_job as job;
    let grouped = || {
        db.grouped_job()
            .bind(ctx(1))
            .aggregate()
            .group_by([job::kind()])
    };

    // Owner 1 sees rent x2 (the tombstone and owner 2's row are out) and fee x1.
    let busy: Vec<(String, i64)> = grouped()
        .select([agg::count_all()])
        .having(agg::count_all().gt(1))
        .run()
        .await
        .expect("having count");
    assert_eq!(busy, vec![("rent".to_owned(), 2)]);

    // HAVING over a different aggregate than the selected one, and a FILTER.
    let min_due: Vec<(String, i64)> = grouped()
        .select([agg::count_all()])
        .having(agg::min(job::dueAt()).gte(30))
        .run()
        .await
        .expect("having min");
    assert_eq!(min_due, vec![("fee".to_owned(), 1)]);
    let overdue: Vec<(String,)> = grouped()
        .select([agg::count_all()])
        .having(agg::count_all().filter(job::dueAt().lt(20)).eq(1))
        .run()
        .await
        .map(|r: Vec<(String, i64)>| r.into_iter().map(|(k, _)| (k,)).collect())
        .expect("having filter");
    assert_eq!(overdue, vec![("rent".to_owned(),)]);

    // Repeated having() is ANDed; any() is OR; wide sums compare exactly.
    let both: Vec<(String, i64)> = grouped()
        .select([agg::count_all()])
        .having(agg::count_all().gte(1))
        .having(agg::sum(job::amount()).gt(i64::MAX))
        .run()
        .await
        .expect("and");
    assert_eq!(both, vec![("rent".to_owned(), 2)]);
    let either: Vec<(String, i64)> = grouped()
        .select([agg::count_all()])
        .having(HavingExpr::any([
            agg::count_all().gt(1),
            agg::min(job::dueAt()).eq(30),
        ]))
        .run()
        .await
        .expect("or");
    assert_eq!(either.len(), 2);

    // An injection-shaped value is bound, not interpolated.
    let none: Vec<(String, i64)> = grouped()
        .select([agg::count_all()])
        .having(agg::min(job::kind()).eq("x'; DROP TABLE grouped_jobs; --"))
        .run()
        .await
        .expect("bound");
    assert!(none.is_empty());

    // Clause order and placeholders; HAVING without group_by.
    let sql = grouped()
        .select([agg::count_all()])
        .where_(job::dueAt().gt(0))
        .having(agg::count_all().gt(1))
        .preview_scoped_sql()
        .expect("sql");
    assert!(sql.contains("GROUP BY kind HAVING COUNT(*) > $"), "{sql}");
    assert!(sql.ends_with("ORDER BY kind"), "{sql}");
    let total: Vec<(i64,)> = db
        .grouped_job()
        .bind(ctx(1))
        .aggregate()
        .group_by(Vec::<&'static str>::new())
        .select([agg::count_all()])
        .having(agg::count_all().gt(100))
        .run()
        .await
        .expect("no group_by having");
    assert!(total.is_empty());
}
