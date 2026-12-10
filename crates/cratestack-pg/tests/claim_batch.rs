//! `.claim()` (cratestack#1441): a bounded `ORDER BY .. LIMIT ..
//! FOR UPDATE SKIP LOCKED` claim in one statement. Concurrent claimers get
//! disjoint rows, a held row is skipped, and the write policy, `@version`,
//! `@@audit` and `@@emit` behave as for `update_many`.
//!
//! Skips quietly without a database (see `tests/support/pg.rs`).

mod support;

use std::collections::BTreeSet;
use std::time::Duration;

use cratestack::include_server_schema;
use cratestack::sqlx::postgres::PgPoolOptions;
use cratestack::sqlx::{Connection, PgConnection, PgPool, Row, query};
use cratestack::{CratestackContext, Value};
use support::pg;

include_server_schema!("tests/fixtures/claim_batch.cstack", db = Postgres);

use cratestack_schema::{UpdateAuditedJobInput, UpdateGuardedJobInput, UpdateJobInput, job};

fn operator(id: i64) -> CratestackContext {
    CratestackContext::authenticated([("id".to_owned(), Value::Int(id))])
        .with_request_id("issue-1441")
}

fn claimed(owner: &str) -> UpdateJobInput {
    UpdateJobInput {
        status: Some("claimed".to_owned()),
        owner: Some(owner.to_owned()),
        ..Default::default()
    }
}

async fn reset_schema(pool: &PgPool) {
    query("DROP TABLE IF EXISTS cratestack_audit, cratestack_event_outbox, jobs, guarded_jobs, audited_jobs")
        .execute(pool)
        .await
        .expect("drop tables");
    query(
        "CREATE TABLE jobs (id BIGINT PRIMARY KEY, kind TEXT NOT NULL, due_at BIGINT NOT NULL, \
         status TEXT NOT NULL, owner TEXT NOT NULL)",
    )
    .execute(pool)
    .await
    .expect("create jobs");
    query(
        "CREATE TABLE guarded_jobs (id BIGINT PRIMARY KEY, due_at BIGINT NOT NULL, \
         status TEXT NOT NULL, mine BOOLEAN NOT NULL)",
    )
    .execute(pool)
    .await
    .expect("create guarded_jobs");
    query(
        "CREATE TABLE audited_jobs (id BIGINT PRIMARY KEY, due_at BIGINT NOT NULL, \
         status TEXT NOT NULL, version BIGINT NOT NULL DEFAULT 0)",
    )
    .execute(pool)
    .await
    .expect("create audited_jobs");
}

async fn seed_jobs(pool: &PgPool, n: i64) {
    for id in 1..=n {
        let kind = if id % 2 == 0 { "email" } else { "sms" };
        query("INSERT INTO jobs VALUES ($1, $2, $3, 'pending', '')")
            .bind(id)
            .bind(kind)
            .bind(100 - id) // later ids are due earlier
            .execute(pool)
            .await
            .expect("seed job");
    }
}

#[tokio::test]
async fn claim_orders_limits_filters_and_updates_in_one_statement() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let pool = &test_pg.pool;
    reset_schema(pool).await;
    seed_jobs(pool, 10).await;
    let db = cratestack_schema::Cratestack::builder(pool.clone()).build();
    let ctx = operator(1);

    let preview = db.job().claim().limit(3).set(claimed("w")).preview_sql();
    assert!(
        preview.contains("FOR UPDATE SKIP LOCKED) RETURNING"),
        "{preview}"
    );

    // Earliest due first among the `email` jobs (even ids): 10, 8, 6.
    let rows = db
        .job()
        .claim()
        .where_(job::kind().eq("email"))
        .where_(job::status().eq("pending"))
        .order_by(job::dueAt().asc())
        .limit(3)
        .set(claimed("w1"))
        .run(&ctx)
        .await
        .expect("claim");
    let ids: BTreeSet<i64> = rows.iter().map(|r| r.id).collect();
    assert_eq!(ids, BTreeSet::from([6, 8, 10]));
    assert!(
        rows.iter()
            .all(|r| r.status == "claimed" && r.owner == "w1")
    );

    let untouched: i64 = query("SELECT count(*) FROM jobs WHERE status = 'pending'")
        .fetch_one(pool)
        .await
        .unwrap()
        .get(0);
    assert_eq!(untouched, 7, "only the three claimed rows changed");

    // The claimed rows no longer match the filter: the next claim moves on.
    let next = db
        .job()
        .claim()
        .where_(job::kind().eq("email"))
        .where_(job::status().eq("pending"))
        .order_by(job::dueAt().asc())
        .limit(5)
        .set(claimed("w2"))
        .run(&ctx)
        .await
        .expect("second claim");
    let ids: BTreeSet<i64> = next.iter().map(|r| r.id).collect();
    assert_eq!(ids, BTreeSet::from([2, 4]), "short batch is not an error");

    // No limit, or a zero limit, is refused before any SQL runs.
    for bad in [db.job().claim(), db.job().claim().limit(0)] {
        let err = bad
            .set(claimed("w"))
            .run(&ctx)
            .await
            .expect_err("unbounded");
        assert!(err.to_string().contains("limit"), "{err}");
    }
}

