//! `InsertIfAbsent` — `INSERT ... ON CONFLICT DO NOTHING RETURNING`
//! plus a plain `SELECT` read-back on conflict (cratestack#1376).
//! The sync mirror of `cratestack_sqlx::InsertIfAbsent`; the embedded
//! layer has no policies, audit or outbox.

use cratestack_sql::{
    ConflictTarget, CreateModelInput, InsertIfAbsentOutcome, ModelDescriptor, SqlValue,
    SqliteDialect,
};
use rusqlite::params_from_iter;

use crate::create_defaults::fill_create_defaults;
use crate::render::{render_insert_if_absent, render_insert_if_absent_read_back};
use crate::{FromRusqliteRow, RusqliteError, RusqliteRuntime, SqlValueParam};

use super::support::run_insert_if_absent_returning;

pub struct InsertIfAbsent<'a, M: 'static, PK: 'static, I> {
    pub(super) runtime: &'a RusqliteRuntime,
    pub(super) descriptor: &'static ModelDescriptor<M, PK>,
    pub(super) input: I,
    pub(super) conflict_target: ConflictTarget,
    pub(super) read_back: bool,
}

impl<'a, M: 'static, PK: 'static, I> InsertIfAbsent<'a, M, PK, I>
where
    I: CreateModelInput<M>,
{
    /// Choose the conflict target; see
    /// `cratestack_sqlx::InsertIfAbsent::on_conflict`.
    pub fn on_conflict(mut self, target: ConflictTarget) -> Self {
        self.conflict_target = target;
        self
    }

    /// Skip the read-back `SELECT`: a conflict reports `Existing(None)`.
    pub fn without_read_back(mut self) -> Self {
        self.read_back = false;
        self
    }

    pub fn preview_sql(&self) -> String {
        let mut values = self.input.sql_values();
        fill_create_defaults(self.descriptor, &mut values);
        render_insert_if_absent(
            &SqliteDialect,
            self.descriptor,
            &values,
            self.conflict_target,
        )
        .0
    }

    pub fn run(self) -> Result<InsertIfAbsentOutcome<M>, RusqliteError>
    where
        M: FromRusqliteRow,
    {
        let runtime = self.runtime;
        runtime.with_connection(|conn| self.run_in_tx(conn))
    }

    /// Run against a caller-supplied connection. See
    /// [`CreateRecord::run_in_tx`](super::CreateRecord::run_in_tx).
    pub fn run_in_tx(
        self,
        conn: &rusqlite::Connection,
    ) -> Result<InsertIfAbsentOutcome<M>, RusqliteError>
    where
        M: FromRusqliteRow,
    {
        self.conflict_target
            .validate()
            .and_then(|()| self.conflict_target.validate_read_back(self.read_back))
            .map_err(|error| RusqliteError::Validation(error.to_string()))?;
        let dialect = SqliteDialect;
        let mut values = self.input.sql_values();
        fill_create_defaults(self.descriptor, &mut values);
        let (sql, binds) =
            render_insert_if_absent(&dialect, self.descriptor, &values, self.conflict_target);
        if let Some(record) = run_insert_if_absent_returning(conn, self.descriptor, &sql, &binds)? {
            return Ok(InsertIfAbsentOutcome::Inserted(record));
        }
        if !self.read_back {
            return Ok(InsertIfAbsentOutcome::Existing(None));
        }
        let columns: Vec<&'static str> = match self.conflict_target.as_columns() {
            None => self.descriptor.key_columns(),
            Some(cols) => cols.to_vec(),
        };
        let mut conflict: Vec<(&'static str, SqlValue)> = Vec::with_capacity(columns.len());
        for column in columns.iter().copied() {
            let value = values
                .iter()
                .find(|value| value.column == column)
                .map(|value| value.value.clone())
                .ok_or_else(|| {
                    RusqliteError::Validation(format!(
                        "insert_if_absent reads the existing row back by `{column}`, which is \
                         not present in the input; name a conflict target whose columns the \
                         input sets, or call `.without_read_back()`",
                    ))
                })?;
            conflict.push((column, value));
        }
        let (sql, binds) = render_insert_if_absent_read_back(
            &dialect,
            self.descriptor,
            &conflict,
            self.conflict_target.predicate(),
        );
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query(params_from_iter(binds.iter().map(SqlValueParam)))?;
        let existing = match rows.next()? {
            Some(row) => Some(M::from_rusqlite_row(row)?),
            None => None,
        };
        Ok(InsertIfAbsentOutcome::Existing(existing))
    }
}
