//! `.bind(ctx)`-scoped wrapper for `.create_without_returning(..)`
//! (cratestack#1443); see [`CreateWithoutReturning`].

use cratestack_core::{CratestackContext, CratestackError};

use crate::audit::RunInTxOutcome;
use crate::{CreateModelInput, CreateWithoutReturning, sqlx};

#[derive(Debug, Clone)]
pub struct ScopedCreateWithoutReturning<'a, M: 'static, PK: 'static, I> {
    request: CreateWithoutReturning<'a, M, PK, I>,
    ctx: CratestackContext,
}

impl<'a, M: 'static, PK: 'static, I> ScopedCreateWithoutReturning<'a, M, PK, I> {
    pub(super) fn new(
        request: CreateWithoutReturning<'a, M, PK, I>,
        ctx: CratestackContext,
    ) -> Self {
        Self { request, ctx }
    }
}

impl<'a, M: 'static, PK: 'static, I> ScopedCreateWithoutReturning<'a, M, PK, I>
where
    I: CreateModelInput<M>,
{
    pub fn preview_sql(&self) -> String {
        self.request.preview_sql()
    }

    pub async fn run(self) -> Result<(), CratestackError> {
        self.request.run(&self.ctx).await
    }

    pub async fn run_in_tx<'tx>(
        self,
        tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
    ) -> Result<RunInTxOutcome<()>, CratestackError> {
        self.request.run_in_tx(tx, &self.ctx).await
    }
}
