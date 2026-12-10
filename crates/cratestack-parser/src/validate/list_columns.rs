//! Which list-valued model fields (`String[]`, `Uuid[]`, ...) can be stored.
//!
//! A list-valued scalar is a native Postgres array column (`text[]`,
//! `uuid[]`, `bigint[]`, ...), bound and decoded by `cratestack-sqlx`
//! (cratestack#1448). Everything else is refused here, at the field that
//! causes it, instead of panicking at `include_server_schema!` expansion
//! (cratestack#229).

use std::collections::BTreeSet;

use cratestack_core::{Field, Schema, TypeArity};

use crate::diagnostics::{SchemaError, span_error};

/// The element types an array column can hold: each has a typed `SqlValue`
/// array bind and a `sqlx` array decode.
const ARRAY_ELEMENTS: &[&str] = &[
    "String", "Cuid", "Int", "BigInt", "Float", "Boolean", "Uuid", "DateTime",
];

/// A list-valued scalar on a `datasource`-bearing model must be an array
/// column on a Postgres datasource, over one of [`ARRAY_ELEMENTS`].
///
/// Scoped to `datasource`-bearing schemas: one without can only be consumed
/// through `include_client_schema!`, which never binds SQL values, so a
/// list-valued field is fine there. A list whose type is another model is a
/// to-many `@relation`, validated in [`super::models::validate_field_relation`].
pub(super) fn validate_field_list_arity_support(
    schema: &Schema,
    model_name: &str,
    model_names: &BTreeSet<&str>,
    field: &Field,
) -> Result<(), SchemaError> {
    if schema.datasource.is_none()
        || field.ty.arity != TypeArity::List
        || model_names.contains(field.ty.name.as_str())
    {
        return Ok(());
    }
    let ty = &field.ty.name;
    let refuse = |why: &str| {
        Err(span_error(
            format!(
                "model `{model_name}` field `{}`: `{ty}[]` {why}",
                field.name
            ),
            field.span,
        ))
    };
    if schema.enums.iter().any(|e| &e.name == ty) {
        return refuse(
            "is not supported: enum arrays are not stored yet. Use a single enum value, a \
             `String[]` of its variants, or a to-many `@relation`.",
        );
    }
    if !ARRAY_ELEMENTS.contains(&ty.as_str()) {
        return refuse(&format!(
            "is not supported: an array column holds {}. Use a single `{ty}` value or a \
             to-many `@relation`.",
            ARRAY_ELEMENTS.join(", "),
        ));
    }
    if super::datasource_provider(schema) == Some("sqlite") {
        return refuse(
            "is not supported on a `sqlite` datasource: SQLite has no array type, so the list \
             would have no storage (and `include_embedded_schema!` has no bind for it). Use a \
             `postgresql` datasource, a `Json` column, or a to-many `@relation`.",
        );
    }
    Ok(())
}
