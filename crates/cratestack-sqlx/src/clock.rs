//! The database's clock, for a value that must come from one clock shared by
//! every replica rather than from the worker's own (cratestack#1418).
//!
//! `@default(now())` is the **application's** clock (`DateTime::now()` in the
//! generated insert); `@default(clock_timestamp())` with
//! `functions = ["clock_timestamp"]` is the database's, filled by Postgres.
//! These methods read the database's clock into Rust.
//!
//! ## Which clock
//!
//! - [`Tx::now`] / [`SqlxRuntime::now`]: `clock_timestamp()`, the actual
//!   time of the call. It moves between statements of one transaction. Use
//!   it to **stamp** something (a signing time, a lease expiry): the stamp is
//!   later than any commit the statements before it waited for.
//! - [`Tx::transaction_now`]: `transaction_timestamp()`, the same value for
//!   the whole transaction (the time of its first statement). Use it when
//!   several rows must carry one identical time, or to compare against
//!   columns written with `now()` in the same transaction. It can precede a
//!   commit this transaction waited for, so do not use it to order events.
//!
//! Both are read from Postgres, so they are one clock for every replica; the
//! cost is one round trip. Inside a transaction, read the clock after taking
//! row locks if the stamp must order after the writers that held them.

use cratestack_core::{CratestackError, DateTime};

use crate::descriptor::SqlxRuntime;
use crate::error::cratestack_error_from_sqlx;
use crate::sqlx;
use crate::transaction::Tx;

impl Tx {
    /// The database's `clock_timestamp()` on this transaction's connection.
    /// See the module docs for when to prefer [`Self::transaction_now`].
    pub async fn now(&mut self) -> Result<DateTime, CratestackError> {
        sqlx::query_scalar::<_, DateTime>("SELECT clock_timestamp()")
            .fetch_one(&mut *self.0)
            .await
            .map_err(cratestack_error_from_sqlx)
    }

    /// The database's `transaction_timestamp()`: the same instant for every
    /// call in this transaction. See the module docs.
    pub async fn transaction_now(&mut self) -> Result<DateTime, CratestackError> {
        sqlx::query_scalar::<_, DateTime>("SELECT transaction_timestamp()")
            .fetch_one(&mut *self.0)
            .await
            .map_err(cratestack_error_from_sqlx)
    }
}

impl SqlxRuntime {
    /// The database's `clock_timestamp()`, read on a pooled connection. Same
    /// clock as [`Tx::now`]; there is no transaction to share, so there is no
    /// `transaction_timestamp()` form here.
    pub async fn now(&self) -> Result<DateTime, CratestackError> {
        sqlx::query_scalar::<_, DateTime>("SELECT clock_timestamp()")
            .fetch_one(self.pool())
            .await
            .map_err(cratestack_error_from_sqlx)
    }
}
