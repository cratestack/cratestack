//! A public savepoint on [`Tx`] (cratestack#1444): a unit inside a
//! transaction that can fail without failing the transaction.

use cratestack_core::CratestackError;

use crate::error::cratestack_error_from_sqlx;
use crate::sqlx;
use crate::transaction::Tx;

// Postgres lets savepoint names nest and shadow: `RELEASE` and `ROLLBACK TO`
// act on the most recent one of the name, and `savepoint` calls nest strictly
// (each holds `&mut Tx`), so one fixed name serves every depth.
const NAME: &str = "cratestack_savepoint";

impl Tx {
    /// Run `body` in a `SAVEPOINT`. On `Ok` the savepoint is released and its
    /// work stays part of the transaction; on `Err` it is rolled back to, the
    /// error is returned, and this transaction stays usable: a refused
    /// operation leaves the caller's other work in place. `body` gets the
    /// same `Tx`, so it can nest further savepoints.
    ///
    /// If `body` swallows a failed statement and returns `Ok`, the
    /// transaction is aborted and the `RELEASE` fails with `25P02`; that
    /// error is returned, so a half-failed unit is never reported as done.
    ///
    /// Dropping the future mid-body leaves the savepoint open: drop the
    /// transaction (roll it back) rather than continuing with it.
    pub async fn savepoint<F, T>(&mut self, body: F) -> Result<T, CratestackError>
    where
        F: AsyncFnOnce(&mut Tx) -> Result<T, CratestackError>,
    {
        statement(self, "SAVEPOINT").await?;
        match body(&mut *self).await {
            Ok(value) => {
                statement(self, "RELEASE SAVEPOINT").await?;
                Ok(value)
            }
            Err(error) => {
                // Best-effort: if this fails the connection is gone and the
                // original error is still the one that matters.
                let _ = statement(self, "ROLLBACK TO SAVEPOINT").await;
                Err(error)
            }
        }
    }
}

async fn statement(tx: &mut Tx, verb: &str) -> Result<(), CratestackError> {
    // `AssertSqlSafe`: `verb` is one of three literals above and `NAME` a
    // constant; nothing request-derived reaches the statement.
    sqlx::query(sqlx::AssertSqlSafe(format!("{verb} {NAME}")))
        .execute(&mut *tx.0)
        .await
        .map(|_| ())
        .map_err(cratestack_error_from_sqlx)
}
