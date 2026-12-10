//! `.insert_if_absent(..)` (cratestack#1376): a lock-free
//! `INSERT ... ON CONFLICT DO NOTHING RETURNING` that needs no UPDATE
//! privilege. `restricted_role_with_insert_and_select_only` runs it as
//! a role granted nothing else, and shows `.upsert(..).do_nothing()`
//! (which row-locks with `FOR UPDATE`) is refused for that same role.
//!
//! Skips quietly when neither `CRATESTACK_TEST_DATABASE_URL` nor
//! `CRATESTACK_USE_TESTCONTAINERS` is set (see `tests/support/pg.rs`).

mod support;

use std::time::Duration;

use cratestack::include_server_schema;
use cratestack::sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use cratestack::sqlx::{AssertSqlSafe, ConnectOptions, PgPool, Row, query};
use cratestack::{ConflictTarget, CratestackContext, InsertIfAbsentOutcome, Value};
use support::pg;

include_server_schema!("tests/fixtures/insert_if_absent.cstack", db = Postgres);

const BY_TOKEN: ConflictTarget = ConflictTarget::columns(&["token"]);

async fn reset_schema(pool: &PgPool) {
    query("DROP TABLE IF EXISTS cratestack_audit, cratestack_event_outbox, nonces, audited_nonces, claims")
        .execute(pool)
        .await
        .expect("drop tables");
    query("CREATE TABLE claims (id TEXT PRIMARY KEY, note TEXT NOT NULL)")
        .execute(pool)
        .await
        .expect("create claims");
    for table in ["nonces", "audited_nonces"] {
        query(AssertSqlSafe(format!(
            "CREATE TABLE {table} (
                id UUID PRIMARY KEY,
                token TEXT NOT NULL UNIQUE,
                note TEXT NOT NULL
            )"
        )))
        .execute(pool)
        .await
        .expect("create table");
    }
}

fn operator() -> CratestackContext {
    CratestackContext::authenticated([("id".to_owned(), Value::Int(1))])
        .with_request_id("issue-1376")
}

fn nonce(token: &str, note: &str) -> cratestack_schema::CreateNonceInput {
    cratestack_schema::CreateNonceInput {
        token: token.to_owned(),
        note: note.to_owned(),
    }
}

async fn count(pool: &PgPool, table: &str) -> i64 {
    query(AssertSqlSafe(format!("SELECT count(*) AS n FROM {table}")))
        .fetch_one(pool)
        .await
        .unwrap()
        .get("n")
}

#[tokio::test]
async fn server_generated_id_with_a_unique_target() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let pool = &test_pg.pool;
    reset_schema(pool).await;
    let db = cratestack_schema::Cratestack::builder(pool.clone()).build();
    let ctx = operator();

    let first = db
        .nonce()
        .insert_if_absent(nonce("t-1", "original"))
        .on_conflict(BY_TOKEN)
        .run(&ctx)
        .await
        .expect("first call inserts");
    let InsertIfAbsentOutcome::Inserted(inserted) = first else {
        panic!("first call must be Inserted, got {first:?}");
    };
    assert_eq!(inserted.id.get_version_num(), 4, "id was server-generated");

    let second = db
        .nonce()
        .insert_if_absent(nonce("t-1", "retry"))
        .on_conflict(BY_TOKEN)
        .run(&ctx)
        .await
        .expect("a conflict is not an error");
    let InsertIfAbsentOutcome::Existing(Some(existing)) = second else {
        panic!("second call must be Existing(Some(_)), got {second:?}");
    };
    assert_eq!(existing, inserted, "the row is read back untouched");
    assert_eq!(count(pool, "nonces").await, 1);

    // The scoped delegate offers the same API.
    let scoped = db
        .nonce()
        .bind(ctx.clone())
        .insert_if_absent(nonce("t-2", "scoped"))
        .on_conflict(BY_TOKEN)
        .run()
        .await
        .expect("scoped insert");
    assert!(scoped.was_inserted());
}

#[tokio::test]
async fn without_read_back_reports_existing_none() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let pool = &test_pg.pool;
    reset_schema(pool).await;
    let db = cratestack_schema::Cratestack::builder(pool.clone()).build();
    let ctx = operator();

    for expected_inserted in [true, false] {
        let outcome = db
            .nonce()
            .insert_if_absent(nonce("t-1", "x"))
            .on_conflict(BY_TOKEN)
            .without_read_back()
            .run(&ctx)
            .await
            .expect("run");
        assert_eq!(outcome.was_inserted(), expected_inserted);
        if !expected_inserted {
            assert_eq!(outcome, InsertIfAbsentOutcome::Existing(None));
        }
    }
    assert_eq!(count(pool, "nonces").await, 1);
}

