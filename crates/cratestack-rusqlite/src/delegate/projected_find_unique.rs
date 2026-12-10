//! `ProjectedFindUnique` — `.select(...)` on a `FindUnique` produces a
//! partial-row `Projection<M>` instead of a full model.

use cratestack_sql::ReadSource;
use rusqlite::params_from_iter;

use crate::{RusqliteError, RusqliteRuntime, SqlValueParam, SqliteKey};

pub struct ProjectedFindUnique<'a, M: 'static, PK: 'static> {
    pub(super) runtime: &'a RusqliteRuntime,
    pub(super) descriptor: &'static dyn ReadSource<M, PK>,
    pub(super) id: PK,
    pub(super) selected: Vec<&'static str>,
}

impl<'a, M: 'static, PK: 'static> ProjectedFindUnique<'a, M, PK>
where
    PK: SqliteKey + Clone,
{
    fn render(&self) -> (String, Vec<cratestack_sql::SqlValue>) {
        let key = self.id.clone().into_key_values();
        let mut sql = format!(
            "SELECT {} FROM {} WHERE ",
            self.descriptor.select_projection_subset(&self.selected),
            self.descriptor.table_name(),
        );
        crate::render::write_key_match(
            &cratestack_sql::SqliteDialect,
            &mut sql,
            &self.descriptor.key_columns(),
            key.len(),
            1,
        );
        if let Some(soft_delete) = self.descriptor.soft_delete_column() {
            sql.push_str(&format!(" AND {soft_delete} IS NULL"));
        }
        sql.push_str(" LIMIT 1");
        (sql, key)
    }

    pub fn run(self) -> Result<Option<cratestack_sql::Projection<M>>, RusqliteError>
    where
        M: crate::FromPartialRusqliteRow,
    {
        let (sql, binds) = self.render();
        let selected = self.selected;
        self.runtime.with_connection(|conn| {
            let mut stmt = conn.prepare(&sql)?;
            let bind_iter = binds.iter().map(SqlValueParam);
            let mut rows = stmt.query(params_from_iter(bind_iter))?;
            if let Some(row) = rows.next()? {
                let value = M::from_partial_rusqlite_row(row, &selected)?;
                Ok(Some(cratestack_sql::Projection { value, selected }))
            } else {
                Ok(None)
            }
        })
    }

    pub fn run_in_tx(
        self,
        conn: &rusqlite::Connection,
    ) -> Result<Option<cratestack_sql::Projection<M>>, RusqliteError>
    where
        M: crate::FromPartialRusqliteRow,
    {
        let (sql, binds) = self.render();
        let mut stmt = conn.prepare(&sql)?;
        let bind_iter = binds.iter().map(SqlValueParam);
        let mut rows = stmt.query(params_from_iter(bind_iter))?;
        if let Some(row) = rows.next()? {
            let value = M::from_partial_rusqlite_row(row, &self.selected)?;
            Ok(Some(cratestack_sql::Projection {
                value,
                selected: self.selected,
            }))
        } else {
            Ok(None)
        }
    }
}
