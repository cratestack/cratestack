//! Per-field projection: scalar/enum/user-defined type detection,
//! arity mapping, default-value parsing.

use std::collections::{HashMap, HashSet};

use cratestack_core::schema::IdentityKind;
use cratestack_core::schema::default_literal::literal_default;
use cratestack_core::schema::default_markers::default_inner;
use cratestack_core::{EnumDecl, Field, TypeArity};

use crate::ir::{Column, ColumnArity, ColumnDefault, ColumnType};

pub(super) fn field_to_column(
    field: &Field,
    known_enums: &HashMap<&str, &EnumDecl>,
    known_types: &HashSet<&str>,
) -> Column {
    let primary_key = field_has_id(field);
    let arity = match field.ty.arity {
        TypeArity::Required => ColumnArity::Required,
        TypeArity::Optional => ColumnArity::Optional,
        TypeArity::List => ColumnArity::List,
    };

    let ty_name = field.ty.name.as_str();
    let ty = if let Some(dimension) = field.ty.vector_dim() {
        ColumnType::Vector(dimension)
    } else if field.ty.is_spatial() {
        ColumnType::Spatial {
            geography: field.ty.is_geography(),
            // Canonicalise here rather than at parse time so the
            // snapshot records one spelling regardless of how the field
            // was cased in `.cstack` — otherwise re-casing a subtype
            // would show up as a spurious column-type change.
            subtype: field
                .ty
                .spatial_subtype()
                .and_then(cratestack_core::canonical_geometry_subtype)
                .map(str::to_owned),
            srid: field.ty.spatial_srid(),
        }
    } else if let Some(decl) = known_enums.get(ty_name) {
        if decl.is_ordinal() {
            ColumnType::OrdinalEnum(ty_name.to_owned())
        } else {
            ColumnType::Enum(ty_name.to_owned())
        }
    } else if known_types.contains(ty_name) {
        ColumnType::UserDefined(ty_name.to_owned())
    } else if let Some(width) = field.ty.int_width() {
        ColumnType::Scalar(super::int_scalar::scalar_for_width(width).to_owned())
    } else {
        ColumnType::Scalar(ty_name.to_owned())
    };

    let default = generation_default(field)
        .or_else(|| field_default(field))
        .map(|default| match default {
            ColumnDefault::Literal(inner) => {
                literal_sql(inner, field, &ty, known_enums.get(ty_name))
            }
            other => other,
        });

    Column {
        name: field.sql_column_name(),
        ty,
        arity,
        default,
        primary_key,
    }
}

/// A literal default as the SQL literal it stands for (cratestack#1234):
/// a string single-quoted, an enum its quoted name or its ordinal.
/// `cratestack check` refuses a literal that does not fit its field; this
/// crate can run without validation, so one that does not fit keeps the
/// handling it had before.
fn literal_sql(
    inner: String,
    field: &Field,
    ty: &ColumnType,
    decl: Option<&&EnumDecl>,
) -> ColumnDefault {
    if let Ok(literal) = literal_default(&inner, &field.ty, decl.copied()) {
        return ColumnDefault::Literal(literal.sql);
    }
    let default = ColumnDefault::Literal(inner);
    match (ty, decl) {
        (ColumnType::Enum(_), _) => quote_bare_literal(default),
        (ColumnType::OrdinalEnum(_), Some(decl)) => ordinal_literal(default, decl),
        _ => default,
    }
}

/// Normalise an enum column's literal default into a quoted SQL string
/// literal.
///
/// Enum variants are written bare in `.cstack` (`@default(pending)`),
/// but a bareword in a `DEFAULT` clause parses as a *column reference*,
/// not a value — Postgres rejects it outright with "cannot use column
/// reference in DEFAULT expression", and SQLite rejects it too. See
/// issue #227.
///
/// Normalising here rather than in each emitter keeps the quoting in
/// one place and keeps both sides of a `prev`/`next` default
/// comparison in the same form, so no spurious `AlterColumnDefault`
/// is produced. Only enum columns are touched: a bare literal on a
/// scalar column may legitimately be an unquoted SQL keyword such as
/// `CURRENT_TIMESTAMP`, which must not be quoted.
fn quote_bare_literal(default: ColumnDefault) -> ColumnDefault {
    match default {
        ColumnDefault::Literal(value) if !is_quoted(&value) => {
            ColumnDefault::Literal(format!("'{}'", value.replace('\'', "''")))
        }
        other => other,
    }
}

/// An ordinal enum column's `@default(Pending)` is the variant's number:
/// `DEFAULT 1`. A default naming no variant is left as it is; the parser's
/// default checks report it.
fn ordinal_literal(default: ColumnDefault, decl: &EnumDecl) -> ColumnDefault {
    match default {
        ColumnDefault::Literal(value) => {
            let name = value.trim_matches('\'');
            match decl.ordinal_of(name) {
                Some(ordinal) => ColumnDefault::Literal(ordinal.to_string()),
                None => ColumnDefault::Literal(value),
            }
        }
        other => other,
    }
}

fn is_quoted(value: &str) -> bool {
    value.len() >= 2 && value.starts_with('\'') && value.ends_with('\'')
}

/// True for any `@id`-tagged field — the shared, exact
/// [`Field::is_primary_key`] match every consumer uses (cratestack#1074) —
/// with no cap on how many fields on
/// the model this returns true for — `cratestack-parser`'s
/// `validate_models` is what enforces "at most one field-level `@id`"
/// (issue #536), before a schema with more than one ever reaches this
/// function. Two `@id`-tagged columns reaching `project_model` would
/// otherwise silently produce a multi-column `PRIMARY KEY`, bypassing
/// the same #136 restriction `@@id([...])` is rejected for at macro
/// expansion.
fn field_has_id(field: &Field) -> bool {
    field.is_primary_key()
}

pub(super) fn field_has_unique(field: &Field) -> bool {
    field
        .attributes
        .iter()
        .any(|attribute| attribute.raw == "@unique" || attribute.raw.starts_with("@unique("))
}

pub(super) fn is_relation_field(field: &Field) -> bool {
    field
        .attributes
        .iter()
        .any(|attribute| attribute.raw.starts_with("@relation("))
}

/// `@computed` / `@computed(params: <Type>?)` fields are resolved at
/// response time and never stored — see `docs/design/computed-fields.md`.
/// They must never produce a column or participate in DDL diffing, the
/// same way relation virtual fields don't (mirrors [`is_relation_field`]).
pub(super) fn is_computed_field(field: &Field) -> bool {
    cratestack_core::is_computed_field(field)
}

/// `@identity` and `@generated(...)`: the database fills the column, and
/// the parser refuses either beside a `@default`.
fn generation_default(field: &Field) -> Option<ColumnDefault> {
    if let Some(kind) = field.identity() {
        return Some(ColumnDefault::Identity {
            always: kind == IdentityKind::Always,
        });
    }
    field.generated_expression().map(ColumnDefault::Stored)
}

fn field_default(field: &Field) -> Option<ColumnDefault> {
    // Classified by `cratestack_core::schema::default_functions`, the same
    // classifier the parser validates with, so the two cannot disagree.
    // This crate is callable without validation, so every spelling of a
    // marker or a cratestack builtin is classified here too, never passed
    // through as SQL; snapshots get the same treatment when they are read
    // (`ColumnDefault`'s `Deserialize`).
    let inner = default_inner(field)?;
    if inner.is_empty() {
        return None;
    }
    ColumnDefault::from_inner(inner)
}
