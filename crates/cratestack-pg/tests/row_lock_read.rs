//! `.lock(Lock::..)` on `find_unique` / `find_many` and `tx.now()`
//! (cratestack#1418), against a real Postgres (skipped without one, like every
//! other PG test here). "B waits for A" is proven by observing B as an
//! ungranted lock in `pg_locks` before A commits, never by sleeping and
//! hoping; "B does not wait" by B finishing while A still holds its lock.

use std::time::Duration;

use cratestack::include_server_schema;
use cratestack::sqlx::{Connection, PgConnection, PgPool, query, query_scalar};
use cratestack::{CratestackContext, CratestackError, Lock, Value};
use tokio::sync::oneshot;

include_server_schema!(
    "tests/fixtures/banking_transaction_combinator.cstack",
    db = Postgres
);

mod support;

use support::pg;

fn operator() -> CratestackContext {
    CratestackContext::authenticated([("id".to_owned(), Value::Int(1))])
}

async fn reset(pool: &PgPool) {
    query("DROP TABLE IF EXISTS transaction_notes, transaction_widgets CASCADE")
        .execute(pool)
        .await
        .expect("drop");
    query("CREATE TABLE transaction_widgets (id BIGINT PRIMARY KEY, label TEXT NOT NULL)")
        .execute(pool)
        .await
        .expect("create widgets");
    query("INSERT INTO transaction_widgets VALUES (1, 'one'), (2, 'two')")
        .execute(pool)
        .await
        .expect("seed");
}

async fn waiting_row_locks(observer: &mut PgConnection) -> i64 {
    query_scalar(
        "SELECT count(*) FROM pg_locks \
         WHERE locktype IN ('transactionid', 'tuple') AND NOT granted",
    )
    .fetch_one(observer)
    .await
    .expect("observe pg_locks")
}

fn rename(label: &str) -> cratestack_schema::UpdateTransactionWidgetInput {
    cratestack_schema::UpdateTransactionWidgetInput {
        label: Some(label.to_owned()),
    }
}

/// What a second transaction does to widget 1 while the first holds a lock.
#[derive(Clone, Copy)]
enum Contender {
    UpdateLabel,
    Delete,
    Lock(Lock),
}

