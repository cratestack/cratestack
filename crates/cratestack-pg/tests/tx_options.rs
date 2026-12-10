//! `db.transaction_with(..)`, `tx.savepoint(..)` and
//! `db.transaction_with_retry(..)` (cratestack#1444) against a real
//! Postgres. They skip without a database like every other PG test here.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use cratestack::include_server_schema;
use cratestack::sqlx::{self, query, query_scalar};
use cratestack::{CratestackError, Isolation, RetryPolicy, TxOptions};

include_server_schema!(
    "tests/fixtures/banking_transaction_combinator.cstack",
    db = Postgres
);

mod support;

use support::pg;

const LOCK_KEY: i64 = 0x1444_0001;

async fn show(tx: &mut cratestack::Tx, name: &str) -> String {
    query_scalar(sqlx::AssertSqlSafe(format!("SHOW {name}")))
        .fetch_one(&mut ***tx)
        .await
        .expect("show")
}

#[tokio::test]
async fn options_set_level_mode_and_timeouts_and_reset_them_at_the_end() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let db = cratestack_schema::Cratestack::builder(test_pg.pool.clone()).build();

    let seen = db
        .transaction_with(
            TxOptions::new()
                .isolation(Isolation::RepeatableRead)
                .read_only()
                .lock_timeout(Duration::from_secs(5))
                .statement_timeout(Duration::from_millis(30_500)),
            async |tx| {
                Ok::<_, CratestackError>((
                    tx.isolation_level().await?,
                    show(tx, "transaction_read_only").await,
                    show(tx, "lock_timeout").await,
                    show(tx, "statement_timeout").await,
                ))
            },
        )
        .await
        .expect("tx");
    assert_eq!(
        seen,
        (
            Isolation::RepeatableRead,
            "on".into(),
            "5s".into(),
            "30500ms".into()
        )
    );

    // The pool holds at most two connections; whichever one this lands on,
    // the timeouts and the mode of the previous transaction are gone.
    for _ in 0..3 {
        let after = db
            .transaction(async |tx| {
                Ok::<_, CratestackError>((
                    show(tx, "lock_timeout").await,
                    show(tx, "statement_timeout").await,
                    show(tx, "transaction_read_only").await,
                ))
            })
            .await
            .expect("tx");
        assert_eq!(after, ("0".into(), "0".into(), "off".into()));
    }
}

#[tokio::test]
async fn read_only_refuses_a_write_and_the_level_assertion_is_typed() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let db = cratestack_schema::Cratestack::builder(test_pg.pool.clone()).build();

    let write = db
        .transaction_with(TxOptions::new().read_only(), async |tx| {
            query("CREATE TEMP TABLE tx_options_ro (id int)")
                .execute(&mut ***tx)
                .await
                .map_err(cratestack::cratestack_error_from_sqlx)?;
            Ok::<_, CratestackError>(())
        })
        .await
        .expect_err("a write in a read-only transaction");
    assert_eq!(write.db_sqlstate(), Some("25006"));

    // Default level is READ COMMITTED: asserting it passes, asserting the
    // stricter level fails before the body runs.
    db.transaction_with(
        TxOptions::new().expect_isolation(Isolation::ReadCommitted),
        async |_| Ok::<_, CratestackError>(()),
    )
    .await
    .expect("expected level");
    let ran = AtomicU32::new(0);
    let wrong = db
        .transaction_with(
            TxOptions::new().expect_isolation(Isolation::Serializable),
            async |_| {
                ran.fetch_add(1, Ordering::SeqCst);
                Ok::<_, CratestackError>(())
            },
        )
        .await
        .expect_err("wrong level");
    assert!(
        matches!(&wrong, CratestackError::Internal(m) if m.contains("READ COMMITTED") && m.contains("SERIALIZABLE"))
    );
    assert_eq!(ran.load(Ordering::SeqCst), 0, "body must not run");
}

