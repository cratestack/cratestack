//! `find_unique` — single-row read by PK with optional `FOR UPDATE`
//! and a List/Detail policy-slot toggle.

use cratestack_core::{CratestackContext, CratestackError};
use cratestack_sql::ReadSource;

use crate::query::support::{ReadPolicyKind, preview_match, push_scoped_conditions};
use crate::render::render_read_policy_sql;
use crate::{SqlxRuntime, sqlx};

#[derive(Clone)]
pub struct FindUnique<'a, M: 'static, PK: 'static> {
    pub(crate) runtime: &'a SqlxRuntime,
    pub(crate) descriptor: &'static dyn ReadSource<M, PK>,
    pub(crate) id: PK,
    /// Extra caller filters (null-safe row match, ...), `AND`ed with the
    /// primary key and the read policy. Builders: `find_unique_filters.rs`.
    pub(crate) filters: Vec<crate::FilterExpr>,
    pub(crate) lock: super::RowLock,
    pub(crate) policy_kind: ReadPolicyKind,
}

impl<'a, M: 'static, PK: 'static> FindUnique<'a, M, PK> {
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

    /// Evaluate against the schema's `detail` policy slice (the
    /// default for `find_unique`). A no-op when called explicitly,
    /// kept for API symmetry with [`Self::as_list`].
    pub fn as_detail(mut self) -> Self {
        self.policy_kind = ReadPolicyKind::Detail;
        self
    }

    /// Evaluate against the schema's `read`/`list` policy slice
    /// instead of `detail`. Use when the call site needs list-style
    /// permission semantics on a unique-key lookup.
    pub fn as_list(mut self) -> Self {
        self.policy_kind = ReadPolicyKind::List;
        self
    }

    pub fn preview_sql(&self) -> String {
        let mut sql = format!(
            "SELECT {} FROM {} WHERE {}",
            self.descriptor.select_projection(),
            self.descriptor.table_name(),
            preview_match(&self.descriptor.key_columns(), 1),
        );
        sql.push_str(&self.render_filters(&mut (self.descriptor.key_columns().len() + 1)));
        sql.push_str(" LIMIT 1");
        sql.push_str(&self.lock.sql());
        sql
    }

    /// The caller filters as ` AND ..` clauses, numbering binds from `bind_index`.
    fn render_filters(&self, bind_index: &mut usize) -> String {
        let mut sql = String::new();
        for filter in &self.filters {
            sql.push_str(" AND ");
            crate::render::render_filter_expr_sql(filter, &mut sql, bind_index, None);
        }
        sql
    }

    pub fn preview_scoped_sql(&self, ctx: &CratestackContext) -> String {
        let mut sql = format!(
            "SELECT {} FROM {}",
            self.descriptor.select_projection(),
            self.descriptor.table_name(),
        );
        let mut bind_index = 1usize;
        let (allow, deny) = match self.policy_kind {
            ReadPolicyKind::List => (
                self.descriptor.read_allow_policies(),
                self.descriptor.read_deny_policies(),
            ),
            ReadPolicyKind::Detail => (
                self.descriptor.detail_allow_policies(),
                self.descriptor.detail_deny_policies(),
            ),
        };
        if let Some(policy_clause) = render_read_policy_sql(allow, deny, ctx, &mut bind_index) {
            sql.push_str(&format!(
                " WHERE {policy_clause} AND {}",
                preview_match(&self.descriptor.key_columns(), bind_index)
            ));
        } else {
            sql.push_str(&format!(
                " WHERE {}",
                preview_match(&self.descriptor.key_columns(), bind_index)
            ));
        }
        bind_index += self.descriptor.key_columns().len();
        sql.push_str(&self.render_filters(&mut bind_index));
        sql.push_str(" LIMIT 1");
        sql.push_str(&self.lock.sql());
        sql
    }

    pub async fn run(self, ctx: &CratestackContext) -> Result<Option<M>, CratestackError>
    where
        for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow>,
        PK: Send + crate::PgKey,
    {
        // Inside an `@isolation` procedure: run on its transaction
        // (docs/design/procedure-isolation.md §4).
        if let Some(bound) = self.runtime.bound() {
            return crate::bound::in_bound_savepoint!(bound, |sp| self.run_in_tx(sp, ctx));
        }
        self.lock.refuse_on_pool()?;
        let mut query = sqlx::QueryBuilder::<sqlx::Postgres>::new("SELECT ");
        query
            .push(self.descriptor.select_projection())
            .push(" FROM ")
            .push(self.descriptor.table_name());
        push_scoped_conditions(
            &mut query,
            self.descriptor,
            &self.filters,
            Some((self.descriptor.primary_key(), self.id)),
            ctx,
            self.policy_kind,
        );
        query.push(" LIMIT 1");
        query.push(self.lock.sql());

        query
            .build_query_as::<M>()
            .fetch_optional(self.runtime.pool())
            .await
            .map_err(crate::error::cratestack_error_from_sqlx)
    }

    pub async fn run_in_tx<'tx>(
        self,
        tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
        ctx: &CratestackContext,
    ) -> Result<Option<M>, CratestackError>
    where
        for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow>,
        PK: Send + crate::PgKey,
    {
        self.lock.validate()?;
        let mut query = sqlx::QueryBuilder::<sqlx::Postgres>::new("SELECT ");
        query
            .push(self.descriptor.select_projection())
            .push(" FROM ")
            .push(self.descriptor.table_name());
        push_scoped_conditions(
            &mut query,
            self.descriptor,
            &self.filters,
            Some((self.descriptor.primary_key(), self.id)),
            ctx,
            self.policy_kind,
        );
        query.push(" LIMIT 1");
        query.push(self.lock.sql());

        query
            .build_query_as::<M>()
            .fetch_optional(&mut **tx)
            .await
            .map_err(crate::error::cratestack_error_from_sqlx)
    }
}