/// Run a holder of `hold` on widget 1 against one contender. Returns whether
/// the contender had to wait for the holder (it appears ungranted in
/// `pg_locks`, or, if it never does, finishes before the holder is released).
/// `None` when there is no Postgres to run against (the test is skipped).
async fn contend(hold: Lock, contender: Contender) -> Option<bool> {
    let _guard = pg::serial_guard().await;
    let test_pg = pg::connect_or_skip().await?;
    reset(&test_pg.pool).await;
    let db = cratestack_schema::Cratestack::builder(test_pg.pool.clone()).build();
    let mut observer = PgConnection::connect(&test_pg.url).await.expect("observer");
    let ctx = operator();

    let (held_tx, held_rx) = oneshot::channel::<()>();
    let (release_tx, release_rx) = oneshot::channel::<()>();

    let holder = db.transaction(async |tx| {
        let row = db
            .transaction_widget()
            .find_unique(1)
            .lock(hold)
            .run_in_tx(tx, &ctx)
            .await?;
        assert_eq!(row.expect("row 1 exists").label, "one");
        held_tx.send(()).expect("signal held");
        release_rx.await.expect("release");
        Ok::<_, CratestackError>(())
    });
    let other = async {
        held_rx.await.expect("holder holds");
        db.transaction(async |tx| {
            match contender {
                Contender::UpdateLabel => {
                    db.transaction_widget()
                        .update(1)
                        .set(rename("changed"))
                        .run_in_tx(tx, &ctx)
                        .await?;
                }
                Contender::Delete => {
                    db.transaction_widget()
                        .delete(1)
                        .run_in_tx(tx, &ctx)
                        .await?;
                }
                Contender::Lock(mode) => {
                    db.transaction_widget()
                        .find_unique(1)
                        .lock(mode)
                        .run_in_tx(tx, &ctx)
                        .await?;
                }
            }
            Ok::<_, CratestackError>(())
        })
        .await
    };
    let controller = async {
        // Either the contender shows up as waiting, or it is done within 2s
        // without ever waiting.
        let mut waited = false;
        for _ in 0..40 {
            if waiting_row_locks(&mut observer).await > 0 {
                waited = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        release_tx.send(()).expect("release holder");
        waited
    };
    let (holder_result, other_result, waited) = tokio::join!(holder, other, controller);
    holder_result.expect("holder commits");
    other_result.expect("contender succeeds once it may");
    Some(waited)
}

/// Unwrap a `contend` result, or end the test when it was skipped.
macro_rules! waited {
    ($call:expr) => {
        match $call.await {
            Some(waited) => waited,
            None => return,
        }
    };
}

#[tokio::test]
async fn no_key_update_lock_makes_a_concurrent_update_wait_for_commit() {
    assert!(waited!(contend(Lock::NoKeyUpdate, Contender::UpdateLabel)));
}

#[tokio::test]
async fn key_share_lock_blocks_a_delete_but_not_a_non_key_update_or_another_key_share() {
    assert!(
        waited!(contend(Lock::KeyShare, Contender::Delete)),
        "a delete waits for a KEY SHARE holder"
    );
    assert!(
        !waited!(contend(Lock::KeyShare, Contender::UpdateLabel)),
        "a non-key update does not wait for a KEY SHARE holder"
    );
    assert!(
        !waited!(contend(Lock::KeyShare, Contender::Lock(Lock::KeyShare))),
        "another KEY SHARE does not wait"
    );
}

#[tokio::test]
async fn share_and_update_locks_block_a_non_key_update() {
    assert!(waited!(contend(Lock::Share, Contender::UpdateLabel)));
    assert!(waited!(contend(
        Lock::Update,
        Contender::Lock(Lock::KeyShare)
    )));
}

#[tokio::test]
async fn skip_locked_returns_no_row_and_nowait_fails_while_another_transaction_holds_it() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    reset(&test_pg.pool).await;
    let db = cratestack_schema::Cratestack::builder(test_pg.pool.clone()).build();
    let ctx = operator();

    db.transaction(async |holder| {
        db.transaction_widget()
            .find_unique(1)
            .lock(Lock::NoKeyUpdate)
            .run_in_tx(holder, &ctx)
            .await?;

        db.transaction(async |tx| {
            let skipped = db
                .transaction_widget()
                .find_unique(1)
                .lock(Lock::NoKeyUpdate)
                .skip_locked()
                .run_in_tx(tx, &ctx)
                .await?;
            assert!(skipped.is_none(), "the locked row is skipped");
            Ok::<_, CratestackError>(())
        })
        .await?;

        // `find_many` skips only the locked row: row 2 is still returned.
        let ids = db
            .transaction(async |tx| {
                db.transaction_widget()
                    .find_many()
                    .lock(Lock::NoKeyUpdate)
                    .skip_locked()
                    .run_in_tx(tx, &ctx)
                    .await
            })
            .await?
            .into_iter()
            .map(|widget| widget.id)
            .collect::<Vec<_>>();
        assert_eq!(ids, vec![2]);

        let nowait = db
            .transaction(async |tx| {
                db.transaction_widget()
                    .find_unique(1)
                    .lock(Lock::NoKeyUpdate)
                    .nowait()
                    .run_in_tx(tx, &ctx)
                    .await
            })
            .await
            .expect_err("NOWAIT on a held row fails");
        assert_eq!(nowait.db_sqlstate(), Some("55P03"));
        Ok::<_, CratestackError>(())
    })
    .await
    .expect("scenario");
}

#[tokio::test]
async fn a_lock_is_released_at_commit_and_the_read_policy_still_applies() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    reset(&test_pg.pool).await;
    let db = cratestack_schema::Cratestack::builder(test_pg.pool.clone()).build();
    let ctx = operator();

    // An anonymous caller is denied by `@@allow("read", auth() != null)`:
    // nothing is returned, so nothing is locked.
    let anonymous = CratestackContext::anonymous();
    let denied = db
        .transaction(async |tx| {
            let row = db
                .transaction_widget()
                .find_unique(1)
                .lock(Lock::Update)
                .run_in_tx(tx, &anonymous)
                .await?;
            let locked_by_someone_else = query_scalar::<_, i64>(
                "SELECT count(*) FROM transaction_widgets WHERE id = 1 \
                 AND xmax <> 0",
            )
            .fetch_one(&mut ***tx)
            .await
            .expect("xmax probe");
            Ok::<_, CratestackError>((row.is_none(), locked_by_someone_else))
        })
        .await
        .expect("denied read");
    assert_eq!(denied, (true, 0));

    // After the holder commits, the row can be locked again at once.
    db.transaction(async |tx| {
        db.transaction_widget()
            .find_unique(1)
            .lock(Lock::Update)
            .run_in_tx(tx, &ctx)
            .await
    })
    .await
    .expect("first");
    db.transaction(async |tx| {
        db.transaction_widget()
            .find_unique(1)
            .lock(Lock::Update)
            .nowait()
            .run_in_tx(tx, &ctx)
            .await
    })
    .await
    .expect("second, NOWAIT, succeeds because the first committed");
}