#[tokio::test]
async fn lock_timeout_and_statement_timeout_fail_with_their_sqlstates() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let db = cratestack_schema::Cratestack::builder(test_pg.pool.clone()).build();

    let (held_tx, held_rx) = tokio::sync::oneshot::channel::<()>();
    let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();
    let holder = db.transaction(async |tx| {
        tx.advisory_xact_lock(LOCK_KEY).await?;
        held_tx.send(()).expect("held");
        done_rx.await.expect("done");
        Ok::<_, CratestackError>(())
    });
    let waiter = db.transaction_with(
        TxOptions::new().lock_timeout(Duration::from_millis(200)),
        async |tx| {
            held_rx.await.expect("holder holds");
            let result = tx.advisory_xact_lock(LOCK_KEY).await;
            done_tx.send(()).expect("signal");
            result
        },
    );
    let (holder, waiter) = tokio::join!(holder, waiter);
    holder.expect("holder");
    assert_eq!(waiter.expect_err("lock wait").db_sqlstate(), Some("55P03"));

    let slow = db
        .transaction_with(
            TxOptions::new().statement_timeout(Duration::from_millis(100)),
            async |tx| {
                query("SELECT pg_sleep(5)")
                    .execute(&mut ***tx)
                    .await
                    .map_err(cratestack::cratestack_error_from_sqlx)?;
                Ok::<_, CratestackError>(())
            },
        )
        .await
        .expect_err("statement timeout");
    assert_eq!(slow.db_sqlstate(), Some("57014"));
}

#[tokio::test]
async fn savepoint_rolls_back_only_its_own_work_and_nests() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let db = cratestack_schema::Cratestack::builder(test_pg.pool.clone()).build();

    let rows: Vec<i32> = db
        .transaction(async |tx| {
            query("CREATE TEMP TABLE tx_options_sp (id int PRIMARY KEY) ON COMMIT DROP")
                .execute(&mut ***tx)
                .await
                .map_err(cratestack::cratestack_error_from_sqlx)?;
            query("INSERT INTO tx_options_sp VALUES (1)")
                .execute(&mut ***tx)
                .await
                .map_err(cratestack::cratestack_error_from_sqlx)?;
            // A refused unit: the insert of 2 is undone with the failure.
            let refused = tx
                .savepoint(async |sp| {
                    query("INSERT INTO tx_options_sp VALUES (2)")
                        .execute(&mut ***sp)
                        .await
                        .map_err(cratestack::cratestack_error_from_sqlx)?;
                    query("INSERT INTO tx_options_sp VALUES (1)")
                        .execute(&mut ***sp)
                        .await
                        .map_err(cratestack::cratestack_error_from_sqlx)?;
                    Ok::<_, CratestackError>(())
                })
                .await;
            assert_eq!(refused.expect_err("dup").db_sqlstate(), Some("23505"));
            // The outer transaction is still usable; nested units keep or
            // drop their own work.
            tx.savepoint(async |sp| {
                query("INSERT INTO tx_options_sp VALUES (3)")
                    .execute(&mut ***sp)
                    .await
                    .map_err(cratestack::cratestack_error_from_sqlx)?;
                let inner = sp
                    .savepoint(async |sp2| {
                        query("INSERT INTO tx_options_sp VALUES (4)")
                            .execute(&mut ***sp2)
                            .await
                            .map_err(cratestack::cratestack_error_from_sqlx)?;
                        Err::<(), _>(CratestackError::Validation("no".into()))
                    })
                    .await;
                assert!(inner.is_err());
                Ok::<_, CratestackError>(())
            })
            .await?;
            query_scalar("SELECT id FROM tx_options_sp ORDER BY id")
                .fetch_all(&mut ***tx)
                .await
                .map_err(cratestack::cratestack_error_from_sqlx)
        })
        .await
        .expect("tx");
    assert_eq!(rows, vec![1, 3]);
}

