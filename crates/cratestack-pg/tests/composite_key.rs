#![allow(non_snake_case)]
//! `@@id([a, b])` models (cratestack#1449): `find_unique`, `create`,
//! `update`, `delete` and `upsert` through the generated `<Model>Key`,
//! on a caller's transaction and on the pool, against real Postgres.
//!
//! Skips quietly without a database; CRATESTACK_REQUIRE_DB=1 makes a skip fail.

mod support;

use cratestack::include_server_schema;
use cratestack::sqlx::{PgPool, query, query_scalar};
use cratestack::{CratestackContext, Value};
use support::pg;

include_server_schema!("tests/fixtures/composite_key.cstack", db = Postgres);

use cratestack_schema::models::JobTransitionKey;
use cratestack_schema::{CreateJobTransitionInput, CreatePlainInput, UpdateJobTransitionInput};

fn operator(id: i64) -> CratestackContext {
    CratestackContext::authenticated([("id".to_owned(), Value::Int(id))])
        .with_request_id("issue-1449")
}

fn transition(job_id: i64, seq: i64, state: &str) -> CreateJobTransitionInput {
    CreateJobTransitionInput {
        jobId: job_id,
        seq,
        state: state.to_owned(),
        note: None,
    }
}

async fn reset(pool: &PgPool) {
    query("DROP TABLE IF EXISTS job_transitions, ck_plains")
        .execute(pool)
        .await
        .expect("drop");
    query(
        "CREATE TABLE job_transitions (job_id BIGINT NOT NULL, seq BIGINT NOT NULL, \
         state TEXT NOT NULL, note TEXT, PRIMARY KEY (job_id, seq))",
    )
    .execute(pool)
    .await
    .expect("create job_transitions");
    query("CREATE TABLE ck_plains (id BIGINT PRIMARY KEY, label TEXT NOT NULL)")
        .execute(pool)
        .await
        .expect("create ck_plains");
}

#[tokio::test]
async fn composite_key_crud_round_trips_on_a_caller_transaction() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let pool = &test_pg.pool;
    reset(pool).await;
    let db = cratestack_schema::Cratestack::builder(pool.clone()).build();
    let ctx = operator(1);
    let mut tx = pool.begin().await.expect("begin");

    for (job, seq, state) in [(1, 1, "queued"), (1, 2, "running"), (2, 1, "queued")] {
        db.job_transition()
            .create(transition(job, seq, state))
            .run_in_tx(&mut tx, &ctx)
            .await
            .expect("create");
    }

    // The key part that is shared (job 1) must not alias rows: (1, 2) only.
    let found = db
        .job_transition()
        .find_unique(JobTransitionKey::new(1, 2))
        .run_in_tx(&mut tx, &ctx)
        .await
        .expect("find")
        .expect("row (1, 2)");
    assert_eq!(
        (found.jobId, found.seq, found.state.as_str()),
        (1, 2, "running")
    );
    // A tuple converts to the key.
    let by_tuple = db
        .job_transition()
        .find_unique((2, 1).into())
        .run_in_tx(&mut tx, &ctx)
        .await
        .expect("find")
        .expect("row (2, 1)");
    assert_eq!(by_tuple.state, "queued");
    assert!(
        db.job_transition()
            .find_unique(JobTransitionKey::new(2, 2))
            .run_in_tx(&mut tx, &ctx)
            .await
            .expect("find")
            .is_none(),
        "(2, 2) was never inserted"
    );

    let updated = db
        .job_transition()
        .update(JobTransitionKey::new(1, 2))
        .set(UpdateJobTransitionInput {
            state: Some("done".to_owned()),
            ..Default::default()
        })
        .run_in_tx(&mut tx, &ctx)
        .await
        .expect("update");
    assert_eq!(updated.value.state, "done");

    db.job_transition()
        .delete(JobTransitionKey::new(1, 1))
        .run_in_tx(&mut tx, &ctx)
        .await
        .expect("delete");

    // Upsert on the composite key: second call overwrites, no duplicate row.
    for state in ["a", "b"] {
        db.job_transition()
            .upsert(transition(3, 1, state))
            .run_in_tx(&mut tx, &ctx)
            .await
            .expect("upsert");
    }
    tx.commit().await.expect("commit");

    let rows: Vec<(i64, i64, String)> = cratestack::sqlx::query_as(
        "SELECT job_id, seq, state FROM job_transitions ORDER BY job_id, seq",
    )
    .fetch_all(pool)
    .await
    .expect("rows");
    assert_eq!(
        rows,
        vec![
            (1, 2, "done".to_owned()),
            (2, 1, "queued".to_owned()),
            (3, 1, "b".to_owned())
        ]
    );
}

#[tokio::test]
async fn composite_key_policy_and_pool_paths_and_single_id_regression() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let pool = &test_pg.pool;
    reset(pool).await;
    let db = cratestack_schema::Cratestack::builder(pool.clone()).build();
    let scoped = db.job_transition().bind(operator(2));
    scoped
        .create(transition(5, 1, "queued"))
        .run()
        .await
        .expect("create on pool");
    let row = scoped
        .find_unique(JobTransitionKey::new(5, 1))
        .run()
        .await
        .expect("find")
        .expect("row");
    assert_eq!(row.state, "queued");

    // Only operator 1 may delete: the delete policy still gates a composite key.
    let denied = scoped.delete(JobTransitionKey::new(5, 1)).run().await;
    assert!(denied.is_err(), "operator 2 must be denied: {denied:?}");
    let remaining: i64 = query_scalar("SELECT count(*) FROM job_transitions")
        .fetch_one(pool)
        .await
        .expect("count");
    assert_eq!(remaining, 1);
    db.job_transition()
        .bind(operator(1))
        .delete(JobTransitionKey::new(5, 1))
        .run()
        .await
        .expect("operator 1 deletes");

    // Single `@id` model: unchanged scalar key.
    let plain = db.plain().bind(operator(1));
    plain
        .create(CreatePlainInput {
            id: 9,
            label: "x".to_owned(),
        })
        .run()
        .await
        .expect("create plain");
    assert!(plain.find_unique(9).run().await.expect("find").is_some());
}
