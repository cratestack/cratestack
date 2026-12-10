//! `aggregate().group_by([..]).select([..]).having(..)` — `GROUP BY`
//! returning one typed row per group. Like the other embedded reads it
//! applies the soft-delete scope but no policy.

use cratestack_sql::{FilterExpr, IntoColumnName, ModelDescriptor, SqlValue, SqliteDialect};
use rusqlite::params_from_iter;
use std::fmt::Write;

use crate::{FromRusqliteRow, RusqliteError, RusqliteRuntime, SqlValueParam};

use super::aggregate::Aggregate;
use super::aggregate_expr::{AggregateExpr, HavingExpr};

pub struct GroupedAggregate<'a, M: 'static, PK: 'static> {
    runtime: &'a RusqliteRuntime,
    descriptor: &'static ModelDescriptor<M, PK>,
    group_by: Vec<&'static str>,
    select: Vec<AggregateExpr>,
    having: Vec<HavingExpr>,
    filters: Vec<FilterExpr>,
}

impl<'a, M: 'static, PK: 'static> Aggregate<'a, M, PK> {
    /// `GROUP BY <cols>`; follow with `.select([..])`. An empty list
    /// groups the whole table into one row.
    pub fn group_by<C: IntoColumnName>(
        self,
        columns: impl IntoIterator<Item = C>,
    ) -> GroupedAggregate<'a, M, PK> {
        GroupedAggregate {
            runtime: self.runtime,
            descriptor: self.descriptor,
            group_by: columns.into_iter().map(|c| c.into_column_name()).collect(),
            select: Vec::new(),
            having: Vec::new(),
            filters: Vec::new(),
        }
    }
}

impl<'a, M: 'static, PK: 'static> GroupedAggregate<'a, M, PK> {
    /// The aggregates to compute per group (appends).
    pub fn select(mut self, exprs: impl IntoIterator<Item = AggregateExpr>) -> Self {
        self.select.extend(exprs);
        self
    }

    /// Keep only groups satisfying `condition` (`HAVING`). Repeated
    /// calls are ANDed; values are bound.
    pub fn having(mut self, condition: HavingExpr) -> Self {
        self.having.push(condition);
        self
    }

    pub fn where_(mut self, filter: cratestack_sql::Filter) -> Self {
        self.filters.push(FilterExpr::from(filter));
        self
    }

    pub fn where_expr(mut self, filter: FilterExpr) -> Self {
        self.filters.push(filter);
        self
    }

    /// The SQL and binds this would run.
    pub fn render(&self) -> Result<(String, Vec<SqlValue>), RusqliteError> {
        if self.select.is_empty() {
            return Err(RusqliteError::Validation(
                "grouped aggregate needs at least one select() expression".to_owned(),
            ));
        }
        let mut seen: Vec<&str> = self.group_by.clone();
        for expr in &self.select {
            if seen.contains(&expr.alias_str()) {
                return Err(RusqliteError::Validation(format!(
                    "grouped aggregate output name `{}` is used twice; give it an alias()",
                    expr.alias_str()
                )));
            }
            seen.push(expr.alias_str());
        }
        let dialect = SqliteDialect;
        let (mut sql, mut binds, mut idx) = (String::from("SELECT "), Vec::new(), 1usize);
        for column in &self.group_by {
            let _ = write!(sql, "{column}, ");
        }
        for (index, expr) in self.select.iter().enumerate() {
            if index > 0 {
                sql.push_str(", ");
            }
            expr.render_call(&dialect, &mut sql, &mut binds, &mut idx);
            let _ = write!(sql, " AS {}", expr.alias_str());
        }
        let _ = write!(sql, " FROM {}", self.descriptor.table_name);
        if let Some(soft_delete) = self.descriptor.soft_delete_column {
            let _ = write!(sql, " WHERE {soft_delete} IS NULL");
        }
        let mut started = self.descriptor.soft_delete_column.is_some();
        for filter in &self.filters {
            sql.push_str(if started { " AND " } else { " WHERE " });
            started = true;
            crate::render::render_filter_expr(&dialect, filter, &mut sql, &mut binds, &mut idx);
        }
        if !self.group_by.is_empty() {
            let cols = self.group_by.join(", ");
            let _ = write!(sql, " GROUP BY {cols}");
            self.render_having(&dialect, &mut sql, &mut binds, &mut idx);
            let _ = write!(sql, " ORDER BY {cols}");
        } else {
            self.render_having(&dialect, &mut sql, &mut binds, &mut idx);
        }
        Ok((sql, binds))
    }

    fn render_having(
        &self,
        dialect: &SqliteDialect,
        sql: &mut String,
        binds: &mut Vec<SqlValue>,
        idx: &mut usize,
    ) {
        for (index, condition) in self.having.iter().enumerate() {
            sql.push_str(if index == 0 { " HAVING " } else { " AND " });
            condition.render(dialect, sql, binds, idx);
        }
    }

    /// Run on the runtime's connection. Rows are ordered by the group
    /// columns; `T` decodes each row by output name.
    pub fn run<T: FromRusqliteRow>(self) -> Result<Vec<T>, RusqliteError> {
        let (sql, binds) = self.render()?;
        self.runtime
            .with_connection(|conn| fetch(conn, &sql, &binds))
    }

    /// Run on the caller's connection / transaction.
    pub fn run_in_tx<T: FromRusqliteRow>(
        self,
        conn: &rusqlite::Connection,
    ) -> Result<Vec<T>, RusqliteError> {
        let (sql, binds) = self.render()?;
        fetch(conn, &sql, &binds)
    }
}

fn fetch<T: FromRusqliteRow>(
    conn: &rusqlite::Connection,
    sql: &str,
    binds: &[SqlValue],
) -> Result<Vec<T>, RusqliteError> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(params_from_iter(binds.iter().map(SqlValueParam)), |row| {
        T::from_rusqlite_row(row)
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}