#[tokio::test]
async fn retry_reruns_on_a_real_serialization_failure_and_only_then() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let pool = test_pg.pool.clone();
    query("CREATE TABLE IF NOT EXISTS tx_options_counter (id int PRIMARY KEY, n int NOT NULL)")
        .execute(&pool)
        .await
        .expect("table");
    query("INSERT INTO tx_options_counter VALUES (1, 0) ON CONFLICT (id) DO UPDATE SET n = 0")
        .execute(&pool)
        .await
        .expect("seed");
    let db = cratestack_schema::Cratestack::builder(pool.clone()).build();
    let attempts = AtomicU32::new(0);

    // Attempt 1 takes its snapshot, then a concurrent writer commits a change
    // to the same row: the update fails with 40001. Attempt 2 succeeds.
    let value = db
        .transaction_with_retry(
            TxOptions::new().isolation(Isolation::RepeatableRead),
            RetryPolicy::serialization_failures(3).backoff(Duration::from_millis(1)),
            async |tx| {
                let attempt = attempts.fetch_add(1, Ordering::SeqCst) + 1;
                query_scalar::<_, i32>("SELECT n FROM tx_options_counter WHERE id = 1")
                    .fetch_one(&mut ***tx)
                    .await
                    .map_err(cratestack::cratestack_error_from_sqlx)?;
                if attempt == 1 {
                    query("UPDATE tx_options_counter SET n = n + 10 WHERE id = 1")
                        .execute(&pool)
                        .await
                        .expect("concurrent writer");
                }
                query_scalar::<_, i32>(
                    "UPDATE tx_options_counter SET n = n + 1 WHERE id = 1 RETURNING n",
                )
                .fetch_one(&mut ***tx)
                .await
                .map_err(cratestack::cratestack_error_from_sqlx)
            },
        )
        .await
        .expect("retried to success");
    assert_eq!((attempts.load(Ordering::SeqCst), value), (2, 11));

    // `none()` surfaces the same failure after one attempt.
    attempts.store(0, Ordering::SeqCst);
    let failed = db
        .transaction_with_retry(
            TxOptions::new().isolation(Isolation::RepeatableRead),
            RetryPolicy::none(),
            async |tx| {
                attempts.fetch_add(1, Ordering::SeqCst);
                query_scalar::<_, i32>("SELECT n FROM tx_options_counter WHERE id = 1")
                    .fetch_one(&mut ***tx)
                    .await
                    .map_err(cratestack::cratestack_error_from_sqlx)?;
                query("UPDATE tx_options_counter SET n = n + 10 WHERE id = 1")
                    .execute(&pool)
                    .await
                    .expect("concurrent writer");
                query("UPDATE tx_options_counter SET n = n + 1 WHERE id = 1")
                    .execute(&mut ***tx)
                    .await
                    .map_err(cratestack::cratestack_error_from_sqlx)?;
                Ok::<_, CratestackError>(())
            },
        )
        .await
        .expect_err("no retry");
    assert_eq!(failed.db_sqlstate(), Some("40001"));
    assert_eq!(attempts.load(Ordering::SeqCst), 1);

    // Another SQLSTATE is not retried even with attempts left, and a
    // retriable one stops at the bound.
    attempts.store(0, Ordering::SeqCst);
    let dup = db
        .transaction_with_retry(
            TxOptions::new(),
            RetryPolicy::serialization_failures(5),
            async |tx| {
                attempts.fetch_add(1, Ordering::SeqCst);
                query("INSERT INTO tx_options_counter VALUES (1, 0)")
                    .execute(&mut ***tx)
                    .await
                    .map_err(cratestack::cratestack_error_from_sqlx)?;
                Ok::<_, CratestackError>(())
            },
        )
        .await
        .expect_err("unique violation");
    assert_eq!(dup.db_sqlstate(), Some("23505"));
    assert_eq!(attempts.load(Ordering::SeqCst), 1);

    attempts.store(0, Ordering::SeqCst);
    let always = db
        .transaction_with_retry(
            TxOptions::new(),
            RetryPolicy::on(3, ["P0001"]).backoff(Duration::ZERO),
            async |tx| {
                attempts.fetch_add(1, Ordering::SeqCst);
                query("DO $$ BEGIN RAISE EXCEPTION 'again'; END $$")
                    .execute(&mut ***tx)
                    .await
                    .map_err(cratestack::cratestack_error_from_sqlx)?;
                Ok::<_, CratestackError>(())
            },
        )
        .await
        .expect_err("bounded");
    assert_eq!(always.db_sqlstate(), Some("P0001"));
    assert_eq!(attempts.load(Ordering::SeqCst), 3);
}
