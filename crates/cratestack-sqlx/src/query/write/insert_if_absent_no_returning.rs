//! `insert_if_absent` without `RETURNING` (cratestack#1443): one
//! `INSERT ... ON CONFLICT DO NOTHING`, and the row count says whether
//! this call inserted. `RETURNING` needs SELECT privilege, so this is
//! the form for a role granted INSERT and nothing else.

use cratestack_core::{CratestackContext, CratestackError, ModelEventKind};

use crate::audit::RunInTxOutcome;
use crate::query::support::{PolicyDb, classify_unique_violation};
use crate::{CreateModelInput, InsertIfAbsent, sqlx};

use super::create_exec::authorized_create_values;
use super::upsert_do_nothing_sql::insert_on_conflict_do_nothing;

impl<'a, M: 'static, PK: 'static, I> InsertIfAbsent<'a, M, PK, I>
where
    I: CreateModelInput<M>,
{
    /// Run as a bare `INSERT ... ON CONFLICT DO NOTHING`, returning
    /// `true` when this call inserted the row and `false` when a
    /// conflict skipped it. Needs INSERT privilege only. There is no
    /// read-back, so any conflict target works, including
    /// `ConflictTarget::any()` and `ConflictTarget::expression(..)`.
    ///
    /// Models with `@@emit(created)` or `@@audit` are refused: both
    /// record the inserted row, which this form does not read back.
    pub async fn run_without_returning(
        self,
        ctx: &CratestackContext,
    ) -> Result<bool, CratestackError> {
        self.ensure_no_returning_supported()?;
        if let Some(bound) = self.runtime.bound() {
            return crate::bound::in_bound_savepoint!(bound, |sp| self
                .run_in_tx_without_returning_inner(sp, ctx));
        }
        let values = authorized_create_values(
            PolicyDb::Pool(self.runtime.pool()),
            self.descriptor,
            self.input,
            ctx,
        )
        .await?;
        execute(
            self.runtime.pool(),
            self.descriptor,
            &values,
            self.conflict_target,
        )
        .await
    }

    /// [`Self::run_without_returning`] inside a caller-supplied
    /// transaction.
    pub async fn run_in_tx_without_returning<'tx>(
        self,
        tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
        ctx: &CratestackContext,
    ) -> Result<RunInTxOutcome<bool>, CratestackError> {
        self.ensure_no_returning_supported()?;
        let inserted = self.run_in_tx_without_returning_inner(tx, ctx).await?;
        Ok(RunInTxOutcome::new(inserted, Vec::new()))
    }

    async fn run_in_tx_without_returning_inner<'tx>(
        self,
        tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
        ctx: &CratestackContext,
    ) -> Result<bool, CratestackError> {
        let values =
            authorized_create_values(PolicyDb::Conn(tx), self.descriptor, self.input, ctx).await?;
        execute(&mut **tx, self.descriptor, &values, self.conflict_target).await
    }

    fn ensure_no_returning_supported(&self) -> Result<(), CratestackError> {
        self.conflict_target.validate()?;
        if self.descriptor.emits(ModelEventKind::Created) || self.descriptor.audit_enabled {
            return Err(CratestackError::Validation(
                "insert_if_absent(..).run_without_returning does not support models with \
                 @@emit(created) or @@audit: both record the inserted row, which this form does \
                 not read back; use .run(..)"
                    .to_owned(),
            ));
        }
        Ok(())
    }
}

async fn execute<'e, E, M, PK>(
    executor: E,
    descriptor: &'static crate::ModelDescriptor<M, PK>,
    values: &[crate::SqlColumnValue],
    conflict_target: crate::ConflictTarget,
) -> Result<bool, CratestackError>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    let mut query = insert_on_conflict_do_nothing(descriptor, values, conflict_target);
    let done = query
        .build()
        .execute(executor)
        .await
        .map_err(classify_unique_violation)?;
    Ok(done.rows_affected() > 0)
}
