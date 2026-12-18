//! `@db.SmallInt` and `@db.Integer`: which fields can bind to a 16- or
//! 32-bit Postgres integer column (cratestack#1448).
//!
//! The parser records the width on the field's type (`Int` with
//! `int_args = [16]` or `[32]`, `cratestack_core::schema::int_width`). Each
//! form is refused where the width would have no storage or no meaning:
//!
//! - on any type but `Int`, and on a list field (an array column is `bigint[]`);
//! - on a `sqlite` datasource, whose integers are all 64-bit;
//! - beside another width, or beside `@version` (cratestack adds one to it
//!   in SQL, where an `i16` would overflow with no signal);
//!
//! `Int(16)` is not a type: it is what the parser records, never a spelling.

use cratestack_core::schema::int_width::IntWidth;
use cratestack_core::{Field, Schema, TypeArity, field_attribute_name};

use crate::diagnostics::{SchemaError, span_error};

pub(super) fn validate_int_width(
    schema: &Schema,
    model_name: &str,
    field: &Field,
) -> Result<(), SchemaError> {
    let at = format!("{model_name}.{}", field.name);
    let widths: Vec<_> = field
        .attributes
        .iter()
        .filter_map(|a| IntWidth::from_attribute(&a.raw).map(|w| (w, a)))
        .collect();
    let Some(&(width, attribute)) = widths.first() else {
        if field.ty.name == "Int" && !field.ty.int_args.is_empty() {
            return Err(span_error(
                format!(
                    "field `{at}`: `Int({})` is not a type. Write `Int @db.SmallInt` for a \
                     16-bit column or `Int @db.Integer` for a 32-bit one",
                    field.ty.int_args.first().copied().unwrap_or_default(),
                ),
                field.ty.name_span,
            ));
        }
        return Ok(());
    };
    let name = attribute.raw.as_str();
    let refuse = |why: String| Err(span_error(format!("field `{at}`: {why}"), attribute.span));
    if widths.len() > 1 {
        return refuse("`@db.SmallInt` and `@db.Integer` cannot both be written".to_owned());
    }
    if field.ty.name != "Int" || field.ty.int_args != [width.bits()] {
        return refuse(format!(
            "`{name}` goes on an `Int` field, not `{}`: it binds the field to a {} column",
            field.ty.name,
            width.sql_type(),
        ));
    }
    if field.ty.arity == TypeArity::List {
        return refuse(format!(
            "`{name}` is not supported on `Int[]`: a list is a `bigint[]` column"
        ));
    }
    if super::datasource_provider(schema) == Some("sqlite") {
        return refuse(format!(
            "`{name}` is not supported on a `sqlite` datasource: every SQLite integer is \
             64-bit, so a narrower column does not exist. Use a plain `Int`, or a `postgresql` \
             datasource"
        ));
    }
    let attributes = || {
        field
            .attributes
            .iter()
            .map(|a| (field_attribute_name(&a.raw), a))
    };
    if attributes().any(|(n, _)| n == Some("version")) {
        return refuse(format!(
            "`{name}` cannot be combined with `@version`: the version is incremented in SQL, \
             and a {} column would overflow with no signal",
            width.sql_type()
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "int_width_tests.rs"]
mod tests;
