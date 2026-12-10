//! `find_unique(...).select([...])` — projected single-row read that
//! returns `Option<Projection<M>>`. Non-selected fields hold
//! `Default::default()` values; callers gate reads on
//! `Projection::is_selected(col)`.

use cratestack_core::{CratestackContext, CratestackError};
use cratestack_sql::{IntoColumnName, ReadSource};

use crate::query::support::{ReadPolicyKind, push_scoped_conditions};
use crate::{SqlxRuntime, sqlx};

use super::find_unique::FindUnique;

#[derive(Clone)]
pub struct ProjectedFindUnique<'a, M: 'static, PK: 'static> {
    runtime: &'a SqlxRuntime,
    descriptor: &'static dyn ReadSource<M, PK>,
    id: PK,
    filters: Vec<crate::FilterExpr>,
    selected: Vec<&'static str>,
    policy_kind: ReadPolicyKind,
    lock: super::RowLock,
}

impl<'a, M: 'static, PK: 'static> ProjectedFindUnique<'a, M, PK> {
    pub fn as_detail(mut self) -> Self {
        self.policy_kind = ReadPolicyKind::Detail;
        self
    }

    pub fn as_list(mut self) -> Self {
        self.policy_kind = ReadPolicyKind::List;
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

    pub async fn run(
        self,
        ctx: &CratestackContext,
    ) -> Result<Option<cratestack_sql::Projection<M>>, CratestackError>
    where
        M: crate::FromPartialPgRow,
        PK: Send + sqlx::Type<sqlx::Postgres> + for<'q> sqlx::Encode<'q, sqlx::Postgres>,
    {
        // Inside an `@isolation` procedure: run on its transaction
        // (docs/design/procedure-isolation.md §4).
        if let Some(bound) = self.runtime.bound() {
            return crate::bound::in_bound_savepoint!(bound, |sp| self.run_in_tx(sp, ctx));
        }
        self.lock.refuse_on_pool()?;
        let mut query = sqlx::QueryBuilder::<sqlx::Postgres>::new("SELECT ");
        query
            .push(self.descriptor.select_projection_subset(&self.selected))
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

        let row = query
            .build()
            .fetch_optional(self.runtime.pool())
            .await
            .map_err(crate::error::cratestack_error_from_sqlx)?;
        decode_optional(row, &self.selected)
    }

    pub async fn run_in_tx<'tx>(
        self,
        tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
        ctx: &CratestackContext,
    ) -> Result<Option<cratestack_sql::Projection<M>>, CratestackError>
    where
        M: crate::FromPartialPgRow,
        PK: Send + sqlx::Type<sqlx::Postgres> + for<'q> sqlx::Encode<'q, sqlx::Postgres>,
    {
        self.lock.validate()?;
        let mut query = sqlx::QueryBuilder::<sqlx::Postgres>::new("SELECT ");
        query
            .push(self.descriptor.select_projection_subset(&self.selected))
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

        let row = query
            .build()
            .fetch_optional(&mut **tx)
            .await
            .map_err(crate::error::cratestack_error_from_sqlx)?;
        decode_optional(row, &self.selected)
    }
}

fn decode_optional<M>(
    row: Option<sqlx::postgres::PgRow>,
    selected: &[&'static str],
) -> Result<Option<cratestack_sql::Projection<M>>, CratestackError>
where
    M: crate::FromPartialPgRow,
{
    match row {
        Some(row) => {
            let value = M::decode_partial_pg_row(&row, selected)
                .map_err(crate::error::cratestack_error_from_sqlx)?;
            Ok(Some(cratestack_sql::Projection {
                value,
                selected: selected.to_vec(),
            }))
        }
        None => Ok(None),
    }
}

impl<'a, M: 'static, PK: 'static> FindUnique<'a, M, PK> {
    /// Restrict the SELECT to the named columns. Resolves to
    /// `Option<Projection<M>>` rather than `Option<M>`; non-selected
    /// fields on the inner `M` hold `Default::default()`.
    pub fn select<I, C>(self, columns: I) -> ProjectedFindUnique<'a, M, PK>
    where
        I: IntoIterator<Item = C>,
        C: IntoColumnName,
    {
        ProjectedFindUnique {
            runtime: self.runtime,
            descriptor: self.descriptor,
            id: self.id,
            filters: self.filters,
            selected: columns
                .into_iter()
                .map(IntoColumnName::into_column_name)
                .collect(),
            policy_kind: self.policy_kind,
            lock: self.lock,
        }
    }
}
