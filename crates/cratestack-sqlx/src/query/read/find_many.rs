//! `find_many` — typed multi-row read with filter / order /
//! pagination / `FOR UPDATE`. The `preview_*_sql` previews live in
//! [`super::find_many_preview`] to keep this file under budget.

use cratestack_core::{CratestackContext, CratestackError};
use cratestack_sql::ReadSource;

use crate::query::support::{ReadPolicyKind, push_order_and_paging, push_scoped_conditions};
use crate::{FilterExpr, OrderClause, SqlxRuntime, sqlx};

#[derive(Clone)]
pub struct FindMany<'a, M: 'static, PK: 'static> {
    pub(crate) runtime: &'a SqlxRuntime,
    /// Either a `&'static ModelDescriptor<M, PK>` (typical) or a
    /// `&'static ViewDescriptor<M, PK>` (view path). Both impl
    /// `ReadSource<M, PK>`.
    pub(crate) descriptor: &'static dyn ReadSource<M, PK>,
    pub(crate) filters: Vec<FilterExpr>,
    pub(crate) order_by: Vec<OrderClause>,
    pub(crate) limit: Option<i64>,
    pub(crate) offset: Option<i64>,
    pub(crate) lock: super::RowLock,
}

impl<'a, M: 'static, PK: 'static> FindMany<'a, M, PK> {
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

    /// Conditionally append a filter. `None` is a no-op so callers can
    /// pipe `FieldRef::match_optional(...)` results straight in
    /// without an `if let` ladder at every optional-param site.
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

    /// Row-lock every matched row until the transaction ends; `run_in_tx`
    /// only (`.run()` on the pool errors). See [`crate::Lock`].
    pub fn lock(mut self, mode: crate::Lock) -> Self {
        self.lock.set(mode);
        self
    }

    /// With [`Self::lock`]: fail at once (SQLSTATE `55P03`) on a locked row.
    pub fn nowait(mut self) -> Self {
        self.lock.nowait();
        self
    }

    /// With [`Self::lock`]: leave out rows another transaction has locked.
    pub fn skip_locked(mut self) -> Self {
        self.lock.skip_locked();
        self
    }

    /// Shorthand for `.lock(Lock::Update)`.
    pub fn for_update(self) -> Self {
        self.lock(crate::Lock::Update)
    }

    /// The query's filters, ordering and paging with **no** authorization
    /// scope: neither this model's read policy nor, inside relation
    /// filter/sort subqueries, the related model's. Use
    /// [`Self::preview_scoped_sql`] to see what actually executes.
    pub fn preview_sql(&self) -> String {
        super::find_many_preview::preview_sql(self)
    }

    /// The query as it executes for `ctx`, including the related read
    /// scope inside every relation filter/sort subquery.
    pub fn preview_scoped_sql(&self, ctx: &CratestackContext) -> String {
        super::find_many_preview::preview_scoped_sql(self, ctx)
    }

    pub async fn run(self, ctx: &CratestackContext) -> Result<Vec<M>, CratestackError>
    where
        for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow>,
    {
        // Inside an `@isolation` procedure: on its transaction (procedure-isolation.md §4).
        if let Some(bound) = self.runtime.bound() {
            return crate::bound::in_bound_savepoint!(bound, |sp| self.run_in_tx(sp, ctx));
        }
        self.lock.refuse_on_pool()?;
        let order_by = self.effective_order_by();
        let mut query = sqlx::QueryBuilder::<sqlx::Postgres>::new("SELECT ");
        query
            .push(self.descriptor.select_projection())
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
        push_order_and_paging(&mut query, &order_by, self.limit, self.offset, ctx);
        query.push(self.lock.sql());

        query
            .build_query_as::<M>()
            .fetch_all(self.runtime.pool())
            .await
            .map_err(crate::error::cratestack_error_from_sqlx)
    }

    /// Run inside a caller-supplied transaction. Required when pairing
    /// with [`Self::for_update`].
    pub async fn run_in_tx<'tx>(
        self,
        tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
        ctx: &CratestackContext,
    ) -> Result<Vec<M>, CratestackError>
    where
        for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow>,
    {
        self.lock.validate()?;
        let order_by = self.effective_order_by();
        let mut query = sqlx::QueryBuilder::<sqlx::Postgres>::new("SELECT ");
        query
            .push(self.descriptor.select_projection())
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
        push_order_and_paging(&mut query, &order_by, self.limit, self.offset, ctx);
        query.push(self.lock.sql());

        query
            .build_query_as::<M>()
            .fetch_all(&mut **tx)
            .await
            .map_err(crate::error::cratestack_error_from_sqlx)
    }

    pub(super) fn effective_order_by(&self) -> Vec<OrderClause> {
        let mut order_by = self.order_by.clone();
        let Some(direction) = order_by
            .iter()
            .find(|clause| clause.is_relation_scalar())
            .map(OrderClause::direction)
        else {
            return order_by;
        };

        if order_by
            .iter()
            .any(|clause| clause.targets_column(self.descriptor.primary_key()))
        {
            return order_by;
        }

        order_by.push(OrderClause::column(
            self.descriptor.primary_key(),
            direction,
        ));
        order_by
    }

    /// Side-load a to-one relation alongside the matched rows. Two
    /// queries, not a SQL JOIN, so the related-side read policy +
    /// soft-delete inherit from `find_many` for free.
    pub fn include<Rel, RelPK>(
        self,
        relation: cratestack_sql::RelationInclude<M, Rel, RelPK>,
    ) -> super::find_many_with::FindManyWith<'a, M, PK, Rel, RelPK>
    where
        Rel: 'static,
        RelPK: 'static,
    {
        super::find_many_with::FindManyWith::new(self, relation)
    }
}
