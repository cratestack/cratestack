//! Transaction-scoped Postgres advisory locks on [`Tx`] (cratestack#1442).
//!
//! `db.transaction(async |tx| ..)` hands the body a [`Tx`]; the methods here
//! run `pg_advisory_xact_lock` / `pg_try_advisory_xact_lock` on **that
//! transaction's own connection**, never on the pool. That is the whole
//! point: a lock taken through a pooled builder would run on some other
//! connection, in its own implicit transaction, and be released before the
//! statement returned. A transaction-level lock is released only by
//! `COMMIT` or `ROLLBACK` of the transaction that took it (there is
//! deliberately no unlock, and a session-level lock is never offered here,
//! so a pooled connection can never carry a lock back to the pool).
//!
//! ## Lock-ordering guidance (the API does not hide it)
//!
//! [`Tx::advisory_xact_lock`] **waits, with no timeout of its own**, until
//! every other holder of the key commits or rolls back. Postgres detects a
//! deadlock between advisory locks like any other and aborts one victim
//! (`40P01`), but it cannot tell you the order was wrong, only that two
//! transactions disagreed on it. So:
//!
//! - Take every lock a transaction needs **before its first write** and in
//!   one global order (sort by key, or fix a per-kind order), the same
//!   discipline as `SELECT .. FOR UPDATE` on several rows.
//! - Advisory locks are **not** ordered against row locks: a transaction
//!   that holds a row lock and then waits on an advisory key can deadlock
//!   with one that does the reverse. Pick one order (advisory first) and
//!   keep to it, including in SQL triggers that take the matching key.
//! - Prefer [`Tx::try_advisory_xact_lock`] when "someone else is already
//!   doing this" is an acceptable answer: it never waits, so it cannot
//!   deadlock. Bound a blocking wait with `SET LOCAL lock_timeout`.
//! - The key space is one flat, database-wide namespace shared with every
//!   other user of advisory locks (including your own triggers and other
//!   libraries). Two unrelated features picking the same `i64` serialise
//!   each other silently; derive keys with [`Tx::advisory_key`] from a
//!   namespaced string rather than hand-picking small integers.
//! - Re-locking a key this transaction already holds succeeds at once (the
//!   lock is counted, and all counts go at the transaction's end).
//! - Inside an `@isolation` procedure, `db.transaction` is a `SAVEPOINT` of
//!   the procedure's transaction: the lock then lives until the *outer*
//!   transaction ends (or until the savepoint is rolled back, for a lock
//!   taken inside it).
//!
//! An `Err` from these methods (including a deadlock victim) leaves the
//! transaction aborted; return it from the body so `db.transaction` rolls
//! back.

use cratestack_core::CratestackError;

use crate::error::cratestack_error_from_sqlx;
use crate::sqlx;
use crate::transaction::Tx;

/// A Postgres advisory-lock key: one `bigint`, or two `int4`.
///
/// The two forms are **different key spaces** in Postgres: `Pair(1, 2)` does
/// not conflict with `Single(_)` of any value. A lock and the SQL (trigger,
/// function) that must agree with it have to use the same form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AdvisoryKey {
    /// `pg_advisory_xact_lock(bigint)`.
    Single(i64),
    /// `pg_advisory_xact_lock(int4, int4)`.
    Pair(i32, i32),
}

impl From<i64> for AdvisoryKey {
    fn from(key: i64) -> Self {
        Self::Single(key)
    }
}

impl From<(i32, i32)> for AdvisoryKey {
    fn from((a, b): (i32, i32)) -> Self {
        Self::Pair(a, b)
    }
}

impl Tx {
    /// Take the transaction-level advisory lock `key`, waiting until it is
    /// free. Held until this transaction commits or rolls back. Read the
    /// module's lock-ordering guidance first: this call can wait forever
    /// and can deadlock.
    pub async fn advisory_xact_lock(
        &mut self,
        key: impl Into<AdvisoryKey>,
    ) -> Result<(), CratestackError> {
        let result = match key.into() {
            AdvisoryKey::Single(k) => {
                sqlx::query("SELECT pg_advisory_xact_lock($1)")
                    .bind(k)
                    .execute(&mut *self.0)
                    .await
            }
            AdvisoryKey::Pair(a, b) => {
                sqlx::query("SELECT pg_advisory_xact_lock($1, $2)")
                    .bind(a)
                    .bind(b)
                    .execute(&mut *self.0)
                    .await
            }
        };
        result.map(|_| ()).map_err(cratestack_error_from_sqlx)
    }

    /// Try to take the transaction-level advisory lock `key` without
    /// waiting: `true` if this transaction now holds it (including when it
    /// already did), `false` if another transaction holds it. Never
    /// blocks, so it cannot deadlock. A `false` takes nothing, so there is
    /// nothing to release.
    pub async fn try_advisory_xact_lock(
        &mut self,
        key: impl Into<AdvisoryKey>,
    ) -> Result<bool, CratestackError> {
        let result = match key.into() {
            AdvisoryKey::Single(k) => {
                sqlx::query_scalar::<_, bool>("SELECT pg_try_advisory_xact_lock($1)")
                    .bind(k)
                    .fetch_one(&mut *self.0)
                    .await
            }
            AdvisoryKey::Pair(a, b) => {
                sqlx::query_scalar::<_, bool>("SELECT pg_try_advisory_xact_lock($1, $2)")
                    .bind(a)
                    .bind(b)
                    .fetch_one(&mut *self.0)
                    .await
            }
        };
        result.map_err(cratestack_error_from_sqlx)
    }

    /// The key `hashtextextended(text, seed)` returns for `text`, as a
    /// single-`bigint` [`AdvisoryKey`], so an application lock agrees with a
    /// trigger that runs `pg_advisory_xact_lock(hashtextextended('x:' || id, 0))`.
    ///
    /// It is computed **by the database** (`SELECT hashtextextended($1, $2)`
    /// on this transaction's connection) rather than re-implemented in Rust:
    /// the function is an internal Postgres hash (`hash_any_extended` over the
    /// text's bytes in the database encoding) that is not a documented
    /// contract, so a Rust copy could drift from the server it runs against,
    /// and equality with the in-database call is the only thing that matters
    /// here. The cost is one round trip inside the transaction. Needs
    /// Postgres 11 or newer.
    pub async fn advisory_key(
        &mut self,
        text: &str,
        seed: i64,
    ) -> Result<AdvisoryKey, CratestackError> {
        sqlx::query_scalar::<_, i64>("SELECT hashtextextended($1, $2)")
            .bind(text)
            .bind(seed)
            .fetch_one(&mut *self.0)
            .await
            .map(AdvisoryKey::Single)
            .map_err(cratestack_error_from_sqlx)
    }
}
