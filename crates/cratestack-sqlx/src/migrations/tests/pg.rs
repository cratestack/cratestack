//! The runner's lock and newer-database refusal against a real Postgres.
//! Skipped without a database unless `CRATESTACK_REQUIRE_DB` is set (see
//! `tests_bigint::pg_support`). One test, one container: scenarios share the
//! `cratestack_migrations` table and run in sequence.

use super::*;
use crate::sqlx::PgPool;
use crate::tests_bigint::pg_support::connect_or_skip;

async fn reset(pool: &PgPool) {
    sqlx::raw_sql("DROP TABLE IF EXISTS cratestack_migrations, ml_one, ml_pre")
        .execute(pool)
        .await
        .expect("reset");
}

async fn count(pool: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql)
        .fetch_one(pool)
        .await
        .expect("count")
}

/// The lock is free: nothing holds [`MIGRATION_LOCK_KEY`].
async fn assert_lock_free(pool: &PgPool) {
    let mut conn = pool.acquire().await.expect("acquire");
    let got: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock($1)")
        .bind(MIGRATION_LOCK_KEY)
        .fetch_one(&mut *conn)
        .await
        .expect("try lock");
    assert!(got, "the advisory lock is still held");
    sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(MIGRATION_LOCK_KEY)
        .execute(&mut *conn)
        .await
        .expect("unlock");
}

#[tokio::test]
async fn migration_runner_lock_and_refusal_against_postgres() {
    let Some(pg) = connect_or_skip().await else {
        eprintln!("skipped: no database (set CRATESTACK_USE_TESTCONTAINERS=1 to run)");
        return;
    };
    let pool = &pg.pool;

    // Two concurrent appliers: the second waits, then finds it Applied.
    reset(pool).await;
    let slow = vec![migration(
        "20260101000000_one",
        "SELECT pg_sleep(1); CREATE TABLE ml_one (id INT PRIMARY KEY);",
    )];
    let (a, b) = tokio::join!(apply_pending(pool, &slow), apply_pending(pool, &slow));
    let (a, b) = (a.expect("first apply"), b.expect("second apply"));
    assert_eq!(a.len() + b.len(), 1, "applied once in total: {a:?} {b:?}");
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM cratestack_migrations").await,
        1
    );
    assert_lock_free(pool).await;

    // The database is ahead: an applied id this binary does not ship.
    sqlx::query(
        "INSERT INTO cratestack_migrations (id, description, checksum) VALUES ($1, 'x', $2)",
    )
    .bind("20300101000000_from_the_future")
    .bind(&[0u8; 32][..])
    .execute(pool)
    .await
    .expect("insert");
    let states = status(pool, &slow).await.expect("status");
    assert_eq!(states[0].status, MigrationStatus::Applied);
    assert_eq!(states[1].id, "20300101000000_from_the_future");
    assert_eq!(states[1].status, MigrationStatus::Ahead);
    let mut more = slow.clone();
    more.push(migration(
        "20260102000000_two",
        "CREATE TABLE ml_pre (id INT);",
    ));
    let error = apply_pending(pool, &more).await.expect_err("must refuse");
    assert_eq!(
        error
            .public_details()
            .and_then(|d| d["code"].as_str().map(str::to_owned)),
        Some(DATABASE_AHEAD_CODE.to_owned()),
        "{error:?}"
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM pg_tables WHERE tablename = 'ml_pre'"
        )
        .await,
        0
    );
    assert_lock_free(pool).await;

    // A baseline marker has no file in the binary and is not "ahead".
    reset(pool).await;
    ensure_migrations_table(pool).await.expect("table");
    sqlx::query(
        "INSERT INTO cratestack_migrations (id, description, checksum) VALUES ($1, $2, $3)",
    )
    .bind(baseline_migration_id("20260101000000"))
    .bind(format!(
        "{BASELINE_DESCRIPTION_PREFIX} adopted 1 existing table(s)"
    ))
    .bind(&[0u8; 32][..])
    .execute(pool)
    .await
    .expect("insert baseline");
    let post = [migration(
        "20260102000000_post",
        "CREATE TABLE ml_pre (id INT);",
    )];
    let states = status(pool, &post).await.expect("status");
    assert_eq!(states.len(), 1, "{states:?}");
    assert_eq!(states[0].status, MigrationStatus::Pending);
    assert_eq!(
        apply_pending(pool, &post)
            .await
            .expect("post-baseline apply")
            .len(),
        1
    );
    // The same id without the description prefix is still ahead.
    sqlx::query("UPDATE cratestack_migrations SET description = 'x' WHERE id LIKE '%_baseline'")
        .execute(pool)
        .await
        .expect("update");
    assert!(apply_pending(pool, &post).await.is_err());

    // A failing `up` rolls back `up_pre` with it and leaves no lock behind.
    reset(pool).await;
    let mut broken = migration("20260103000000_broken", "SELECT 1/0;");
    broken.up_pre = Some("CREATE TABLE ml_pre (id INT);".to_owned());
    apply_pending(pool, &[broken]).await.expect_err("up fails");
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM pg_tables WHERE tablename = 'ml_pre'"
        )
        .await,
        0
    );
    assert_lock_free(pool).await;
    let fixed = [migration(
        "20260103000000_broken",
        "CREATE TABLE ml_pre (id INT);",
    )];
    let retry = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        apply_pending(pool, &fixed),
    )
    .await
    .expect("the retry hung on a leaked lock")
    .expect("retry");
    assert_eq!(retry.len(), 1);
    reset(pool).await;
}
