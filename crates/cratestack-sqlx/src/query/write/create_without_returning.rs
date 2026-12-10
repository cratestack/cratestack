//! `CreateWithoutReturning`: a plain `INSERT` with no `RETURNING`
//! (cratestack#1443), for a role granted INSERT and nothing else (the
//! notification-outbox shape). `.create(..)` reads the row back with
//! `RETURNING`, which Postgres checks as a SELECT privilege.

use cratestack_core::{CratestackContext, CratestackError, ModelEventKind};

use crate::audit::RunInTxOutcome;
use crate::query::support::{PolicyDb, classify_unique_violation, push_bind_value};
use crate::{CreateModelInput, ModelDescriptor, SqlColumnValue, SqlxRuntime, sqlx};

use super::create_exec::authorized_create_values;

#[derive(Debug, Clone)]
pub struct CreateWithoutReturning<'a, M: 'static, PK: 'static, I> {
    pub(crate) runtime: &'a SqlxRuntime,
    pub(crate) descriptor: &'static ModelDescriptor<M, PK>,
    pub(crate) input: I,
}

impl<'a, M: 'static, PK: 'static, I> CreateWithoutReturning<'a, M, PK, I>
where
    I: CreateModelInput<M>,
{
    /// Approximate SQL preview: the insert, with no `RETURNING`.
    pub fn preview_sql(&self) -> String {
        let values = self.input.sql_values();
        let placeholders = (1..=values.len())
            .map(|index| format!("${index}"))
            .collect::<Vec<_>>()
            .join(", ");
        let columns = values
            .iter()
            .map(|value| value.column)
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "INSERT INTO {} ({columns}) VALUES ({placeholders})",
            self.descriptor.table_name,
        )
    }

    /// Run the insert. Create policies still apply; a unique violation
    /// is a `Conflict` error, exactly as for `.create(..)`.
    pub async fn run(self, ctx: &CratestackContext) -> Result<(), CratestackError> {
        self.ensure_supported()?;
        // Inside an `@isolation` procedure: run on its transaction.
        if let Some(bound) = self.runtime.bound() {
            return crate::bound::in_bound_savepoint!(bound, |sp| self.run_in_tx_inner(sp, ctx));
        }
        let values = authorized_create_values(
            PolicyDb::Pool(self.runtime.pool()),
            self.descriptor,
            self.input,
            ctx,
        )
        .await?;
        insert_without_returning(self.runtime.pool(), self.descriptor, &values).await
    }

    /// Like [`Self::run`] inside a caller-supplied transaction. There is
    /// no audit event to hand back, so no `RunInTxOutcome` payload.
    pub async fn run_in_tx<'tx>(
        self,
        tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
        ctx: &CratestackContext,
    ) -> Result<RunInTxOutcome<()>, CratestackError> {
        self.ensure_supported()?;
        self.run_in_tx_inner(tx, ctx).await?;
        Ok(RunInTxOutcome::new((), Vec::new()))
    }

    async fn run_in_tx_inner<'tx>(
        self,
        tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
        ctx: &CratestackContext,
    ) -> Result<(), CratestackError> {
        let values =
            authorized_create_values(PolicyDb::Conn(tx), self.descriptor, self.input, ctx).await?;
        insert_without_returning(&mut **tx, self.descriptor, &values).await
    }

    /// An `@@emit(created)` event and an `@@audit` entry both carry the
    /// inserted row, which this write never reads back.
    fn ensure_supported(&self) -> Result<(), CratestackError> {
        if self.descriptor.emits(ModelEventKind::Created) || self.descriptor.audit_enabled {
            return Err(CratestackError::Validation(
                "create_without_returning does not support models with @@emit(created) or \
                 @@audit: both record the inserted row, which this write does not read back; \
                 use .create(..)"
                    .to_owned(),
            ));
        }
        Ok(())
    }
}

async fn insert_without_returning<'e, E, M, PK>(
    executor: E,
    descriptor: &'static ModelDescriptor<M, PK>,
    values: &[SqlColumnValue],
) -> Result<(), CratestackError>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    let mut query = sqlx::QueryBuilder::<sqlx::Postgres>::new("INSERT INTO ");
    query.push(descriptor.table_name).push(" (");
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            query.push(", ");
        }
        query.push(value.column);
    }
    query.push(") VALUES (");
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            query.push(", ");
        }
        push_bind_value(&mut query, &value.value);
    }
    query.push(")");
    query
        .build()
        .execute(executor)
        .await
        .map(|_| ())
        .map_err(classify_unique_violation)
}
