//! Write primitives — single-row `Create`/`Update`/`Delete`/`Upsert`
//! and predicate-driven bulk `UpdateMany`/`DeleteMany`. Every path
//! emits audit + event-outbox rows inside the same transaction as the
//! mutation, so a committed row always has its audit entry too.

mod bulk_bound;
mod claim;
mod claim_exec;
mod create;
mod create_exec;
mod create_without_returning;
mod delete;
mod delete_exec;
mod delete_many;
mod delete_many_exec;
mod insert_if_absent;
mod insert_if_absent_exec;
mod insert_if_absent_no_returning;
mod insert_if_absent_read_back;
mod preview;
mod set_expr_sql;
mod update;
mod update_exec;
mod update_many;
mod update_many_exec;
mod update_many_run;
mod update_run;
mod upsert;
mod upsert_do_nothing;
mod upsert_do_nothing_authorize;
mod upsert_do_nothing_exec;
mod upsert_do_nothing_insert;
mod upsert_do_nothing_probe;
mod upsert_do_nothing_sql;
mod upsert_do_update_sql;
mod upsert_exec;
mod upsert_outcome;
mod upsert_predicate_probe;
mod upsert_predicate_probe_error;
mod upsert_predicate_probe_savepoint;
mod upsert_prepare;
mod upsert_resolve;
mod upsert_sql;

pub use claim::{Claim, ClaimSet};
pub use create::CreateRecord;
pub use create_exec::create_record_with_executor;
pub use create_without_returning::CreateWithoutReturning;
pub use delete::DeleteRecord;
pub use delete_many::DeleteMany;
pub use insert_if_absent::InsertIfAbsent;
pub use preview::{render_update_many_preview_sql, render_update_preview_sql};
pub use update::{UpdateRecord, UpdateRecordSet};
pub use update_exec::update_record_with_executor;
pub use update_many::{NoValues, UpdateMany, UpdateManySet};
pub use upsert::UpsertRecord;
pub use upsert_do_nothing::UpsertRecordDoNothing;
pub use upsert_outcome::UpsertOutcome;