#[tokio::test]
async fn racing_claimers_get_disjoint_rows_skip_a_held_row_and_none_waits() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    reset_schema(&test_pg.pool).await;
    seed_jobs(&test_pg.pool, 8).await;
    // The shared test pool holds two connections; eight claimers each
    // need their own.
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .connect(&test_pg.url)
        .await
        .expect("wide pool");
    let db = cratestack_schema::Cratestack::builder(pool.clone()).build();

    // Hold row 1 in another transaction: every claimer must skip it.
    let mut holder = PgConnection::connect(&test_pg.url).await.expect("holder");
    query("BEGIN").execute(&mut holder).await.unwrap();
    query("SELECT id FROM jobs WHERE id = 1 FOR UPDATE")
        .execute(&mut holder)
        .await
        .unwrap();

    let mut tasks = Vec::new();
    for worker in 0..7 {
        let db = db.clone();
        tasks.push(tokio::spawn(async move {
            // A claim that waited on the held row would hit the timeout.
            tokio::time::timeout(
                Duration::from_secs(20),
                db.job()
                    .claim()
                    .where_(job::status().eq("pending"))
                    .order_by(job::dueAt().asc())
                    .limit(1)
                    .set(claimed(&format!("w{worker}")))
                    .run(&operator(1)),
            )
            .await
            .expect("claim must not wait on a locked row")
            .expect("claim")
        }));
    }
    let mut seen = BTreeSet::new();
    for task in tasks {
        let rows = task.await.expect("join");
        assert_eq!(rows.len(), 1, "seven free rows for seven claimers");
        assert!(seen.insert(rows[0].id), "row {} claimed twice", rows[0].id);
    }
    assert!(!seen.contains(&1), "the held row was skipped");

    // An eighth claimer finds nothing: the only pending row is held.
    let none = db
        .job()
        .claim()
        .where_(job::status().eq("pending"))
        .limit(5)
        .set(claimed("late"))
        .run(&operator(1))
        .await
        .expect("claim");
    assert!(none.is_empty(), "held row skipped, got {none:?}");

    query("ROLLBACK").execute(&mut holder).await.unwrap();
    let after = db
        .job()
        .claim()
        .where_(job::status().eq("pending"))
        .limit(5)
        .set(claimed("late"))
        .run(&operator(1))
        .await
        .expect("claim after release");
    assert_eq!(after.iter().map(|r| r.id).collect::<Vec<_>>(), vec![1]);
}

#[tokio::test]
async fn claim_honours_the_update_policy() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let pool = &test_pg.pool;
    reset_schema(pool).await;
    for (id, mine) in [(1, true), (2, false), (3, true)] {
        query("INSERT INTO guarded_jobs VALUES ($1, $1, 'pending', $2)")
            .bind(id as i64)
            .bind(mine)
            .execute(pool)
            .await
            .unwrap();
    }
    let db = cratestack_schema::Cratestack::builder(pool.clone()).build();
    let patch = || UpdateGuardedJobInput {
        status: Some("claimed".to_owned()),
        ..Default::default()
    };

    let denied = db
        .guarded_job()
        .claim()
        .limit(10)
        .set(patch())
        .run(&operator(2))
        .await
        .expect("claim");
    assert!(denied.is_empty(), "operator 2 may update nothing");

    // Row 2 is the earliest-due after 1 but the policy excludes it, so a
    // limit of 2 still returns the two admitted rows.
    let rows = db
        .guarded_job()
        .claim()
        .order_by(cratestack_schema::guarded_job::dueAt().asc())
        .limit(2)
        .set(patch())
        .run(&operator(1))
        .await
        .expect("claim");
    let ids: BTreeSet<i64> = rows.iter().map(|r| r.id).collect();
    assert_eq!(ids, BTreeSet::from([1, 3]));
}

#[tokio::test]
async fn claim_bumps_version_and_writes_audit_and_outbox_per_row() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let pool = &test_pg.pool;
    reset_schema(pool).await;
    for id in 1..=3i64 {
        query("INSERT INTO audited_jobs (id, due_at, status) VALUES ($1, $1, 'pending')")
            .bind(id)
            .execute(pool)
            .await
            .unwrap();
    }
    let db = cratestack_schema::Cratestack::builder(pool.clone()).build();

    let rows = db
        .audited_job()
        .claim()
        .order_by(cratestack_schema::audited_job::dueAt().asc())
        .limit(2)
        .set(UpdateAuditedJobInput {
            status: Some("claimed".to_owned()),
            ..Default::default()
        })
        .run(&operator(1))
        .await
        .expect("claim");
    assert_eq!(
        rows.iter().map(|r| r.id).collect::<BTreeSet<_>>(),
        BTreeSet::from([1, 2])
    );
    assert!(rows.iter().all(|r| r.version == 1), "@version bumped");

    for table in ["cratestack_audit", "cratestack_event_outbox"] {
        let n: i64 = query(cratestack::sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM {table}"
        )))
        .fetch_one(pool)
        .await
        .unwrap()
        .get(0);
        assert_eq!(n, 2, "one {table} row per claimed row");
    }
}
