//! Postgres [`ReplayWindowStore`] for ADR 0006 §5's `window` replay mode.
//!
//! One row per kid: the highest counter and a `bit(256)` whose bit `p`
//! (counted from the right) says that counter `highest - p` was seen. A
//! counter is tested and recorded by **one** conditional
//! `INSERT .. ON CONFLICT DO UPDATE .. WHERE`: Postgres re-checks the `WHERE`
//! against the latest committed row after waiting on the row lock, so of
//! several replicas submitting the same counter exactly one statement
//! returns a row (`Accepted`) and the rest return none. There is no
//! read-then-write, so nothing to race.
//!
//! The refused cases are told apart by a second read, for the caller's
//! benefit only: both refuse, and nothing is recorded by it.
//!
//! **Fail direction: closed.** A database error is returned (`Unavailable`
//! for a lost connection, `DatabaseTyped` otherwise, via
//! `cratestack_error_from_sqlx`), never `Accepted`.

use cratestack_core::{
    CratestackError, DEFAULT_WINDOW, ReplayVerdict, ReplayWindowStore, validate_window,
};

// `AssertSqlSafe`: the only interpolated part is the table name, which
// `with_table` restricts to `[a-z_][a-z0-9_]*`; every value is bound.
use crate::{cratestack_error_from_sqlx, sqlx};

/// The default table name.
pub const REPLAY_WINDOW_TABLE: &str = "cratestack_replay_window";

/// A [`ReplayWindowStore`] on Postgres; see the module docs.
#[derive(Clone)]
pub struct SqlxReplayWindowStore {
    pool: sqlx::PgPool,
    table: String,
    window: u16,
}

impl SqlxReplayWindowStore {
    /// A store on the default table with the default 64-counter window.
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self {
            pool,
            table: REPLAY_WINDOW_TABLE.to_owned(),
            window: DEFAULT_WINDOW,
        }
    }

    /// Sets the window (`1..=256`).
    pub fn with_window(mut self, window: u16) -> Result<Self, CratestackError> {
        self.window = validate_window(window)?;
        Ok(self)
    }

    /// Uses another table (`[a-z_][a-z0-9_]*`, at most 63 bytes).
    pub fn with_table(mut self, table: impl Into<String>) -> Result<Self, CratestackError> {
        let table = table.into();
        let valid = !table.is_empty()
            && table.len() <= 63
            && !table.starts_with(|c: char| c.is_ascii_digit())
            && table
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        if !valid {
            return Err(CratestackError::Validation(format!(
                "replay window table name {table:?} is not a plain lowercase identifier"
            )));
        }
        self.table = table;
        Ok(self)
    }

    /// Creates the table if it does not exist. Migration tooling may do this
    /// instead; the DDL is [`SqlxReplayWindowStore::ddl`].
    pub async fn ensure_schema(&self) -> Result<(), CratestackError> {
        sqlx::query(sqlx::AssertSqlSafe(self.ddl()))
            .execute(&self.pool)
            .await
            .map_err(cratestack_error_from_sqlx)?;
        Ok(())
    }

    /// The `CREATE TABLE IF NOT EXISTS` statement for this store's table.
    pub fn ddl(&self) -> String {
        format!(
            "CREATE TABLE IF NOT EXISTS {} (kid BYTEA PRIMARY KEY, \
             highest BIGINT NOT NULL, bitmap BIT(256) NOT NULL)",
            self.table
        )
    }

    fn accept_sql(&self) -> String {
        let t = &self.table;
        format!(
            "INSERT INTO {t} AS w (kid, highest, bitmap) VALUES ($1, $2, 1::bit(256)) \
             ON CONFLICT (kid) DO UPDATE SET \
               bitmap = CASE WHEN EXCLUDED.highest > w.highest \
                 THEN (w.bitmap << LEAST(EXCLUDED.highest - w.highest, 256)::int) | 1::bit(256) \
                 ELSE w.bitmap | (1::bit(256) << (w.highest - EXCLUDED.highest)::int) END, \
               highest = GREATEST(w.highest, EXCLUDED.highest) \
             WHERE EXCLUDED.highest > w.highest \
                OR (w.highest - EXCLUDED.highest < $3 \
                    AND get_bit(w.bitmap, 255 - (w.highest - EXCLUDED.highest)::int) = 0) \
             RETURNING 1"
        )
    }
}

#[async_trait::async_trait]
impl ReplayWindowStore for SqlxReplayWindowStore {
    async fn accept(&self, kid: &[u8], counter: u32) -> Result<ReplayVerdict, CratestackError> {
        let accepted: Option<(i32,)> = sqlx::query_as(sqlx::AssertSqlSafe(self.accept_sql()))
            .bind(kid)
            .bind(i64::from(counter))
            .bind(i64::from(self.window))
            .fetch_optional(&self.pool)
            .await
            .map_err(cratestack_error_from_sqlx)?;
        if accepted.is_some() {
            return Ok(ReplayVerdict::Accepted);
        }
        let select = format!("SELECT highest FROM {} WHERE kid = $1", self.table);
        let highest: Option<(i64,)> = sqlx::query_as(sqlx::AssertSqlSafe(select))
            .bind(kid)
            .fetch_optional(&self.pool)
            .await
            .map_err(cratestack_error_from_sqlx)?;
        Ok(match highest {
            Some((highest,)) if highest - i64::from(counter) >= i64::from(self.window) => {
                ReplayVerdict::TooOld
            }
            _ => ReplayVerdict::Replay,
        })
    }
}
