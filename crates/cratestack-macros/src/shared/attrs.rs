//! Field-attribute predicates: `@id`, `@readonly`, `@server_only`,
//! `@pii`, `@sensitive`, `@version`, `@computed`, `@default(...)`, plus
//! the comparison-support check used by query-filter generation.

use cratestack_core::{Field, Model, TypeArity};

/// Whether the untyped `?where=` route offers `lt`/`lte`/`gt`/`gte` on this
/// field. `BigInt` is ordered like `Int`: the comparison runs on the column
/// (`INT8`), and the operand is parsed by the canonical `BigInt` grammar.
pub(crate) fn supports_comparison(field: &Field) -> bool {
    field.ty.arity == TypeArity::Required
        && matches!(
            field.ty.name.as_str(),
            "String" | "Cuid" | "Int" | "BigInt" | "Float" | "DateTime" | "Decimal" | "Uuid"
        )
}

/// Field carries `@computed` (bare) or `@computed(params: <Type>?)`.
/// `@computed` replaced the pre-existing `@custom` attribute — see
/// `docs/design/computed-fields.md` — which was removed because nothing
/// ever invoked its resolver trait; `@computed` fields are resolved at
/// response-composition time. Thin re-export of `cratestack_core`'s
/// canonical predicate — see its doc comment for why the string match
/// must live in exactly one place.
pub(crate) fn is_computed_field(field: &Field) -> bool {
    cratestack_core::is_computed_field(field)
}

pub(crate) fn is_primary_key(field: &Field) -> bool {
    field.is_primary_key()
}

pub(crate) fn is_paged_model(model: &Model) -> bool {
    model
        .attributes
        .iter()
        .any(|attribute| attribute.raw == "@@paged")
}

/// Field carries `@readonly`, or `@identity` / `@generated`: the column
/// is written by the database, so no create or update input carries it.
pub(crate) fn is_readonly_field(field: &Field) -> bool {
    field.is_database_generated()
        || field
            .attributes
            .iter()
            .any(|attribute| attribute.raw == "@readonly")
}

/// Field carries `@server_only`.
pub(crate) fn is_server_only_field(field: &Field) -> bool {
    field
        .attributes
        .iter()
        .any(|attribute| attribute.raw == "@server_only")
}

/// Field carries `@pii` — redacted in audit log.
pub(crate) fn is_pii_field(field: &Field) -> bool {
    field
        .attributes
        .iter()
        .any(|attribute| attribute.raw == "@pii")
}

/// Field carries `@sensitive` — redacted in audit log.
pub(crate) fn is_sensitive_field(field: &Field) -> bool {
    field
        .attributes
        .iter()
        .any(|attribute| attribute.raw == "@sensitive")
}

fn has_default(field: &Field) -> bool {
    field
        .attributes
        .iter()
        .any(|attribute| attribute.raw.starts_with("@default"))
}

pub(crate) fn auth_default_field(field: &Field) -> Option<&str> {
    field.attributes.iter().find_map(|attribute| {
        let inner = attribute
            .raw
            .trim()
            .strip_prefix("@default(")?
            .strip_suffix(')')?
            .trim();
        inner.strip_prefix("auth().").map(str::trim)
    })
}

/// The database or the auth context fills the column: a `@default`, or
/// `@identity` / `@generated`, which no generated create writes.
pub(crate) fn is_generated_on_create(field: &Field) -> bool {
    has_default(field) || field.is_database_generated()
}

/// Field carries `@version` — the optimistic-lock column.
pub(crate) fn is_version_field(field: &Field) -> bool {
    field
        .attributes
        .iter()
        .any(|attribute| attribute.raw == "@version")
}
