//! `@identity` and `@generated("<expr>")`: columns the database fills.
//!
//! The migration writes `GENERATED ... AS IDENTITY` or `GENERATED ALWAYS AS
//! (<expr>) STORED`, and no generated input writes the column
//! (`cratestack_core::schema::column_generation`). Each form is refused
//! where the clause could not be applied or would be ignored:
//!
//! - `@identity` takes no argument or `by_default`, and goes on a required
//!   `Int` or `BigInt`: an identity column is an integer and `NOT NULL`.
//! - `@generated` takes one quoted, non-blank SQL expression and goes on a
//!   scalar column.
//! - Neither goes beside the other, a `@default` (a column has one source
//!   for its value), `@computed` (not stored), `@relation` or `@version`
//!   (cratestack writes that column).

use std::collections::BTreeSet;

use cratestack_core::schema::{IDENTITY_FORMS, parse_generated, parse_identity};
use cratestack_core::{Field, TypeArity, field_attribute_name};

use crate::diagnostics::{SchemaError, span_error};

/// The names that give a column another source for its value.
const CONFLICTS: [&str; 5] = ["default", "computed", "relation", "version", "id"];

/// `@db_enforce` and the generated-column checks: the attributes that
/// decide what the migration writes for a column.
pub(super) fn validate_db_enforce(
    model_name: &str,
    field: &Field,
    model_names: &BTreeSet<&str>,
) -> Result<(), SchemaError> {
    super::db_enforce::validate_db_enforce(model_name, field)?;
    validate_column_generation(model_name, field, model_names)
}

fn validate_column_generation(
    model_name: &str,
    field: &Field,
    model_names: &BTreeSet<&str>,
) -> Result<(), SchemaError> {
    let at = format!("{model_name}.{}", field.name);
    let found = |name: &str| {
        field
            .attributes
            .iter()
            .find(|a| field_attribute_name(&a.raw) == Some(name))
    };
    let (identity, generated) = (found("identity"), found("generated"));
    let Some(attribute) = identity.or(generated) else {
        return Ok(());
    };
    let name = if identity.is_some() {
        "identity"
    } else {
        "generated"
    };
    let refuse = |why: String| Err(span_error(format!("field `{at}`: {why}"), attribute.span));
    if let (Some(_), Some(_)) = (identity, generated) {
        return refuse("`@identity` and `@generated` cannot both fill one column".to_owned());
    }
    for conflict in CONFLICTS {
        // `@id` beside `@identity` is the usual serial key.
        if conflict == "id" && name == "identity" {
            continue;
        }
        if found(conflict).is_some() {
            return refuse(format!(
                "`@{name}` cannot be combined with `@{conflict}`: the database fills this \
                 column, so a second source for its value would be ignored or refused"
            ));
        }
    }
    if model_names.contains(field.ty.name.as_str()) {
        return refuse(format!(
            "`@{name}` goes on a stored scalar column, not a relation"
        ));
    }
    if name == "identity" {
        if parse_identity(&attribute.raw).is_none() {
            return refuse(format!("`{}` is not {IDENTITY_FORMS}", attribute.raw));
        }
        if !matches!(field.ty.name.as_str(), "Int" | "BigInt")
            || field.ty.arity != TypeArity::Required
        {
            return refuse(
                "`@identity` goes on a required `Int` or `BigInt`: an identity column is a \
                 `NOT NULL` integer"
                    .to_owned(),
            );
        }
    } else {
        if parse_generated(&attribute.raw).is_none() {
            return refuse(format!(
                "`{}` is not `@generated(\"<sql expression>\")`: one quoted, non-empty \
                 expression",
                attribute.raw
            ));
        }
        if field.ty.arity == TypeArity::List {
            return refuse("`@generated` does not go on a list column".to_owned());
        }
    }
    Ok(())
}
