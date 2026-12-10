//! A bounded retry policy for `db.transaction_with_retry(..)`
//! (cratestack#1444).
//!
//! Re-running a body is only safe when everything it does is inside the
//! transaction, so the body here is an `AsyncFn` (it is called once per
//! attempt and cannot consume what it captures). It must not perform an
//! effect the rollback cannot undo — an object-store upload, an HTTP call, a
//! message send: do those before the call, or after it returns `Ok`.
//! Staging the effect in the database (an outbox row) is safe.

use std::time::Duration;

use cratestack_core::CratestackError;

use crate::descriptor::SqlxRuntime;
use crate::transaction::Tx;
use crate::tx_options::TxOptions;

/// No policy may allow more attempts than this, whatever it asks for.
pub const MAX_ATTEMPTS_CEILING: u32 = 10;

/// Which failures re-run the whole transaction, and how many times in all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetryPolicy {
    max_attempts: u32,
    sqlstates: Vec<String>,
    backoff: Duration,
}

impl RetryPolicy {
    /// One attempt, never re-run. The same as not asking for a retry.
    pub fn none() -> Self {
        Self::on(1, [] as [&str; 0])
    }

    /// Up to `max_attempts` attempts on serialization failures (`40001`) and
    /// deadlocks (`40P01`).
    pub fn serialization_failures(max_attempts: u32) -> Self {
        Self::on(max_attempts, ["40001", "40P01"])
    }

    /// Up to `max_attempts` attempts (clamped to `1..=`[`MAX_ATTEMPTS_CEILING`])
    /// when the failure's SQLSTATE is one of `sqlstates`. The SQLSTATE is
    /// read from the typed database error, never from its text.
    pub fn on<I, S>(max_attempts: u32, sqlstates: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            max_attempts: max_attempts.clamp(1, MAX_ATTEMPTS_CEILING),
            sqlstates: sqlstates.into_iter().map(Into::into).collect(),
            backoff: Duration::from_millis(10),
        }
    }

    /// Pause `backoff * attempt` before attempt `attempt + 1`. Default 10 ms.
    pub fn backoff(mut self, backoff: Duration) -> Self {
        self.backoff = backoff;
        self
    }

    pub fn max_attempts(&self) -> u32 {
        self.max_attempts
    }

    fn retries(&self, error: &CratestackError) -> bool {
        let state = match error.peel() {
            CratestackError::DatabaseTyped(info) | CratestackError::ConflictTyped(info) => {
                info.sqlstate.as_deref()
            }
            // The untyped variant has no SQLSTATE; recognise only the two
            // classic ones by text, as `@isolation` dispatch does.
            CratestackError::Database(_) => crate::retriable::retriable_sqlstate(error),
            // Includes `TransactionAborted`: the outcome of another loop.
            _ => None,
        };
        state.is_some_and(|s| self.sqlstates.iter().any(|allowed| allowed == s))
    }
}

impl SqlxRuntime {
    /// [`Self::transaction_with`] again, from scratch, while the failure
    /// matches `policy` and attempts remain; the last error is returned
    /// as is. A failure at `COMMIT` (Postgres can raise `40001` there) is
    /// retried too. Not available inside an `@isolation` procedure, which
    /// has its own retry loop around the whole procedure.
    ///
    /// Read the module docs: `body` runs once per attempt.
    pub async fn transaction_with_retry<F, T>(
        &self,
        options: TxOptions,
        policy: RetryPolicy,
        body: F,
    ) -> Result<T, CratestackError>
    where
        F: AsyncFn(&mut Tx) -> Result<T, CratestackError>,
    {
        if self.bound().is_some() && policy.max_attempts > 1 {
            return Err(CratestackError::Internal(
                "transaction_with_retry(..) cannot retry inside an @isolation procedure; \
                 the procedure's own retry covers it"
                    .to_owned(),
            ));
        }
        let mut attempt = 1;
        loop {
            match self.transaction_with(options.clone(), &body).await {
                Err(error) if attempt < policy.max_attempts && policy.retries(&error) => {
                    tokio::time::sleep(policy.backoff * attempt).await;
                    attempt += 1;
                }
                other => return other,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use cratestack_core::DbErrorInfo;

    use super::*;

    fn typed(state: &str) -> CratestackError {
        CratestackError::DatabaseTyped(
            DbErrorInfo::new("x".to_owned()).with_sqlstate(state.to_owned()),
        )
    }

    #[test]
    fn retries_only_the_named_sqlstates() {
        let policy = RetryPolicy::serialization_failures(3);
        assert!(policy.retries(&typed("40001")));
        assert!(policy.retries(&typed("40P01")));
        assert!(!policy.retries(&typed("23505")));
        assert!(!policy.retries(&CratestackError::Validation("40001".to_owned())));
        assert!(RetryPolicy::on(2, ["55P03"]).retries(&typed("55P03")));
        assert!(!RetryPolicy::none().retries(&typed("40001")));
    }

    #[test]
    fn attempts_are_bounded() {
        assert_eq!(RetryPolicy::on(0, ["40001"]).max_attempts(), 1);
        assert_eq!(
            RetryPolicy::on(1_000, ["40001"]).max_attempts(),
            MAX_ATTEMPTS_CEILING
        );
        assert_eq!(RetryPolicy::none().max_attempts(), 1);
    }
}