#[tokio::test]
async fn restricted_role_with_insert_and_select_only() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let pool = &test_pg.pool;
    reset_schema(pool).await;

    let role = "cs1376_append_only";
    query(AssertSqlSafe(format!("DROP OWNED BY {role}")))
        .execute(pool)
        .await
        .ok();
    query(AssertSqlSafe(format!("DROP ROLE IF EXISTS {role}")))
        .execute(pool)
        .await
        .unwrap();
    query(AssertSqlSafe(format!(
        "CREATE ROLE {role} LOGIN PASSWORD 'pw'"
    )))
    .execute(pool)
    .await
    .unwrap();
    query(AssertSqlSafe(format!(
        "GRANT INSERT, SELECT ON nonces, claims TO {role}"
    )))
    .execute(pool)
    .await
    .unwrap();

    let options: PgConnectOptions = test_pg.url.parse().expect("test url parses");
    let restricted = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(
            options
                .username(role)
                .password("pw")
                .disable_statement_logging(),
        )
        .await
        .expect("connect as the restricted role");
    let db = cratestack_schema::Cratestack::builder(restricted).build();
    let ctx = operator();

    let first = db
        .nonce()
        .insert_if_absent(nonce("t-1", "original"))
        .on_conflict(BY_TOKEN)
        .run(&ctx)
        .await
        .expect("INSERT privilege is enough to insert");
    assert!(first.was_inserted());
    let second = db
        .nonce()
        .insert_if_absent(nonce("t-1", "retry"))
        .on_conflict(BY_TOKEN)
        .run(&ctx)
        .await
        .expect("INSERT + SELECT is enough to read the conflict back");
    assert_eq!(
        second.into_record().map(|row| row.note),
        Some("original".to_owned())
    );

    // Primary-key target on a client-supplied id, same role.
    let claim = |note: &str| cratestack_schema::CreateClaimInput {
        id: "c-1".into(),
        note: note.into(),
    };
    assert!(
        db.claim()
            .insert_if_absent(claim("first"))
            .run(&ctx)
            .await
            .unwrap()
            .was_inserted()
    );
    let again = db.claim().insert_if_absent(claim("again")).run(&ctx).await;
    assert_eq!(
        again.unwrap().into_record().map(|row| row.note),
        Some("first".to_owned())
    );

    // The locked variant needs UPDATE for its `SELECT ... FOR UPDATE`.
    let locked = db
        .claim()
        .upsert(claim("again"))
        .do_nothing()
        .run(&ctx)
        .await;
    let error = locked.expect_err("FOR UPDATE is refused without UPDATE privilege");
    // `insufficient_privilege`. The typed error's Debug redacts the server
    // text (#1429), so assert on the SQLSTATE, not the message.
    match &error {
        cratestack::CratestackError::DatabaseTyped(info) => {
            assert_eq!(info.sqlstate.as_deref(), Some("42501"), "{error:?}");
        }
        other => panic!("expected insufficient_privilege, got {other:?}"),
    }

    query("DROP OWNED BY cs1376_append_only")
        .execute(pool)
        .await
        .unwrap();
    query("DROP ROLE cs1376_append_only")
        .execute(pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn concurrent_calls_give_one_inserted_and_one_existing() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let pool = &test_pg.pool;
    reset_schema(pool).await;
    let db = cratestack_schema::Cratestack::builder(pool.clone()).build();
    let ctx = operator();

    // Transaction A inserts and stays open. Transaction B's INSERT then
    // has to wait for A's outcome, and skips once A commits.
    let mut tx_a = pool.begin().await.unwrap();
    let a = db
        .nonce()
        .insert_if_absent(nonce("race", "from-a"))
        .on_conflict(BY_TOKEN)
        .run_in_tx(&mut tx_a, &ctx)
        .await
        .expect("A inserts")
        .value;
    assert!(a.was_inserted());

    let db_b = db.clone();
    let ctx_b = ctx.clone();
    let b = tokio::spawn(async move {
        db_b.nonce()
            .insert_if_absent(nonce("race", "from-b"))
            .on_conflict(BY_TOKEN)
            .run(&ctx_b)
            .await
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!b.is_finished(), "B waits on A's uncommitted row");
    tx_a.commit().await.unwrap();

    let b = b.await.unwrap().expect("the loser does not error");
    assert_eq!(
        b.into_record().map(|row| row.note),
        Some("from-a".to_owned()),
        "B reads back the row A committed"
    );
    assert_eq!(count(pool, "nonces").await, 1);
}

#[tokio::test]
async fn audit_and_outbox_only_on_the_inserted_branch() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let pool = &test_pg.pool;
    reset_schema(pool).await;
    let db = cratestack_schema::Cratestack::builder(pool.clone()).build();
    let ctx = operator();

    for expected_inserted in [true, false] {
        let outcome = db
            .audited_nonce()
            .insert_if_absent(cratestack_schema::CreateAuditedNonceInput {
                token: "a-1".into(),
                note: "n".into(),
            })
            .on_conflict(BY_TOKEN)
            .run(&ctx)
            .await
            .expect("run");
        assert_eq!(outcome.was_inserted(), expected_inserted);
    }
    for (table, expected) in [
        ("cratestack_audit", "create"),
        ("cratestack_event_outbox", "created"),
    ] {
        let ops: Vec<String> = query(AssertSqlSafe(format!(
            "SELECT operation FROM {table} WHERE model = 'AuditedNonce'"
        )))
        .fetch_all(pool)
        .await
        .unwrap()
        .into_iter()
        .map(|r| r.get("operation"))
        .collect();
        assert_eq!(ops, vec![expected.to_owned()], "{table}");
    }
}
