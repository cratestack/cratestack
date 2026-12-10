//! `find_many().select([...])` — projected multi-row read that
//! returns `Vec<Projection<M>>`. Same partial-decode contract as
//! [`super::projected_find_unique`].

use cratestack_core::{CratestackContext, CratestackError};
use cratestack_sql::{IntoColumnName, ReadSource};

use crate::query::support::{ReadPolicyKind, push_order_and_paging, push_scoped_conditions};
use crate::{FilterExpr, OrderClause, SqlxRuntime, sqlx};

use super::find_many::FindMany;

#[derive(Clone)]
pub struct ProjectedFindMany<'a, M: 'static, PK: 'static> {
    runtime: &'a SqlxRuntime,
    descriptor: &'static dyn ReadSource<M, PK>,
    filters: Vec<FilterExpr>,
    order_by: Vec<OrderClause>,
    limit: Option<i64>,
    offset: Option<i64>,
    lock: super::RowLock,
    selected: Vec<&'static str>,
}

impl<'a, M: 'static, PK: 'static> ProjectedFindMany<'a, M, PK> {
    pub fn where_(mut self, filter: crate::Filter) -> Self {
        self.filters.push(FilterExpr::from(filter));
        self
    }

    pub fn where_expr(mut self, filter: FilterExpr) -> Self {
        self.filters.push(filter);
        self
    }

    pub fn where_any(mut self, filters: impl IntoIterator<Item = FilterExpr>) -> Self {
        self.filters.push(FilterExpr::any(filters));
        self
    }

    pub fn where_optional<F>(mut self, filter: Option<F>) -> Self
    where
        F: Into<FilterExpr>,
    {
        if let Some(filter) = filter {
            self.filters.push(filter.into());
        }
        self
    }

    pub fn order_by(mut self, clause: OrderClause) -> Self {
        self.order_by.push(clause);
        self
    }

    pub fn limit(mut self, limit: i64) -> Self {
        self.limit = Some(limit);
        self
    }

    pub fn offset(mut self, offset: i64) -> Self {
        self.offset = Some(offset);
        self
    }

    /// Take a row lock on every matched row, held until the surrounding
    /// transaction commits or rolls back. Needs `run_in_tx` (or an
    /// `@isolation` procedure): `.run()` on the bare pool returns an error,
    /// because the lock would end with the statement. The read policy is
    /// applied as usual, so only the rows it returns are locked.
    pub fn lock(mut self, mode: crate::Lock) -> Self {
        self.lock.set(mode);
        self
    }

    /// With [`Self::lock`]: fail at once (SQLSTATE `55P03`) instead of
    /// waiting when a row is locked by another transaction.
    pub fn nowait(mut self) -> Self {
        self.lock.nowait();
        self
    }

    /// With [`Self::lock`]: leave out the rows another transaction has
    /// locked instead of waiting for them.
    pub fn skip_locked(mut self) -> Self {
        self.lock.skip_locked();
        self
    }

    /// Shorthand for `.lock(Lock::Update)`.
    pub fn for_update(self) -> Self {
        self.lock(crate::Lock::Update)
    }

    fn build_query(&self, ctx: &CratestackContext) -> sqlx::QueryBuilder<sqlx::Postgres> {
        let mut query = sqlx::QueryBuilder::<sqlx::Postgres>::new("SELECT ");
        query
            .push(self.descriptor.select_projection_subset(&self.selected))
            .push(" FROM ")
            .push(self.descriptor.table_name());
        push_scoped_conditions(
            &mut query,
            self.descriptor,
            &self.filters,
            None::<(&'static str, i64)>,
            ctx,
            ReadPolicyKind::List,
        );
        push_order_and_paging(&mut query, &self.order_by, self.limit, self.offset, ctx);
        query.push(self.lock.sql());
        query
    }

    pub async fn run(
        self,
        ctx: &CratestackContext,
    ) -> Result<Vec<cratestack_sql::Projection<M>>, CratestackError>
    where
        M: crate::FromPartialPgRow,
    {
        // Inside an `@isolation` procedure: run on its transaction
        // (docs/design/procedure-isolation.md §4).
        if let Some(bound) = self.runtime.bound() {
            return crate::bound::in_bound_savepoint!(bound, |sp| self.run_in_tx(sp, ctx));
        }
        self.lock.refuse_on_pool()?;
        let mut query = self.build_query(ctx);
        let rows = query
            .build()
            .fetch_all(self.runtime.pool())
            .await
            .map_err(crate::error::cratestack_error_from_sqlx)?;
        decode_many::<M>(rows, &self.selected)
    }

    pub async fn run_in_tx<'tx>(
        self,
        tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
        ctx: &CratestackContext,
    ) -> Result<Vec<cratestack_sql::Projection<M>>, CratestackError>
    where
        M: crate::FromPartialPgRow,
    {
        self.lock.validate()?;
        let mut query = self.build_query(ctx);
        let rows = query
            .build()
            .fetch_all(&mut **tx)
            .await
            .map_err(crate::error::cratestack_error_from_sqlx)?;
        decode_many::<M>(rows, &self.selected)
    }
}

fn decode_many<M>(
    rows: Vec<sqlx::postgres::PgRow>,
    selected: &[&'static str],
) -> Result<Vec<cratestack_sql::Projection<M>>, CratestackError>
where
    M: crate::FromPartialPgRow,
{
    rows.into_iter()
        .map(|row| {
            M::decode_partial_pg_row(&row, selected)
                .map(|value| cratestack_sql::Projection {
                    value,
                    selected: selected.to_vec(),
                })
                .map_err(crate::error::cratestack_error_from_sqlx)
        })
        .collect()
}

impl<'a, M: 'static, PK: 'static> FindMany<'a, M, PK> {
    /// Restrict the SELECT to the named columns. See
    /// [`super::find_unique::FindUnique::select`] for the caller-side
    /// contract.
    pub fn select<I, C>(self, columns: I) -> ProjectedFindMany<'a, M, PK>
    where
        I: IntoIterator<Item = C>,
        C: IntoColumnName,
    {
        ProjectedFindMany {
            runtime: self.runtime,
            descriptor: self.descriptor,
            filters: self.filters,
            order_by: self.order_by,
            limit: self.limit,
            offset: self.offset,
            lock: self.lock,
            selected: columns
                .into_iter()
                .map(IntoColumnName::into_column_name)
                .collect(),
        }
    }
}
