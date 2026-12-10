//! Return type for `.insert_if_absent(..)` (cratestack#1376), shared by
//! the Postgres and SQLite backends.

/// Outcome of an `insert_if_absent(..).run(..)` call.
///
/// # Race semantics
///
/// The call is one `INSERT ... ON CONFLICT (<target>) DO NOTHING
/// RETURNING ...` and, only when that returned nothing, one plain
/// `SELECT` of the existing row. It takes no row lock, so it needs
/// only `INSERT` and `SELECT` privileges.
///
/// * Of two concurrent calls on the same key, exactly one reports
///   [`Inserted`](Self::Inserted) and the other [`Existing`](Self::Existing).
///   Neither errors: Postgres makes the second `INSERT` wait for the
///   first transaction to finish, then skip.
/// * The read-back is a separate statement. It can observe a row that
///   committed after the insert attempt, including a different row
///   from the one that caused the conflict, and nothing stops the row
///   being changed or deleted right after it is read. It is a
///   snapshot, not a lock. Use `.upsert(..).do_nothing()` when the
///   result must stay true until commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InsertIfAbsentOutcome<M> {
    /// This call inserted the row.
    Inserted(M),
    /// A row already existed at the conflict target and was left
    /// untouched: nothing written, no event, no audit entry.
    ///
    /// The payload is `None` when no row could be handed back:
    /// `.without_read_back()` was requested, the read policy hides the
    /// row from the caller, the row is soft-deleted, or it was deleted
    /// between the insert attempt and the read-back.
    Existing(Option<M>),
}

impl<M> InsertIfAbsentOutcome<M> {
    /// `true` for [`Self::Inserted`].
    pub fn was_inserted(&self) -> bool {
        matches!(self, Self::Inserted(_))
    }

    /// The row this call inserted, or `None` if it already existed.
    pub fn inserted(self) -> Option<M> {
        match self {
            Self::Inserted(record) => Some(record),
            Self::Existing(_) => None,
        }
    }

    /// The row, whichever branch produced it; `None` only for an
    /// `Existing` outcome with no read-back.
    pub fn into_record(self) -> Option<M> {
        match self {
            Self::Inserted(record) => Some(record),
            Self::Existing(record) => record,
        }
    }
}