#[tokio::test]
async fn a_locked_read_on_the_bare_pool_is_refused_with_a_typed_error() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    reset(&test_pg.pool).await;
    let db = cratestack_schema::Cratestack::builder(test_pg.pool.clone()).build();
    let ctx = operator();

    let one = db
        .transaction_widget()
        .find_unique(1)
        .lock(Lock::NoKeyUpdate)
        .run(&ctx)
        .await
        .expect_err("a lock on the pool would end with the statement");
    assert!(matches!(one, CratestackError::BadRequest(_)), "{one:?}");
    let many = db
        .transaction_widget()
        .find_many()
        .for_update()
        .run(&ctx)
        .await
        .expect_err("same for find_many");
    assert!(matches!(many, CratestackError::BadRequest(_)), "{many:?}");
    let bare_wait = db
        .transaction_widget()
        .find_unique(1)
        .skip_locked()
        .run(&ctx)
        .await
        .expect_err("a wait mode needs a lock");
    assert!(matches!(bare_wait, CratestackError::BadRequest(_)));
    // The unlocked read is unchanged.
    assert!(
        db.transaction_widget()
            .find_unique(1)
            .run(&ctx)
            .await
            .expect("plain read")
            .is_some()
    );
}

#[tokio::test]
async fn preview_sql_carries_every_lock_clause() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let db = cratestack_schema::Cratestack::builder(test_pg.pool.clone()).build();
    for (mode, sql) in [
        (Lock::Update, "FOR UPDATE"),
        (Lock::NoKeyUpdate, "FOR NO KEY UPDATE"),
        (Lock::Share, "FOR SHARE"),
        (Lock::KeyShare, "FOR KEY SHARE"),
    ] {
        let unique = db.transaction_widget().find_unique(1).lock(mode);
        assert!(
            unique.preview_sql().ends_with(sql),
            "{}",
            unique.preview_sql()
        );
        let many = db.transaction_widget().find_many().lock(mode).skip_locked();
        assert!(many.preview_sql().ends_with(&format!("{sql} SKIP LOCKED")));
        assert!(
            many.preview_scoped_sql(&operator())
                .ends_with(&format!("{sql} SKIP LOCKED"))
        );
    }
}

#[tokio::test]
async fn the_database_clock_is_read_inside_and_outside_a_transaction() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let db = cratestack_schema::Cratestack::builder(test_pg.pool.clone()).build();

    let before = db.now().await.expect("db.now()");
    let pooled = db.now().await.expect("db.now()");
    let (first, second, stamp, frozen_again) = db
        .transaction(async |tx| {
            let first = tx.transaction_now().await?;
            tokio::time::sleep(Duration::from_millis(30)).await;
            let stamp = tx.now().await?;
            let second = tx.transaction_now().await?;
            let frozen_again = tx.now().await?;
            Ok::<_, CratestackError>((first, second, stamp, frozen_again))
        })
        .await
        .expect("clock reads");
    let after = db.now().await.expect("db.now()");

    assert!(
        before <= pooled && pooled <= first,
        "one database clock, moving forward"
    );
    assert!(stamp <= after);
    assert_eq!(
        first, second,
        "transaction_timestamp() is fixed for the transaction"
    );
    assert!(stamp > first, "clock_timestamp() advances inside it");
    assert!(frozen_again >= stamp);
}
