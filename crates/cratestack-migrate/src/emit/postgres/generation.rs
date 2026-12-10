//! `ALTER COLUMN` for a column that becomes, stays or stops being an
//! identity or a stored generated column (`@identity`, `@generated`).

use std::fmt::Write as _;

use crate::ir::{AlterColumnDefault, ColumnDefault};

use super::defaults::render_default;
use super::idents::quote_ident;

fn is_generation(default: Option<&ColumnDefault>) -> bool {
    matches!(
        default,
        Some(ColumnDefault::Identity { .. } | ColumnDefault::Stored(_))
    )
}

/// Writes the statements for `alter` and returns true when either side is
/// an identity or a stored generated column; false leaves it to the plain
/// default handling.
pub(super) fn emit_alter_generation(sql: &mut String, alter: &AlterColumnDefault) -> bool {
    if !is_generation(alter.from.as_ref()) && !is_generation(alter.to.as_ref()) {
        return false;
    }
    let table = quote_ident(&alter.table);
    let column = quote_ident(&alter.column);
    let alter_column = format!("ALTER TABLE {table} ALTER COLUMN {column}");
    match (&alter.from, &alter.to) {
        (Some(ColumnDefault::Identity { .. }), Some(ColumnDefault::Identity { always })) => {
            let kind = if *always { "ALWAYS" } else { "BY DEFAULT" };
            writeln!(sql, "{alter_column} SET GENERATED {kind};").unwrap();
            return true;
        }
        (Some(ColumnDefault::Stored(_)), Some(ColumnDefault::Stored(expression))) => {
            writeln!(
                sql,
                "-- SET EXPRESSION needs PostgreSQL 17 or later; it rewrites {}.{}.\n\
                 {alter_column} SET EXPRESSION AS ({expression});",
                alter.table, alter.column
            )
            .unwrap();
            return true;
        }
        (Some(ColumnDefault::Identity { .. }), _) => {
            writeln!(sql, "{alter_column} DROP IDENTITY IF EXISTS;").unwrap();
        }
        (Some(ColumnDefault::Stored(_)), _) => {
            writeln!(sql, "{alter_column} DROP EXPRESSION IF EXISTS;").unwrap();
        }
        _ => {}
    }
    match &alter.to {
        Some(ColumnDefault::Identity { always }) => {
            let kind = if *always { "ALWAYS" } else { "BY DEFAULT" };
            // A column with a `DEFAULT` cannot also become an identity.
            writeln!(sql, "{alter_column} DROP DEFAULT;").unwrap();
            writeln!(sql, "{alter_column} ADD GENERATED {kind} AS IDENTITY;").unwrap();
        }
        Some(ColumnDefault::Stored(_)) => {
            writeln!(
                sql,
                "-- PostgreSQL cannot turn {0}.{1} into a generated column in place. \
                 Drop the column and add it again as `@generated`, in this file; \
                 its values are recomputed from the expression.",
                alter.table, alter.column
            )
            .unwrap();
        }
        to => {
            if let Some(rendered) = to.as_ref().and_then(render_default) {
                writeln!(sql, "{alter_column} SET DEFAULT {rendered};").unwrap();
            }
        }
    }
    true
}
