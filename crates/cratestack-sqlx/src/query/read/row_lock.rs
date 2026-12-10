//! The row-lock clause of a read (`FOR UPDATE`, `FOR NO KEY UPDATE`,
//! `FOR SHARE`, `FOR KEY SHARE`, with `NOWAIT` / `SKIP LOCKED`) shared by
//! every read builder (cratestack#1418).
//!
//! A row lock lives until the transaction that took it commits or rolls
//! back. Outside a transaction it would end with the statement, so a locked
//! read is allowed only through `run_in_tx` (or inside an `@isolation`
//! procedure, whose runtime is bound to a transaction). [`RowLock::refuse_on_pool`]
//! is the typed refusal the pool-level `run()` returns.

use cratestack_core::CratestackError;

/// A Postgres row-lock strength, strongest first. `FOR KEY SHARE` conflicts
/// only with `FOR UPDATE`; `FOR NO KEY UPDATE` is the right lock to
/// serialize writers of a row without blocking the inserts that reference it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lock {
    /// `FOR UPDATE`: conflicts with every other lock mode. What a `DELETE`
    /// or a key-column `UPDATE` takes.
    Update,
    /// `FOR NO KEY UPDATE`: what a non-key `UPDATE` takes. Does not block
    /// `KeyShare`, so foreign-key checks against the row still go through.
    NoKeyUpdate,
    /// `FOR SHARE`: blocks every writer of the row, allows other readers
    /// that lock with `Share` or `KeyShare`.
    Share,
    /// `FOR KEY SHARE`: what a foreign-key check takes. Blocks only
    /// `Update` (a delete or key change).
    KeyShare,
}

impl Lock {
    fn sql(self) -> &'static str {
        match self {
            Self::Update => " FOR UPDATE",
            Self::NoKeyUpdate => " FOR NO KEY UPDATE",
            Self::Share => " FOR SHARE",
            Self::KeyShare => " FOR KEY SHARE",
        }
    }
}

/// What to do when a row is already locked by another transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
enum LockWait {
    /// Wait until the other transaction ends (Postgres' default).
    #[default]
    Wait,
    /// `NOWAIT`: fail at once with SQLSTATE `55P03`.
    NoWait,
    /// `SKIP LOCKED`: leave the locked row out of the result.
    SkipLocked,
}

/// The lock a read carries: none by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct RowLock {
    mode: Option<Lock>,
    wait: LockWait,
}

impl RowLock {
    pub(crate) fn set(&mut self, mode: Lock) {
        self.mode = Some(mode);
    }

    pub(crate) fn nowait(&mut self) {
        self.wait = LockWait::NoWait;
    }

    pub(crate) fn skip_locked(&mut self) {
        self.wait = LockWait::SkipLocked;
    }

    pub(crate) fn is_set(&self) -> bool {
        self.mode.is_some()
    }

    /// The trailing clause, or `""` without a lock.
    pub(crate) fn sql(&self) -> String {
        let Some(mode) = self.mode else {
            return String::new();
        };
        let wait = match self.wait {
            LockWait::Wait => "",
            LockWait::NoWait => " NOWAIT",
            LockWait::SkipLocked => " SKIP LOCKED",
        };
        format!("{}{wait}", mode.sql())
    }

    /// `.nowait()` / `.skip_locked()` without `.lock(..)` would silently
    /// read unlocked; refuse that on every path.
    pub(crate) fn validate(&self) -> Result<(), CratestackError> {
        if self.mode.is_none() && self.wait != LockWait::Wait {
            return Err(CratestackError::BadRequest(
                "`.nowait()` / `.skip_locked()` need a row lock: call `.lock(..)` too".to_owned(),
            ));
        }
        Ok(())
    }

    /// The refusal for a locked read on the bare pool: the lock would end
    /// with the statement.
    pub(crate) fn refuse_on_pool(&self) -> Result<(), CratestackError> {
        self.validate()?;
        if self.is_set() {
            return Err(CratestackError::BadRequest(
                "a locked read (`.lock(..)` / `.for_update()`) holds its lock until the \
                 transaction ends: run it with `run_in_tx` or inside `db.transaction(..)`, \
                 not on the pool"
                    .to_owned(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mode_and_wait_renders_its_clause() {
        let mut lock = RowLock::default();
        assert_eq!(lock.sql(), "");
        for (mode, sql) in [
            (Lock::Update, " FOR UPDATE"),
            (Lock::NoKeyUpdate, " FOR NO KEY UPDATE"),
            (Lock::Share, " FOR SHARE"),
            (Lock::KeyShare, " FOR KEY SHARE"),
        ] {
            lock.set(mode);
            assert_eq!(lock.sql(), sql);
        }
        lock.nowait();
        assert_eq!(lock.sql(), " FOR KEY SHARE NOWAIT");
        lock.skip_locked();
        assert_eq!(lock.sql(), " FOR KEY SHARE SKIP LOCKED");
    }

    #[test]
    fn a_wait_without_a_lock_and_a_lock_on_the_pool_are_refused() {
        let mut lock = RowLock::default();
        assert!(lock.refuse_on_pool().is_ok());
        lock.skip_locked();
        assert!(lock.validate().is_err());
        lock.set(Lock::Update);
        assert!(lock.validate().is_ok());
        assert!(lock.refuse_on_pool().is_err());
    }
}
