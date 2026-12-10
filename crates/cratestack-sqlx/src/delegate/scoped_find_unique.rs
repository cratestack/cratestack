//! `ScopedFindUnique` + the projected exit `ScopedProjectedFindUnique`.

use cratestack_core::{CratestackContext, CratestackError};

use crate::{FindUnique, sqlx};

#[derive(Clone)]
pub struct ScopedFindUnique<'a, M: 'static, PK: 'static> {
    pub(super) request: FindUnique<'a, M, PK>,
    pub(super) ctx: CratestackContext,
}

impl<'a, M: 'static, PK: 'static> ScopedFindUnique<'a, M, PK> {
    pub(super) fn new(request: FindUnique<'a, M, PK>, ctx: CratestackContext) -> Self {
        Self { request, ctx }
    }

    /// A row lock (see `FindUnique::lock`) held until the transaction ends;
    /// `run_in_tx` only).
    pub fn lock(mut self, mode: crate::Lock) -> Self {
        self.request = self.request.lock(mode);
        self
    }

    /// See `.lock(..)`: fail at once instead of waiting for a locked row.
    pub fn nowait(mut self) -> Self {
        self.request = self.request.nowait();
        self
    }

    /// See `.lock(..)`: leave out rows another transaction has locked.
    pub fn skip_locked(mut self) -> Self {
        self.request = self.request.skip_locked();
        self
    }

    /// Shorthand for `.lock(Lock::Update)`.
    pub fn for_update(mut self) -> Self {
        self.request = self.request.for_update();
        self
    }

    /// See [`FindUnique::where_`].
    pub fn where_(mut self, filter: crate::Filter) -> Self {
        self.request = self.request.where_(filter);
        self
    }

    /// See [`FindUnique::where_expr`].
    pub fn where_expr(mut self, filter: crate::FilterExpr) -> Self {
        self.request = self.request.where_expr(filter);
        self
    }

    /// See [`FindUnique::where_row_not_distinct_from`].
    pub fn where_row_not_distinct_from(
        mut self,
        values: impl IntoIterator<Item = crate::SqlColumnValue>,
    ) -> Self {
        self.request = self.request.where_row_not_distinct_from(values);
        self
    }

    /// See [`FindUnique::as_detail`].
    pub fn as_detail(mut self) -> Self {
        self.request = self.request.as_detail();
        self
    }

    /// See [`FindUnique::as_list`].
    pub fn as_list(mut self) -> Self {
        self.request = self.request.as_list();
        self
    }

    pub fn preview_sql(&self) -> String {
        self.request.preview_sql()
    }

    pub fn preview_scoped_sql(&self) -> String {
        self.request.preview_scoped_sql(&self.ctx)
    }

    pub async fn run(self) -> Result<Option<M>, CratestackError>
    where
        for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow>,
        PK: Send + sqlx::Type<sqlx::Postgres> + for<'q> sqlx::Encode<'q, sqlx::Postgres>,
    {
        self.request.run(&self.ctx).await
    }

    pub async fn run_in_tx<'tx>(
        self,
        tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
    ) -> Result<Option<M>, CratestackError>
    where
        for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow>,
        PK: Send + sqlx::Type<sqlx::Postgres> + for<'q> sqlx::Encode<'q, sqlx::Postgres>,
    {
        self.request.run_in_tx(tx, &self.ctx).await
    }

    /// See [`FindUnique::select`].
    pub fn select<I, C>(self, columns: I) -> ScopedProjectedFindUnique<'a, M, PK>
    where
        I: IntoIterator<Item = C>,
        C: cratestack_sql::IntoColumnName,
    {
        ScopedProjectedFindUnique {
            request: self.request.select(columns),
            ctx: self.ctx,
        }
    }
}

#[derive(Clone)]
pub struct ScopedProjectedFindUnique<'a, M: 'static, PK: 'static> {
    request: crate::ProjectedFindUnique<'a, M, PK>,
    ctx: CratestackContext,
}

impl<'a, M: 'static, PK: 'static> ScopedProjectedFindUnique<'a, M, PK> {
    pub fn as_detail(mut self) -> Self {
        self.request = self.request.as_detail();
        self
    }

    pub fn as_list(mut self) -> Self {
        self.request = self.request.as_list();
        self
    }

    /// A row lock (see `FindUnique::lock`) held until the transaction ends;
    /// `run_in_tx` only).
    pub fn lock(mut self, mode: crate::Lock) -> Self {
        self.request = self.request.lock(mode);
        self
    }

    /// See `.lock(..)`: fail at once instead of waiting for a locked row.
    pub fn nowait(mut self) -> Self {
        self.request = self.request.nowait();
        self
    }

    /// See `.lock(..)`: leave out rows another transaction has locked.
    pub fn skip_locked(mut self) -> Self {
        self.request = self.request.skip_locked();
        self
    }

    /// Shorthand for `.lock(Lock::Update)`.
    pub fn for_update(mut self) -> Self {
        self.request = self.request.for_update();
        self
    }

    pub async fn run(self) -> Result<Option<cratestack_sql::Projection<M>>, CratestackError>
    where
        M: crate::FromPartialPgRow,
        PK: Send + sqlx::Type<sqlx::Postgres> + for<'q> sqlx::Encode<'q, sqlx::Postgres>,
    {
        self.request.run(&self.ctx).await
    }

    pub async fn run_in_tx<'tx>(
        self,
        tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
    ) -> Result<Option<cratestack_sql::Projection<M>>, CratestackError>
    where
        M: crate::FromPartialPgRow,
        PK: Send + sqlx::Type<sqlx::Postgres> + for<'q> sqlx::Encode<'q, sqlx::Postgres>,
    {
        self.request.run_in_tx(tx, &self.ctx).await
    }
}
