//! Targetless, expression-index and INSERT-only shapes (cratestack#1443),
//! run as a role granted INSERT on the table and nothing else: no
//! SELECT, so no read-back and no `RETURNING`.
//!
//! Skips quietly when no test database is configured (see
//! `tests/support/pg.rs`).

mod support;

use cratestack::include_server_schema;
use cratestack::sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use cratestack::sqlx::{AssertSqlSafe, ConnectOptions, PgPool, Row, query};
use cratestack::{ConflictTarget, CratestackContext, InsertIfAbsentOutcome, Value};
use support::pg;

include_server_schema!(
    "tests/fixtures/insert_if_absent_shapes.cstack",
    db = Postgres
);

const ROLE: &str = "cs1443_insert_only";

async fn reset_schema(pool: &PgPool) {
    query("DROP TABLE IF EXISTS cratestack_audit, cratestack_event_outbox, outboxes, emittings")
        .execute(pool)
        .await
        .expect("drop tables");
    query(
        "CREATE TABLE outboxes (
            id UUID PRIMARY KEY,
            token TEXT NOT NULL UNIQUE,
            member TEXT NOT NULL,
            body TEXT NOT NULL
        )",
    )
    .execute(pool)
    .await
    .expect("create outboxes");
    query("CREATE UNIQUE INDEX outboxes_member_body ON outboxes (member, md5(body))")
        .execute(pool)
        .await
        .expect("expression index");
    query("CREATE TABLE emittings (id UUID PRIMARY KEY, body TEXT NOT NULL)")
        .execute(pool)
        .await
        .expect("create emittings");
}

fn operator() -> CratestackContext {
    CratestackContext::authenticated([("id".to_owned(), Value::Int(1))])
        .with_request_id("issue-1443")
}

fn outbox(token: &str, member: &str, body: &str) -> cratestack_schema::CreateOutboxInput {
    cratestack_schema::CreateOutboxInput {
        token: token.to_owned(),
        member: member.to_owned(),
        body: body.to_owned(),
    }
}

async fn count(pool: &PgPool) -> i64 {
    query("SELECT count(*) AS n FROM outboxes")
        .fetch_one(pool)
        .await
        .unwrap()
        .get("n")
}

async fn insert_only_pool(admin: &PgPool, url: &str) -> PgPool {
    query(AssertSqlSafe(format!("DROP OWNED BY {ROLE}")))
        .execute(admin)
        .await
        .ok();
    query(AssertSqlSafe(format!("DROP ROLE IF EXISTS {ROLE}")))
        .execute(admin)
        .await
        .unwrap();
    query(AssertSqlSafe(format!(
        "CREATE ROLE {ROLE} LOGIN PASSWORD 'pw'"
    )))
    .execute(admin)
    .await
    .unwrap();
    query(AssertSqlSafe(format!(
        "GRANT INSERT ON outboxes, emittings TO {ROLE}"
    )))
    .execute(admin)
    .await
    .unwrap();
    let options: PgConnectOptions = url.parse().expect("test url parses");
    PgPoolOptions::new()
        .max_connections(2)
        .connect_with(
            options
                .username(ROLE)
                .password("pw")
                .disable_statement_logging(),
        )
        .await
        .expect("connect as the INSERT-only role")
}

async fn drop_role(admin: &PgPool) {
    query(AssertSqlSafe(format!("DROP OWNED BY {ROLE}")))
        .execute(admin)
        .await
        .unwrap();
    query(AssertSqlSafe(format!("DROP ROLE {ROLE}")))
        .execute(admin)
        .await
        .unwrap();
}

