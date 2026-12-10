use std::fmt::Write;
use std::marker::PhantomData;

use cratestack_core::ModelEventKind;
use cratestack_policy::ReadPolicy;

mod column_lookup;
mod defaults;
mod embedded_defaults;
mod model_impls;
mod read_source;
mod subscribed;
mod unique_columns;
mod view;

#[cfg(test)]
mod tests_view;

pub use defaults::{CreateDefault, CreateDefaultType, GeneratedDefault, GeneratedValue};
pub use embedded_defaults::{DatabaseDefault, LiteralDefault};
pub use read_source::{ReadSource, WriteSource};
pub use subscribed::EventTarget;
pub use view::ViewDescriptor;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelColumn {
    pub rust_name: &'static str,
    pub sql_name: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct ModelDescriptor<M, PK> {
    pub schema_name: &'static str,
    pub table_name: &'static str,
    pub columns: &'static [ModelColumn],
    pub primary_key: &'static str,
    /// Every column of an `@@id([a, b, ...])` key, in declaration order;
    /// empty for a single-column `@id`. See [`ReadSource::key_columns`].
    pub composite_key_columns: &'static [&'static str],
    pub allowed_fields: &'static [&'static str],
    pub allowed_includes: &'static [&'static str],
    pub allowed_sorts: &'static [&'static str],
    pub read_allow_policies: &'static [ReadPolicy],
    pub read_deny_policies: &'static [ReadPolicy],
    pub detail_allow_policies: &'static [ReadPolicy],
    pub detail_deny_policies: &'static [ReadPolicy],
    pub create_allow_policies: &'static [ReadPolicy],
    pub create_deny_policies: &'static [ReadPolicy],
    pub update_allow_policies: &'static [ReadPolicy],
    pub update_deny_policies: &'static [ReadPolicy],
    pub delete_allow_policies: &'static [ReadPolicy],
    pub delete_deny_policies: &'static [ReadPolicy],
    pub create_defaults: &'static [CreateDefault],
    /// `@default(now())`, `uuid()`, `cuid()` columns; see [`GeneratedDefault`].
    pub generated_defaults: &'static [GeneratedDefault],
    /// Literal `@default` columns, which the embedded runtime binds itself;
    /// see [`LiteralDefault`]. The server leaves them to the migration's
    /// `DEFAULT` clause.
    pub literal_defaults: &'static [LiteralDefault],
    /// Required columns only the database can fill; see [`DatabaseDefault`].
    pub database_defaults: &'static [DatabaseDefault],
    pub emitted_events: &'static [ModelEventKind],
    /// `true` when the model declared `@@subscribe`: its events are also
    /// notified to the subscription backplane; see [`EventTarget`].
    pub subscribed: bool,
    /// Columns under a `@unique` or `@@unique` constraint; see
    /// [`ModelDescriptor::is_key_column`].
    pub unique_columns: &'static [&'static str],
    /// Column name of the optimistic-locking version field, set when the
    /// model declares an `@version` field. `None` for non-versioned models,
    /// which keeps update semantics unchanged.
    pub version_column: Option<&'static str>,
    /// `true` when the model declared `@@audit`. Mutations on audit-enabled
    /// models capture before/after snapshots and persist them into
    /// `cratestack_audit` inside the same transaction.
    pub audit_enabled: bool,
    /// SQL column names of fields declared `@pii`. The audit-log writer
    /// replaces these values with `"[redacted-pii]"` in the persisted JSON
    /// snapshots; a follow-up will extend the same redaction to error
    /// detail and tracing. `@pii` and `@sensitive` are off the per-op
    /// client contract (`cratestack_core`'s `DROPPED_ATTRIBUTES`) only while
    /// this stays audit-only: redacting a response, error or event body
    /// retypes a field on the wire, and must put both back on it (the
    /// `redaction_stays_in_the_audit_writer` test pins the readers).
    pub pii_columns: &'static [&'static str],
    /// SQL column names of fields declared `@sensitive`. Redacted in audit
    /// snapshots as `"[redacted-sensitive]"`.
    pub sensitive_columns: &'static [&'static str],
    /// Column name for the soft-delete timestamp. When `Some`, DELETE
    /// operations become UPDATE-of-`deleted_at` and every SELECT through
    /// `push_scoped_conditions` filters out rows where the column is
    /// non-null. Defaults to `Some("deleted_at")` when `@@soft_delete` is
    /// declared.
    pub soft_delete_column: Option<&'static str>,
    /// Retention window in days for soft-deleted rows. The runtime does
    /// not auto-GC; banks run their own scheduled job that deletes rows
    /// where `deleted_at < NOW() - retention`. Surfaced here so the GC
    /// can read the policy from one place.
    pub retention_days: Option<u32>,
    /// Columns the upsert primitive is allowed to overwrite on conflict.
    /// Populated by the macro to be every scalar column *except* the
    /// primary key, `created_at`, and the `@version` column. Empty when
    /// the model has no eligible columns (e.g. PK-only); in that case
    /// the macro doesn't emit an `UpsertModelInput` impl either, so this
    /// is just a belt-and-braces.
    pub upsert_update_columns: &'static [&'static str],
    _marker: PhantomData<fn() -> (M, PK)>,
}

