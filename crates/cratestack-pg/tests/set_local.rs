//! `tx.set_local(name, value)` on the handle `db.transaction(..)` gives
//! (cratestack#1451), against a real Postgres. Skips without a database like
//! every other PG test here.
//!
//! The "a trigger reads it" case builds a temp table and a `pg_temp` trigger
//! function inside the transaction, so nothing outlives the test.

use cratestack::CratestackError;
use cratestack::include_server_schema;
use cratestack::sqlx::{query, query_scalar};

include_server_schema!(
    "tests/fixtures/banking_transaction_combinator.cstack",
    db = Postgres
);

mod support;

use support::pg;

const SETTING: &str = "a24.status_role";

#[tokio::test]
async fn trigger_in_the_same_transaction_reads_the_setting_and_it_is_gone_after_commit() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    // One connection, so "after commit" is observed on the same session.
    let pool = test_pg.pool.clone();
    let db = cratestack_schema::Cratestack::builder(pool).build();

    let stamped = db
        .transaction(async |tx| {
            query("CREATE TEMP TABLE set_local_probe (id int, role text) ON COMMIT DROP")
                .execute(&mut ***tx)
                .await
                .expect("temp table");
            query(
                "CREATE FUNCTION pg_temp.set_local_probe_fn() RETURNS trigger AS $f$ \
                 BEGIN NEW.role := current_setting('a24.status_role', true); RETURN NEW; END \
                 $f$ LANGUAGE plpgsql",
            )
            .execute(&mut ***tx)
            .await
            .expect("function");
            query(
                "CREATE TRIGGER set_local_probe_trg BEFORE INSERT ON set_local_probe \
                 FOR EACH ROW EXECUTE FUNCTION pg_temp.set_local_probe_fn()",
            )
            .execute(&mut ***tx)
            .await
            .expect("trigger");

            tx.set_local(SETTING, "auditor").await?;
            // A value with quotes and a semicolon is data, not SQL.
            tx.set_local("a24.note", "x'; DROP TABLE y; --").await?;
            query("INSERT INTO set_local_probe (id) VALUES (1)")
                .execute(&mut ***tx)
                .await
                .expect("insert");
            let role: String = query_scalar("SELECT role FROM set_local_probe WHERE id = 1")
                .fetch_one(&mut ***tx)
                .await
                .expect("read back");
            let note: String = query_scalar("SELECT current_setting('a24.note')")
                .fetch_one(&mut ***tx)
                .await
                .expect("note");
            Ok::<_, CratestackError>((role, note))
        })
        .await
        .expect("transaction");
    assert_eq!(
        stamped.0, "auditor",
        "trigger saw the transaction-local setting"
    );
    assert_eq!(stamped.1, "x'; DROP TABLE y; --");

    // After commit the setting is gone (unset or reset to empty), on any
    // connection the pool hands out.
    let after: Option<String> =
        query_scalar("SELECT nullif(current_setting('a24.status_role', true), '')")
            .fetch_one(&test_pg.pool)
            .await
            .expect("after");
    assert_eq!(
        after, None,
        "set_config(.., true) did not leak past the commit"
    );
}

#[tokio::test]
async fn setting_is_reverted_by_rollback_and_a_built_in_setting_takes_effect() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let db = cratestack_schema::Cratestack::builder(test_pg.pool.clone()).build();

    let seen = db
        .transaction(async |tx| {
            tx.set_local("lock_timeout", "1234ms").await?;
            let v: String = query_scalar("SHOW lock_timeout")
                .fetch_one(&mut ***tx)
                .await
                .expect("show");
            Ok::<_, CratestackError>(v)
        })
        .await
        .expect("transaction");
    assert_eq!(seen, "1234ms");

    let failed = db
        .transaction(async |tx| {
            tx.set_local(SETTING, "ghost").await?;
            Err::<(), _>(CratestackError::BadRequest("abort".into()))
        })
        .await;
    assert!(failed.is_err());
    let after: Option<String> =
        query_scalar("SELECT nullif(current_setting('a24.status_role', true), '')")
            .fetch_one(&test_pg.pool)
            .await
            .expect("after rollback");
    assert_eq!(after, None, "rollback discarded the setting");
}

#[tokio::test]
async fn invalid_names_are_refused_before_any_statement_and_bad_values_are_database_errors() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let db = cratestack_schema::Cratestack::builder(test_pg.pool.clone()).build();

    let err = db
        .transaction(async |tx| tx.set_local("a'; DROP TABLE x; --", "v").await)
        .await
        .expect_err("hostile name");
    assert!(matches!(err, CratestackError::BadRequest(_)), "{err:?}");

    // Postgres validates a built-in setting's value; it is not swallowed.
    let err = db
        .transaction(async |tx| tx.set_local("lock_timeout", "not-a-duration").await)
        .await
        .expect_err("bad value");
    assert!(!matches!(err, CratestackError::BadRequest(_)), "{err:?}");
}
