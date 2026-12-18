//! CHECK-constraint DDL: ADD / DROP plus predicate rendering for
//! `@range`, `@length`, `@iso4217` carried into the runtime via
//! `@db_enforce`.

use std::fmt::Write as _;

use crate::ir::{AddCheck, CheckKind, DropCheck};

use super::idents::quote_ident;

pub(super) fn emit_add_check(sql: &mut String, check: &AddCheck) {
    writeln!(
        sql,
        "ALTER TABLE {} ADD CONSTRAINT {} CHECK ({});",
        quote_ident(&check.table),
        quote_ident(&check.name),
        render_check_predicate_postgres(&check.column, &check.kind)
    )
    .unwrap();
}

/// The first half of the two-step form (cratestack#1452): the CHECK is
/// enforced for new and updated rows at once, existing rows are checked later
/// by `VALIDATE CONSTRAINT`.
pub(super) fn emit_add_check_not_valid(sql: &mut String, check: &AddCheck) {
    writeln!(
        sql,
        "ALTER TABLE {} ADD CONSTRAINT {} CHECK ({}) NOT VALID;",
        quote_ident(&check.table),
        quote_ident(&check.name),
        render_check_predicate_postgres(&check.column, &check.kind)
    )
    .unwrap();
}

pub(super) fn emit_drop_check(sql: &mut String, check: &DropCheck) {
    writeln!(
        sql,
        "ALTER TABLE {} DROP CONSTRAINT {};",
        quote_ident(&check.table),
        quote_ident(&check.name)
    )
    .unwrap();
}

fn render_check_predicate_postgres(column: &str, kind: &CheckKind) -> String {
    let c = quote_ident(column);
    match kind {
        CheckKind::Enum {
            variants,
            list,
            ordinals,
        } => {
            // An ordinal enum's column holds numbers, so the CHECK lists them.
            let (literals, element): (Vec<String>, &str) = match ordinals {
                Some(ordinals) => (ordinals.iter().map(i64::to_string).collect(), "SMALLINT"),
                None => (
                    variants
                        .iter()
                        .map(|variant| format!("'{}'", variant.replace('\'', "''")))
                        .collect(),
                    "TEXT",
                ),
            };
            // `variants` is never empty — the projection skips the
            // check entirely for a variant-less enum.
            if *list {
                // Array containment: every element of the column must
                // be one of the variants. NULL and `{}` both pass,
                // matching scalar `IN` semantics for NULL.
                format!("{c} <@ ARRAY[{}]::{element}[]", literals.join(", "))
            } else {
                // NULL passes: `NULL IN (...)` is NULL, and a CHECK
                // only fails on FALSE. Nullable enum columns therefore
                // need no special casing.
                format!("{c} IN ({})", literals.join(", "))
            }
        }
        CheckKind::Range { min, max } => match (min, max) {
            (Some(min), Some(max)) => format!("{c} >= {min} AND {c} <= {max}"),
            (Some(min), None) => format!("{c} >= {min}"),
            (None, Some(max)) => format!("{c} <= {max}"),
            (None, None) => "TRUE".to_owned(),
        },
        CheckKind::Length { min, max } => match (min, max) {
            (Some(min), Some(max)) => format!("length({c}) BETWEEN {min} AND {max}"),
            (Some(min), None) => format!("length({c}) >= {min}"),
            (None, Some(max)) => format!("length({c}) <= {max}"),
            (None, None) => "TRUE".to_owned(),
        },
        CheckKind::Iso4217 => format!("{c} ~ '^[A-Z]{{3}}$'"),
        // Introspection-only (see `CheckKind::Raw`'s doc comment): the
        // predicate text was captured verbatim from
        // `pg_get_constraintdef`, so rendering it back is a no-op.
        // Only reachable if an introspected `Projections` is ever fed
        // through `emit` directly rather than through `diff_projections`
        // + a fresh `.cstack`-side check.
        CheckKind::Raw(sql) => sql.clone(),
    }
}