impl<M, PK> ModelDescriptor<M, PK> {
    // The argument count mirrors the flat metadata struct this builds, not a
    // design that's worth threading through a builder pattern.
    #[allow(clippy::too_many_arguments)]
    pub const fn new(
        schema_name: &'static str,
        table_name: &'static str,
        columns: &'static [ModelColumn],
        primary_key: &'static str,
        allowed_fields: &'static [&'static str],
        allowed_includes: &'static [&'static str],
        allowed_sorts: &'static [&'static str],
        read_allow_policies: &'static [ReadPolicy],
        read_deny_policies: &'static [ReadPolicy],
        detail_allow_policies: &'static [ReadPolicy],
        detail_deny_policies: &'static [ReadPolicy],
        create_allow_policies: &'static [ReadPolicy],
        create_deny_policies: &'static [ReadPolicy],
        update_allow_policies: &'static [ReadPolicy],
        update_deny_policies: &'static [ReadPolicy],
        delete_allow_policies: &'static [ReadPolicy],
        delete_deny_policies: &'static [ReadPolicy],
        create_defaults: &'static [CreateDefault],
        emitted_events: &'static [ModelEventKind],
        version_column: Option<&'static str>,
        audit_enabled: bool,
        pii_columns: &'static [&'static str],
        sensitive_columns: &'static [&'static str],
        soft_delete_column: Option<&'static str>,
        retention_days: Option<u32>,
        upsert_update_columns: &'static [&'static str],
    ) -> Self {
        Self {
            schema_name,
            table_name,
            columns,
            primary_key,
            composite_key_columns: &[],
            allowed_fields,
            allowed_includes,
            allowed_sorts,
            read_allow_policies,
            read_deny_policies,
            detail_allow_policies,
            detail_deny_policies,
            create_allow_policies,
            create_deny_policies,
            update_allow_policies,
            update_deny_policies,
            delete_allow_policies,
            delete_deny_policies,
            create_defaults,
            generated_defaults: &[],
            literal_defaults: &[],
            database_defaults: &[],
            emitted_events,
            subscribed: false,
            unique_columns: &[],
            version_column,
            audit_enabled,
            pii_columns,
            sensitive_columns,
            soft_delete_column,
            retention_days,
            upsert_update_columns,
            _marker: PhantomData,
        }
    }

    pub fn emits(&self, operation: ModelEventKind) -> bool {
        self.emitted_events.contains(&operation)
    }

    pub fn select_projection(&self) -> String {
        let mut sql = String::new();
        for (index, column) in self.columns.iter().enumerate() {
            if index > 0 {
                sql.push_str(", ");
            }
            let _ = write!(sql, "{} AS \"{}\"", column.sql_name, column.rust_name);
        }
        sql
    }

    /// Like [`Self::select_projection`] but emits only the named
    /// columns, in the order they appear in the model descriptor.
    /// Unknown column names are silently dropped — the caller is
    /// expected to have validated the request via `FieldRef` already
    /// (typed-builder path) or via schema validation
    /// (string-name path). When no columns survive the filter, the
    /// primary key is emitted as a fallback so the SQL still binds
    /// at least one column to the projection.
    pub fn select_projection_subset(&self, columns: &[&str]) -> String {
        let mut sql = String::new();
        let mut emitted = false;
        for column in self.columns.iter() {
            if columns.contains(&column.sql_name) && {
                if emitted {
                    sql.push_str(", ");
                }
                let _ = write!(sql, "{} AS \"{}\"", column.sql_name, column.rust_name);
                emitted = true;
                true
            } {}
        }
        if !emitted {
            // Fallback: always project the primary key so the
            // emitted SQL is valid and downstream code can still
            // identify rows. Callers asking for an empty projection
            // are misusing the API — but we soft-handle it rather
            // than producing `SELECT FROM table` which PG rejects.
            for pk_column in self.columns.iter().filter(|column| {
                column.sql_name == self.primary_key
                    || self.composite_key_columns.contains(&column.sql_name)
            }) {
                if !sql.is_empty() {
                    sql.push_str(", ");
                }
                let _ = write!(sql, "{} AS \"{}\"", pk_column.sql_name, pk_column.rust_name);
            }
        }
        sql
    }
}

// `ReadSource` / `WriteSource` impls for `ModelDescriptor` live in
// `descriptor/model_impls.rs` — pulled out to keep this file under the
// 200-LoC ceiling.
