//! Per-transaction options for `db.transaction_with(..)` (cratestack#1444):
//! the isolation level, read-only, `lock_timeout` and `statement_timeout`,
//! and an assertion on the level the body actually runs at.
//!
//! Everything is applied on the transaction's own connection, right after
//! `BEGIN`: `SET TRANSACTION ISOLATION LEVEL .., READ ONLY` and
//! `set_config('lock_timeout' | 'statement_timeout', .., true)`. The timeouts
//! are transaction-local (`SET LOCAL`), so they are reset by `COMMIT` or
//! `ROLLBACK` and can never leak onto the pooled connection.
//!
//! Inside an `@isolation` procedure `db.transaction_with` is a savepoint of
//! the procedure's transaction, whose level, mode and timeouts were fixed
//! when it began and cannot change; asking for any of them there is an
//! error rather than a silent no-op. Only [`TxOptions::expect_isolation`]
//! is accepted, and checks the procedure's level.

use std::time::Duration;

use cratestack_core::{CratestackError, TransactionIsolation};

use crate::error::cratestack_error_from_sqlx;
use crate::sqlx;
use crate::transaction::Tx;

/// Postgres accepts a timeout up to `i32::MAX` milliseconds.
const MAX_TIMEOUT_MS: u128 = i32::MAX as u128;

/// What `db.transaction_with(..)` sets on the transaction it begins.
/// `TxOptions::new()` is a plain transaction at the server's default level.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TxOptions {
    pub(crate) isolation: Option<TransactionIsolation>,
    pub(crate) read_only: bool,
    pub(crate) lock_timeout: Option<Duration>,
    pub(crate) statement_timeout: Option<Duration>,
    pub(crate) expect_isolation: Option<TransactionIsolation>,
}

impl TxOptions {
    pub fn new() -> Self {
        Self::default()
    }

    /// `SET TRANSACTION ISOLATION LEVEL ..` before the body's first statement.
    pub fn isolation(mut self, level: TransactionIsolation) -> Self {
        self.isolation = Some(level);
        self
    }

    /// `READ ONLY`: any write in the body fails with SQLSTATE `25006`.
    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    /// `lock_timeout` for this transaction: a statement that waits longer for
    /// a lock fails with `55P03`. Rounded up to whole milliseconds; `ZERO`
    /// means no limit.
    pub fn lock_timeout(mut self, timeout: Duration) -> Self {
        self.lock_timeout = Some(timeout);
        self
    }

    /// `statement_timeout` for this transaction: a statement that runs longer
    /// fails with `57014`. Rounded up to whole milliseconds; `ZERO` means no
    /// limit.
    pub fn statement_timeout(mut self, timeout: Duration) -> Self {
        self.statement_timeout = Some(timeout);
        self
    }

    /// Fail before the body runs, with an error naming both levels, unless
    /// the transaction is at `level`. Use it when the level is not set here
    /// but must not be silently different (a server `default_transaction_
    /// isolation`, or a procedure's transaction).
    pub fn expect_isolation(mut self, level: TransactionIsolation) -> Self {
        self.expect_isolation = Some(level);
        self
    }

    pub(crate) fn validate(&self) -> Result<(), CratestackError> {
        for (name, value) in [
            ("lock_timeout", self.lock_timeout),
            ("statement_timeout", self.statement_timeout),
        ] {
            if value.is_some_and(|d| timeout_ms(d) > MAX_TIMEOUT_MS) {
                return Err(CratestackError::Validation(format!(
                    "{name} exceeds {MAX_TIMEOUT_MS} milliseconds"
                )));
            }
        }
        if let (Some(set), Some(expected)) = (self.isolation, self.expect_isolation)
            && set != expected
        {
            return Err(CratestackError::Validation(format!(
                "TxOptions sets isolation {} but expects {}",
                set.as_sql(),
                expected.as_sql()
            )));
        }
        Ok(())
    }

    /// Inside an `@isolation` procedure: nothing here can be changed on a
    /// transaction already begun, so only the assertion is allowed.
    pub(crate) fn require_inherit_only(&self) -> Result<(), CratestackError> {
        if self.isolation.is_some()
            || self.read_only
            || self.lock_timeout.is_some()
            || self.statement_timeout.is_some()
        {
            return Err(CratestackError::Internal(
                "db.transaction_with(..) inside an @isolation procedure cannot change the \
                 isolation level, read-only mode or timeouts of the procedure's transaction; \
                 only expect_isolation(..) is allowed there"
                    .to_owned(),
            ));
        }
        Ok(())
    }

    /// Apply the options to a transaction just begun, then check the level.
    pub(crate) async fn apply(&self, tx: &mut Tx) -> Result<(), CratestackError> {
        let mut modes = Vec::new();
        if let Some(level) = self.isolation {
            modes.push(format!("ISOLATION LEVEL {}", level.as_sql()));
        }
        if self.read_only {
            modes.push("READ ONLY".to_owned());
        }
        if !modes.is_empty() {
            // `AssertSqlSafe`: only `as_sql()`'s `&'static str` literals and
            // `READ ONLY` reach the statement; no caller text does.
            let statement = format!("SET TRANSACTION {}", modes.join(", "));
            sqlx::query(sqlx::AssertSqlSafe(statement))
                .execute(&mut *tx.0)
                .await
                .map_err(cratestack_error_from_sqlx)?;
        }
        for (setting, value) in [
            ("lock_timeout", self.lock_timeout),
            ("statement_timeout", self.statement_timeout),
        ] {
            if let Some(duration) = value {
                sqlx::query("SELECT set_config($1, $2, true)")
                    .bind(setting)
                    .bind(timeout_ms(duration).to_string())
                    .execute(&mut *tx.0)
                    .await
                    .map_err(cratestack_error_from_sqlx)?;
            }
        }
        self.check_expected(tx).await
    }

    pub(crate) async fn check_expected(&self, tx: &mut Tx) -> Result<(), CratestackError> {
        match self.expect_isolation {
            Some(level) => tx.assert_isolation(level).await,
            None => Ok(()),
        }
    }
}

fn timeout_ms(duration: Duration) -> u128 {
    duration.as_nanos().div_ceil(1_000_000)
}

impl Tx {
    /// The isolation level this transaction runs at (`SHOW
    /// transaction_isolation`).
    pub async fn isolation_level(&mut self) -> Result<TransactionIsolation, CratestackError> {
        let name: String = sqlx::query_scalar("SELECT current_setting('transaction_isolation')")
            .fetch_one(&mut *self.0)
            .await
            .map_err(cratestack_error_from_sqlx)?;
        TransactionIsolation::parse(&name)
    }

    /// Fail unless this transaction runs at `expected`. The error is
    /// `CratestackError::Internal` (a 500: the caller wired the wrong level)
    /// whose text names the actual and expected levels.
    pub async fn assert_isolation(
        &mut self,
        expected: TransactionIsolation,
    ) -> Result<(), CratestackError> {
        let actual = self.isolation_level().await?;
        if actual == expected {
            return Ok(());
        }
        Err(CratestackError::Internal(format!(
            "transaction runs at {} but {} was expected",
            actual.as_sql(),
            expected.as_sql()
        )))
    }
}

#[cfg(test)]
mod tests;
