//! Transaction-local settings on [`Tx`] (cratestack#1451).
//!
//! [`Tx::set_local`] runs `SELECT set_config($1, $2, true)` on **the
//! transaction's own connection**. The setting is visible to every later
//! statement of this transaction, including a trigger or SQL function that
//! reads it with `current_setting(name, true)`, and Postgres discards it at
//! `COMMIT` or `ROLLBACK`, so a pooled connection never carries it back to
//! the pool. (`PgPoolConfig::session_setting` is per *pool connection*, not
//! per transaction; this is the per-transaction counterpart.)
//!
//! Both the name and the value are bound parameters, never interpolated, so
//! neither can inject SQL. The name is also validated up front, so a typo or
//! a hostile string fails as `BadRequest` before a round trip rather than
//! as a database error.
//!
//! Notes:
//!
//! - Inside an `@isolation` procedure, `db.transaction` is a `SAVEPOINT`:
//!   Postgres reverts a `set_config(.., true)` made in a rolled-back
//!   savepoint, and otherwise keeps it until the *outer* transaction ends.
//! - A custom setting (`a24.status_role`) reads back as an empty string, not
//!   NULL, after the transaction that set it ended on the same connection;
//!   read it with `current_setting(name, true)` and treat `''` as unset.
//! - Values are text. Postgres checks built-in settings (`lock_timeout`,
//!   `statement_timeout`, ...) when set and rejects a bad value.

use cratestack_core::CratestackError;

use crate::error::cratestack_error_from_sqlx;
use crate::sqlx;
use crate::transaction::Tx;

/// Cap on the whole name: generous, but keeps a hostile string from going
/// to the server at all.
const MAX_NAME_LEN: usize = 128;

impl Tx {
    /// Set `name` to `value` for the rest of this transaction only
    /// (`set_config(name, value, true)`). See the module docs.
    ///
    /// `name` is `identifier` or `prefix.identifier` parts (`a24.status_role`,
    /// `lock_timeout`): ASCII letters, digits, `_` and `.`, not starting a
    /// part with a digit. Anything else is `BadRequest`.
    pub async fn set_local(
        &mut self,
        name: &str,
        value: impl AsRef<str>,
    ) -> Result<(), CratestackError> {
        validate_setting_name(name)?;
        sqlx::query("SELECT set_config($1, $2, true)")
            .bind(name)
            .bind(value.as_ref())
            .execute(&mut *self.0)
            .await
            .map(|_| ())
            .map_err(cratestack_error_from_sqlx)
    }
}

pub(crate) fn validate_setting_name(name: &str) -> Result<(), CratestackError> {
    let bad =
        |why: &str| CratestackError::BadRequest(format!("invalid setting name {name:?}: {why}"));
    if name.is_empty() || name.len() > MAX_NAME_LEN {
        return Err(bad("must be 1..=128 characters"));
    }
    for part in name.split('.') {
        let mut chars = part.chars();
        match chars.next() {
            Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
            _ => {
                return Err(bad(
                    "each dot-separated part must start with a letter or `_`",
                ));
            }
        }
        if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(bad("only ASCII letters, digits, `_` and `.` are allowed"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate_setting_name;

    #[test]
    fn accepts_plain_and_dotted_names() {
        for ok in ["lock_timeout", "a24.status_role", "_x.y2", "A.B.c"] {
            assert!(validate_setting_name(ok).is_ok(), "{ok}");
        }
    }

    #[test]
    fn rejects_empty_injection_and_malformed_names() {
        let long = "a".repeat(129);
        for bad in [
            "",
            ".",
            "a.",
            ".a",
            "a..b",
            "1a",
            "a.1b",
            "a b",
            "a-b",
            "a'b",
            "a;drop table t",
            "a\"b",
            "é",
            "a\0b",
            long.as_str(),
        ] {
            assert!(validate_setting_name(bad).is_err(), "{bad:?}");
        }
    }
}
