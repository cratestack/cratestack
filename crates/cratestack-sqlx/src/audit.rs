//! Postgres-backed audit log. Audit rows write inside the mutation's
//! transaction — you can never see a committed row whose audit entry
//! didn't also commit. Downstream fan-out (Kafka/Redis pubsub, a
//! webhook — none shipped by this crate, cratestack#473) goes through
//! an installed [`cratestack_core::AuditSink`] (see
//! [`crate::SqlxRuntime::with_audit_sink`]), dispatched by
//! [`dispatch_audit_sink`] from each write path's `run()` *after* its
//! owning transaction commits — never from inside the transaction
//! itself. This module (the `cratestack_audit` table insert) remains
//! the canonical, always-on record; the sink is a best-effort
//! projection of it, per [`cratestack_core::AuditSink`]'s own doc
//! comment.
//!
//! `run_in_tx` variants cannot dispatch on their own — they hand the
//! transaction back to the caller uncommitted, so there is no reliable
//! "after commit" point inside this crate to run at (cratestack#534).
//! Instead they return a [`RunInTxOutcome`] carrying the `AuditEvent`s
//! they already persisted, and [`dispatch_audit_sink`] is `pub` (not
//! `pub(crate)`) so a caller who owns the transaction can fan them out
//! itself once its own commit succeeds. See [`sink::dispatch_audit_sink`]'s
//! doc comment for the full contract, including why this is a real,
//! caller-driven opt-in rather than something the framework does for
//! you automatically (option (a) of cratestack#534, not option (b)).

mod before_image;
mod outcome;
mod redact;
mod schema;
mod sink;

use cratestack_core::{AuditActor, AuditEvent, AuditOperation, CratestackContext, CratestackError};

use crate::ModelDescriptor;
use crate::sqlx;

pub(crate) use before_image::{fetch_before_image, fetch_for_audit};
pub use outcome::RunInTxOutcome;
pub use redact::{primary_key_from_snapshot, redact_snapshot, snapshot_model};
pub use schema::AUDIT_TABLE_DDL;
pub(crate) use schema::ensure_audit_table;
pub use sink::dispatch_audit_sink;

/// Persist an audit event into the `cratestack_audit` table. Designed
/// to run inside the same transaction as the mutation it describes.
pub(crate) async fn enqueue_audit_event<'e, E>(
    executor: E,
    event: &AuditEvent,
) -> Result<(), CratestackError>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    let actor = serde_json::to_value(&event.actor)
        .map_err(|error| CratestackError::Codec(format!("encode audit actor: {error}")))?;
    sqlx::query(
        "INSERT INTO cratestack_audit (\
            event_id, schema_name, model, operation, primary_key, actor, \
            tenant, before, after, request_id, occurred_at\
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(event.event_id)
    .bind(&event.schema_name)
    .bind(&event.model)
    .bind(event.operation.as_str())
    .bind(&event.primary_key)
    .bind(actor)
    .bind(event.tenant.as_deref())
    .bind(event.before.as_ref())
    .bind(event.after.as_ref())
    .bind(event.request_id.as_deref())
    .bind(event.occurred_at)
    .execute(executor)
    .await
    .map(|_| ())
    .map_err(crate::error::cratestack_error_from_sqlx)
}

/// Derive an [`AuditActor`] from the [`CratestackContext`] active at
/// mutation time. Banks generally want the principal's id (`subject()`:
/// `sub`, then `actor.id`, then `id`), primary claims, and source IP if the
/// transport recorded one.
pub(crate) fn actor_from_context(ctx: &CratestackContext) -> AuditActor {
    AuditActor {
        id: ctx.subject().map(std::borrow::Cow::into_owned),
        claims: ctx.audit_claims_snapshot(),
        ip: ctx.client_ip().map(|s| s.to_owned()),
    }
}

fn field_names<M, PK>(
    descriptor: &'static ModelDescriptor<M, PK>,
    columns: &'static [&'static str],
) -> Vec<&'static str> {
    columns
        .iter()
        .map(|column| descriptor.rust_name_or(column))
        .collect()
}

/// Build an `AuditEvent` for a mutation just performed in a tx. The
/// caller passes the JSON snapshot(s) on hand (`before` for
/// updates/deletes, `after` for creates/updates) so this helper stays
/// decoupled from the SQL-row decoding path.
pub(crate) fn build_audit_event<M, PK>(
    descriptor: &'static ModelDescriptor<M, PK>,
    operation: AuditOperation,
    before: Option<serde_json::Value>,
    after: Option<serde_json::Value>,
    ctx: &CratestackContext,
) -> AuditEvent {
    let primary_key = after
        .as_ref()
        .or(before.as_ref())
        .map(|snapshot| {
            primary_key_from_snapshot(snapshot, descriptor.rust_name_or(descriptor.primary_key))
        })
        .unwrap_or(serde_json::Value::Null);
    // The snapshot is keyed by field name; the descriptor holds SQL names.
    let pii = field_names(descriptor, descriptor.pii_columns);
    let sensitive = field_names(descriptor, descriptor.sensitive_columns);
    let redact = |mut snapshot: serde_json::Value| {
        redact_snapshot(&mut snapshot, &pii, &sensitive);
        snapshot
    };
    let before = before.map(redact);
    let after = after.map(redact);
    AuditEvent {
        event_id: uuid::Uuid::new_v4(),
        // descriptor.schema_name historically holds the Rust ident;
        // surfaced as `model`. A schema-wide label will be wired in
        // when the parser exposes one.
        schema_name: String::new(),
        model: descriptor.schema_name.to_owned(),
        operation,
        primary_key,
        actor: actor_from_context(ctx),
        tenant: ctx.tenant_id().map(|s| s.to_owned()),
        before,
        after,
        request_id: ctx.request_id().map(|s| s.to_owned()),
        occurred_at: cratestack_core::DateTime::now(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_operation_string_is_lowercase() {
        assert_eq!(AuditOperation::Create.as_str(), "create");
        assert_eq!(AuditOperation::Update.as_str(), "update");
        assert_eq!(AuditOperation::Delete.as_str(), "delete");
    }
}
