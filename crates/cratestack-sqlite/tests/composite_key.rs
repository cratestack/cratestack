#![allow(non_snake_case)]
//! `@@id([a, b])` models on the embedded runtime (cratestack#1449):
//! `find_unique`, `create`, `update`, `delete` and `upsert` through the
//! generated `<Model>Key`, on the runtime and on a caller's connection.
//!
//! The embedded layer enforces no policies, so the refusals exercised here
//! are the table's own: the composite `PRIMARY KEY` and a key that matches no
//! row.

use cratestack::{RusqliteRuntime, include_embedded_schema};
use cratestack_rusqlite::ModelDelegate;

include_embedded_schema!("tests/fixtures/composite_key.cstack");

use cratestack_schema::models::{JobTransition, JobTransitionKey, Plain};
use cratestack_schema::{
    CreateJobTransitionInput, CreatePlainInput, JOB_TRANSITION_MODEL, PLAIN_MODEL,
    UpdateJobTransitionInput,
};

/// An in-memory store built from the schema's generated DDL.
fn runtime() -> RusqliteRuntime {
    let runtime = RusqliteRuntime::open_in_memory().expect("open in-memory sqlite");
    let plan = cratestack_schema::store::plan();
    runtime
        .with_connection(|conn| {
            for statement in &plan.statements {
                conn.execute_batch(statement).expect("apply DDL");
            }
            Ok(())
        })
        .unwrap();
    runtime
}

fn transition(job_id: i64, seq: i64, state: &str) -> CreateJobTransitionInput {
    CreateJobTransitionInput {
        jobId: job_id,
        seq,
        state: state.to_owned(),
        note: None,
    }
}

fn rows(runtime: &RusqliteRuntime) -> Vec<(i64, i64, String)> {
    runtime
        .with_connection(|conn| {
            let mut stmt = conn
                .prepare("SELECT job_id, seq, state FROM job_transitions ORDER BY job_id, seq")?;
            let rows = stmt
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
        .unwrap()
}

#[test]
fn composite_key_crud_round_trips() {
    let runtime = runtime();
    let db = ModelDelegate::<JobTransition, JobTransitionKey>::new(&runtime, &JOB_TRANSITION_MODEL);

    for (job, seq, state) in [(1, 1, "queued"), (1, 2, "running"), (2, 1, "queued")] {
        db.create(transition(job, seq, state))
            .run()
            .expect("create");
    }

    // The key part that is shared (job 1) must not alias rows: (1, 2) only.
    let found = db
        .find_unique(JobTransitionKey::new(1, 2))
        .run()
        .expect("find")
        .expect("row (1, 2)");
    assert_eq!(
        (found.jobId, found.seq, found.state.as_str()),
        (1, 2, "running")
    );
    // A tuple converts to the key.
    let by_tuple = db
        .find_unique((2, 1).into())
        .run()
        .expect("find")
        .expect("row (2, 1)");
    assert_eq!(by_tuple.state, "queued");
    assert!(
        db.find_unique(JobTransitionKey::new(2, 2))
            .run()
            .expect("find")
            .is_none(),
        "(2, 2) was never inserted"
    );
    // Projection by composite key.
    let projected = db
        .find_unique(JobTransitionKey::new(1, 2))
        .select(["state"])
        .run()
        .expect("projected find")
        .expect("row");
    assert_eq!(projected.value.state, "running");

    let updated = db
        .update(JobTransitionKey::new(1, 2))
        .set(UpdateJobTransitionInput {
            state: Some("done".to_owned()),
            ..Default::default()
        })
        .run()
        .expect("update");
    assert_eq!(updated.state, "done");

    let deleted = db
        .delete(JobTransitionKey::new(1, 1))
        .run()
        .expect("delete");
    assert_eq!((deleted.jobId, deleted.seq), (1, 1));

    // Upsert on the composite key: second call overwrites, no duplicate row.
    for state in ["a", "b"] {
        db.upsert(transition(3, 1, state)).run().expect("upsert");
    }

    assert_eq!(
        rows(&runtime),
        vec![
            (1, 2, "done".to_owned()),
            (2, 1, "queued".to_owned()),
            (3, 1, "b".to_owned())
        ]
    );
}

#[test]
fn composite_key_builders_run_on_a_caller_connection() {
    let runtime = runtime();
    let db = ModelDelegate::<JobTransition, JobTransitionKey>::new(&runtime, &JOB_TRANSITION_MODEL);
    runtime
        .with_connection(|conn| {
            db.create(transition(7, 1, "queued"))
                .run_in_tx(conn)
                .unwrap();
            db.upsert(transition(7, 1, "running"))
                .run_in_tx(conn)
                .unwrap();
            let row = db
                .find_unique(JobTransitionKey::new(7, 1))
                .run_in_tx(conn)
                .unwrap()
                .expect("row");
            assert_eq!(row.state, "running");
            db.delete(JobTransitionKey::new(7, 1))
                .run_in_tx(conn)
                .unwrap();
            assert!(
                db.find_unique(JobTransitionKey::new(7, 1))
                    .run_in_tx(conn)
                    .unwrap()
                    .is_none()
            );
            Ok(())
        })
        .unwrap();
}

#[test]
fn composite_key_refusals_and_single_id_regression() {
    let runtime = runtime();
    let db = ModelDelegate::<JobTransition, JobTransitionKey>::new(&runtime, &JOB_TRANSITION_MODEL);
    db.create(transition(5, 1, "queued")).run().expect("create");

    // The composite PRIMARY KEY refuses a duplicate (5, 1)...
    assert!(db.create(transition(5, 1, "again")).run().is_err());
    // ...while the same job under another seq is a different row.
    db.create(transition(5, 2, "again"))
        .run()
        .expect("create (5, 2)");

    // A key that matches no row is refused, and changes nothing.
    assert!(db.delete(JobTransitionKey::new(5, 9)).run().is_err());
    assert!(
        db.update(JobTransitionKey::new(5, 9))
            .set(UpdateJobTransitionInput {
                state: Some("x".to_owned()),
                ..Default::default()
            })
            .run()
            .is_err()
    );
    assert_eq!(rows(&runtime).len(), 2);

    // Single `@id` model: unchanged scalar key.
    let plain = ModelDelegate::<Plain, i64>::new(&runtime, &PLAIN_MODEL);
    plain
        .create(CreatePlainInput {
            id: 9,
            label: "x".to_owned(),
        })
        .run()
        .expect("create plain");
    assert!(plain.find_unique(9).run().expect("find").is_some());
    assert!(plain.find_unique(10).run().expect("find").is_none());
}
