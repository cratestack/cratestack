//! `datasource { postgres_min_version = 18 }` (cratestack#1452) and the
//! features that need it.

use cratestack_core::schema::postgres_version::{self, postgres_min_version};
use cratestack_core::{Datasource, Schema};

use crate::diagnostics::{SchemaError, span_error};

/// Check the setting itself: a whole major version of at least
/// [`postgres_version::OLDEST`], and not on a SQLite datasource, where it
/// would promise a PostgreSQL feature set that does not exist.
pub(super) fn validate_postgres_min_version(
    schema: &Schema,
    datasource: &Datasource,
) -> Result<(), SchemaError> {
    let version = postgres_min_version(Some(datasource))
        .map_err(|message| span_error(format!("datasource: {message}"), datasource.span))?;
    if version.is_some() && super::datasource_provider(schema) == Some("sqlite") {
        return Err(span_error(
            format!(
                "datasource: `{}` is a PostgreSQL setting and cannot be used with \
                 `provider = \"sqlite\"`; remove it.",
                postgres_version::KEY
            ),
            datasource.span,
        ));
    }
    Ok(())
}

/// The message for a feature that needs `postgres_min_version >= needs`
/// when the schema does not set it that high, or `None` when it does.
/// `at` names the field, like ``field `Widget.id` ``.
pub(super) fn requires_min_version(
    schema: &Schema,
    at: &str,
    feature: &str,
    needs: u32,
) -> Option<String> {
    let set = postgres_min_version(schema.datasource.as_ref())
        .ok()
        .flatten();
    if set.is_some_and(|version| version >= needs) {
        return None;
    }
    let key = postgres_version::KEY;
    let current = match set {
        Some(version) => format!("it is {version}"),
        None => "it is not set".to_owned(),
    };
    Some(format!(
        "{at} uses `{feature}`, which needs PostgreSQL {needs}; set \
         `datasource db {{ {key} = {needs} }}` to say the database is at least that \
         version ({current})."
    ))
}

#[cfg(test)]
#[path = "postgres_min_version_tests.rs"]
mod tests;
