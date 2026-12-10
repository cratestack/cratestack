//! Column introspection: `pg_attribute` + `pg_type` (+ `pg_attrdef` for
//! defaults), mapped to [`Column`] via [`super::types::map_scalar`].
//!
//! Native Postgres enum columns (`pg_type.typtype = 'e'`) are handled
//! by [`super::enums`], not here — this module treats them as an
//! ordinary mapped `String` column (see that module's doc comment for
//! why) and leaves the membership CHECK to be attached separately.

use sqlx_core::row::Row as _;
use sqlx_postgres::PgPool;

use crate::ir::{Column, ColumnArity, ColumnDefault, ColumnType, GeneratedDefault};

use super::error::IntrospectError;
use super::types::map_scalar;

/// One column's resolution: either a [`Column`] this crate's IR can
/// represent, or an unmapped-type report (design doc §5.2 — "unmapped,
/// never guessed").
pub(super) enum ColumnOutcome {
    Mapped(Column),
    Unmapped {
        column: String,
        postgres_type: String,
    },
}

struct Row {
    name: String,
    typname: String,
    typtype: String,
    typcategory: String,
    not_null: bool,
    default_expr: Option<String>,
    /// `pg_attribute.attidentity`: `a` always, `d` by default, empty none.
    identity: String,
    /// `pg_attribute.attgenerated`: `s` for a stored generated column.
    generated: String,
}

pub(super) async fn introspect_columns(
    pool: &PgPool,
    table: &str,
) -> Result<Vec<ColumnOutcome>, IntrospectError> {
    let rows = sqlx_core::query::query(
        "SELECT a.attname, t.typname, t.typtype::text, t.typcategory::text, \
                a.attnotnull, pg_get_expr(ad.adbin, ad.adrelid) AS default_expr, \
                a.attidentity::text, a.attgenerated::text \
         FROM pg_attribute a \
         JOIN pg_type t ON t.oid = a.atttypid \
         LEFT JOIN pg_attrdef ad ON ad.adrelid = a.attrelid AND ad.adnum = a.attnum \
         WHERE a.attrelid = to_regclass($1) \
           AND a.attnum > 0 \
           AND NOT a.attisdropped \
         ORDER BY a.attnum",
    )
    .bind(table)
    .fetch_all(pool)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let parsed = Row {
            name: row.try_get(0)?,
            typname: row.try_get(1)?,
            typtype: row.try_get(2)?,
            typcategory: row.try_get(3)?,
            not_null: row.try_get(4)?,
            default_expr: row.try_get(5)?,
            identity: row.try_get(6)?,
            generated: row.try_get(7)?,
        };
        out.push(resolve_column(parsed));
    }
    Ok(out)
}

/// `_text`, `_uuid`, ... (`pg_type` names an array type `_<element>`) to the
/// element's scalar. Only a `NOT NULL` array maps: a list field is always
/// `NOT NULL` (an empty list is `'{}'`, never `NULL`), so a nullable array
/// column has no `.cstack` spelling and is reported unmapped, not guessed.
fn map_array_element(typname: &str, not_null: bool) -> Option<&'static str> {
    if !not_null {
        return None;
    }
    // The element's own category is not `'A'`; any other letter passes.
    // `int2[]` / `int4[]` stay unmapped: `Int[]` is `bigint[]` (cratestack#1448).
    map_scalar(typname.strip_prefix('_')?, 'b', 'N')
        .filter(|scalar| !matches!(*scalar, "SmallInt" | "Integer"))
}

fn resolve_column(row: Row) -> ColumnOutcome {
    let typtype = row.typtype.chars().next().unwrap_or('\0');
    let typcategory = row.typcategory.chars().next().unwrap_or('\0');

    // Native enum columns are mapped elsewhere (`super::enums`); here
    // they're treated exactly like a `text` column — see that module's
    // doc comment for why `Scalar("String")` is the honest projection.
    let is_array = typtype == 'b' && typcategory == 'A';
    let scalar = if typtype == 'e' {
        Some("String")
    } else if is_array {
        map_array_element(&row.typname, row.not_null)
    } else {
        map_scalar(&row.typname, typtype, typcategory)
    };

    let Some(scalar) = scalar else {
        return ColumnOutcome::Unmapped {
            column: row.name,
            postgres_type: row.typname,
        };
    };

    let default = storage_default(&row);
    ColumnOutcome::Mapped(Column {
        name: row.name,
        ty: ColumnType::Scalar(scalar.to_owned()),
        arity: if is_array {
            ColumnArity::List
        } else if row.not_null {
            ColumnArity::Required
        } else {
            ColumnArity::Optional
        },
        default,
        // Set by the caller once the primary key columns are known
        // (`pg_constraint` and `pg_attribute` are queried separately).
        primary_key: false,
    })
}

/// An identity column has no `pg_attrdef` row, and a stored generated
/// column keeps its expression in one, which is not a default.
fn storage_default(row: &Row) -> Option<ColumnDefault> {
    match (row.identity.as_str(), row.generated.as_str()) {
        ("a", _) => Some(ColumnDefault::Identity { always: true }),
        ("d", _) => Some(ColumnDefault::Identity { always: false }),
        (_, "s") => row
            .default_expr
            .as_ref()
            .map(|expression| ColumnDefault::Stored(expression.clone())),
        _ => row.default_expr.as_deref().map(parse_default),
    }
}

/// Best-effort classification of a `pg_get_expr`-rendered default
/// expression into [`ColumnDefault`], mirroring
/// `crate::convert::fields`'s literal-vs-function split on the
/// `.cstack` side. Not a general SQL parser: Postgres always appends
/// an explicit `::type` cast to a literal default
/// (`'active'::text`, `0::bigint`), which `.cstack`-side defaults never
/// carry, so a single trailing cast is stripped first. Anything more
/// exotic (a default with its own literal `::` inside a string, a
/// multi-cast chain) is passed through unchanged — this is a known,
/// documented source of possible spurious `AlterColumnDefault` drift
/// in a Phase C report, not a correctness bug in the mapped/unmapped
/// column classification above.
///
/// `now()`, `gen_random_uuid()` and `uuidv7()` are what cratestack's own
/// `now()`, `uuid()` and `uuidv7()` defaults render to (cratestack#1209), so they read back as
/// those, not as functions the schema would have to register.
fn parse_default(expr: &str) -> ColumnDefault {
    let stripped = strip_trailing_cast(expr);
    match stripped.as_str() {
        "now()" => return ColumnDefault::Generated(GeneratedDefault::Now),
        "gen_random_uuid()" => return ColumnDefault::Generated(GeneratedDefault::Uuid),
        "uuidv7()" => return ColumnDefault::Generated(GeneratedDefault::UuidV7),
        _ => {}
    }
    if stripped.ends_with(')') && !is_quoted(&stripped) {
        ColumnDefault::Function(stripped)
    } else {
        ColumnDefault::Literal(stripped)
    }
}

fn strip_trailing_cast(expr: &str) -> String {
    let Some(idx) = expr.rfind("::") else {
        return expr.to_owned();
    };
    let (head, cast) = expr.split_at(idx);
    let type_name = &cast[2..];
    let looks_like_type_name = !type_name.is_empty()
        && type_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '[' | ']' | '.' | ' '));
    if looks_like_type_name {
        head.to_owned()
    } else {
        expr.to_owned()
    }
}

fn is_quoted(value: &str) -> bool {
    value.len() >= 2 && value.starts_with('\'') && value.ends_with('\'')
}

#[cfg(test)]
#[path = "columns_tests.rs"]
mod tests;