#[tokio::test]
async fn insert_only_role_uses_every_new_shape() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let admin = &test_pg.pool;
    reset_schema(admin).await;
    let db =
        cratestack_schema::Cratestack::builder(insert_only_pool(admin, &test_pg.url).await).build();
    let ctx = operator();

    // 1. Targetless: a conflict on EITHER unique index is skipped. The
    // plain form is `INSERT ... ON CONFLICT DO NOTHING RETURNING`, and
    // RETURNING needs SELECT, so this role uses `run_without_returning`.
    let any = ConflictTarget::any();
    let run_any = |token: &str, member: &str, body: &str| {
        db.outbox()
            .insert_if_absent(outbox(token, member, body))
            .on_conflict(any)
            .run_without_returning(&ctx)
    };
    assert!(run_any("t-1", "m-1", "b-1").await.unwrap());
    assert!(!run_any("t-1", "m-2", "b-2").await.unwrap(), "same token");
    assert!(
        !run_any("t-3", "m-1", "b-1").await.unwrap(),
        "same expression"
    );
    assert!(run_any("t-4", "m-1", "b-4").await.unwrap());
    assert_eq!(count(admin).await, 2);
    let with_returning = db
        .outbox()
        .insert_if_absent(outbox("t-x", "m-x", "b-x"))
        .on_conflict(any)
        .without_read_back()
        .run(&ctx)
        .await;
    assert!(with_returning.is_err(), "RETURNING needs SELECT");

    // 2. Expression-index target: only the named index decides, so a
    // clash on the OTHER unique index (`token`) is a real error. Postgres
    // needs SELECT on the columns an inference clause names, so the role
    // gets column-level SELECT on exactly those and nothing more.
    query(AssertSqlSafe(format!(
        "GRANT SELECT (member, body) ON outboxes TO {ROLE}"
    )))
    .execute(admin)
    .await
    .unwrap();
    let by_expression = ConflictTarget::expression(&["member", "md5(body)"]);
    let run_expr = |token: &str, member: &str, body: &str| {
        db.outbox()
            .insert_if_absent(outbox(token, member, body))
            .on_conflict(by_expression)
            .run_without_returning(&ctx)
    };
    assert!(run_expr("t-5", "m-5", "b-5").await.unwrap());
    assert!(!run_expr("t-6", "m-5", "b-5").await.unwrap());
    assert!(
        run_expr("t-5", "m-9", "b-9").await.is_err(),
        "a conflict on a different index is not swallowed"
    );
    assert_eq!(count(admin).await, 3);
    let scoped_new = db
        .outbox()
        .bind(ctx.clone())
        .insert_if_absent(outbox("t-10", "m-10", "b-10"))
        .on_conflict(any)
        .run_without_returning()
        .await
        .unwrap();
    assert!(scoped_new, "scoped delegate offers the same call");
    assert_eq!(count(admin).await, 4);

    // 3. create_without_returning: plain INSERT, no RETURNING. `.create`
    // is refused for this role because RETURNING needs SELECT.
    db.outbox()
        .create_without_returning(outbox("t-7", "m-7", "b-7"))
        .run(&ctx)
        .await
        .expect("INSERT privilege alone is enough");
    assert_eq!(count(admin).await, 5);
    let duplicate = db
        .outbox()
        .create_without_returning(outbox("t-7", "m-8", "b-8"))
        .run(&ctx)
        .await;
    assert!(duplicate.is_err(), "a unique violation still errors");
    assert!(
        db.outbox()
            .create(outbox("t-8", "m-8", "b-8"))
            .run(&ctx)
            .await
            .is_err(),
        "RETURNING needs SELECT, which this role lacks"
    );
    let scoped = db.outbox().bind(ctx.clone());
    scoped
        .create_without_returning(outbox("t-9", "m-9", "b-9"))
        .run()
        .await
        .expect("scoped delegate offers the same call");
    assert_eq!(count(admin).await, 6);

    drop_role(admin).await;
}

#[tokio::test]
async fn unsupported_combinations_are_refused_before_any_write() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let pool = &test_pg.pool;
    reset_schema(pool).await;
    let db = cratestack_schema::Cratestack::builder(pool.clone()).build();
    let ctx = operator();

    // A targetless target cannot read the row back.
    let read_back = db
        .outbox()
        .insert_if_absent(outbox("t-1", "m-1", "b-1"))
        .on_conflict(ConflictTarget::any())
        .run(&ctx)
        .await;
    assert!(read_back.is_err());
    assert_eq!(count(pool).await, 0, "nothing was written");

    // On a role that may read, the targetless shape works with RETURNING.
    let inserted = db
        .outbox()
        .insert_if_absent(outbox("t-1", "m-1", "b-1"))
        .on_conflict(ConflictTarget::any())
        .without_read_back()
        .run(&ctx)
        .await
        .unwrap();
    assert!(inserted.was_inserted());
    let skipped = db
        .outbox()
        .insert_if_absent(outbox("t-1", "m-2", "b-2"))
        .on_conflict(ConflictTarget::any())
        .without_read_back()
        .run(&ctx)
        .await
        .unwrap();
    assert_eq!(skipped, InsertIfAbsentOutcome::Existing(None));

    // Upserts probe by plain columns, so they refuse these targets.
    // (Outbox has a server-generated id, so exercise the validator.)
    assert!(ConflictTarget::any().validate_for_upsert().is_err());

    // A created-event model records the row, so the no-RETURNING write refuses it.
    let emitting = db
        .emitting()
        .create_without_returning(cratestack_schema::CreateEmittingInput {
            body: "x".to_owned(),
        })
        .run(&ctx)
        .await;
    assert!(emitting.is_err());
}
