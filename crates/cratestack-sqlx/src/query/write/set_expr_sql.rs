//! `SET` list of a bulk update: plain values from `.set(input)`, then
//! expressions from `.set_expr(..)`, then the `@version` increment.

use cratestack_core::CratestackError;
use cratestack_sql::{SetExpr, SqlColumnValue, ValueExpr};

use crate::query::support::push_bind_value;
use crate::sqlx;

pub(crate) fn push_value_expr(query: &mut sqlx::QueryBuilder<sqlx::Postgres>, expr: &ValueExpr) {
    match expr {
        ValueExpr::Column(column) => {
            query.push(*column);
        }
        ValueExpr::Bind(value) => push_bind_value(query, value),
        ValueExpr::Add(left, right) => push_infix(query, left, " + ", right),
        ValueExpr::Sub(left, right) => push_infix(query, left, " - ", right),
        ValueExpr::Greatest(parts) => push_call(query, "GREATEST", parts),
        ValueExpr::Least(parts) => push_call(query, "LEAST", parts),
        ValueExpr::Coalesce(parts) => push_call(query, "COALESCE", parts),
        ValueExpr::ArrayAppend(array, element) => {
            query.push("array_append(");
            push_value_expr(query, array);
            query.push(", ");
            push_value_expr(query, element);
            query.push(")");
        }
        ValueExpr::ArrayCat(array, other) => {
            query.push("array_cat(");
            push_value_expr(query, array);
            query.push(", ");
            push_value_expr(query, other);
            query.push(")");
        }
    }
}

fn push_infix(
    query: &mut sqlx::QueryBuilder<sqlx::Postgres>,
    left: &ValueExpr,
    op: &str,
    right: &ValueExpr,
) {
    query.push("(");
    push_value_expr(query, left);
    query.push(op);
    push_value_expr(query, right);
    query.push(")");
}

fn push_call(query: &mut sqlx::QueryBuilder<sqlx::Postgres>, name: &str, parts: &[ValueExpr]) {
    query.push(name).push("(");
    for (index, part) in parts.iter().enumerate() {
        if index > 0 {
            query.push(", ");
        }
        push_value_expr(query, part);
    }
    query.push(")");
}

/// Rejects an empty set and a column assigned twice (Postgres would
/// reject the latter with a less helpful message).
pub(crate) fn validate_set(
    values: &[SqlColumnValue],
    exprs: &[SetExpr],
) -> Result<(), CratestackError> {
    if values.is_empty() && exprs.is_empty() {
        return Err(CratestackError::Validation(
            "update input must contain at least one changed column".to_owned(),
        ));
    }
    let columns = values
        .iter()
        .map(|v| v.column)
        .chain(exprs.iter().map(|e| e.column));
    let mut seen = Vec::new();
    for column in columns {
        if seen.contains(&column) {
            return Err(CratestackError::Validation(format!(
                "update sets column `{column}` more than once"
            )));
        }
        seen.push(column);
    }
    Ok(())
}

/// Push ` SET a = .., b = ..` (and `, version = version + 1`).
pub(crate) fn push_set_list(
    query: &mut sqlx::QueryBuilder<sqlx::Postgres>,
    values: &[SqlColumnValue],
    exprs: &[SetExpr],
    version_column: Option<&str>,
) {
    query.push(" SET ");
    let mut first = true;
    let mut sep = |query: &mut sqlx::QueryBuilder<sqlx::Postgres>| {
        if !std::mem::take(&mut first) {
            query.push(", ");
        }
    };
    for value in values {
        sep(query);
        query.push(value.column).push(" = ");
        push_bind_value(query, &value.value);
    }
    for set in exprs {
        sep(query);
        query.push(set.column).push(" = ");
        push_value_expr(query, &set.expr);
    }
    if let Some(version_col) = version_column {
        sep(query);
        query
            .push(version_col)
            .push(" = ")
            .push(version_col)
            .push(" + 1");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cratestack_sql::SqlValue;

    fn render(expr: &ValueExpr) -> String {
        let mut query = sqlx::QueryBuilder::<sqlx::Postgres>::new("");
        push_value_expr(&mut query, expr);
        query.sql().as_str().to_owned()
    }

    #[test]
    fn expressions_render_with_binds_for_every_literal() {
        let attempts = ValueExpr::Column("attempts");
        assert_eq!(
            render(&(attempts.clone() + SqlValue::Int(1))),
            "(attempts + $1)"
        );
        assert_eq!(
            render(&ValueExpr::greatest([
                attempts.clone(),
                ValueExpr::bind(5_i64)
            ])),
            "GREATEST(attempts, $1)"
        );
        assert_eq!(
            render(&ValueExpr::array_append(
                ValueExpr::Column("sent_to"),
                ValueExpr::bind("x")
            )),
            "array_append(sent_to, $1)"
        );
        assert_eq!(
            render(&ValueExpr::array_cat(
                ValueExpr::Column("sent_to"),
                ValueExpr::bind(vec!["x".to_owned()])
            )),
            "array_cat(sent_to, $1)"
        );
        assert_eq!(
            render(&ValueExpr::coalesce([
                attempts - SqlValue::Int(1),
                ValueExpr::bind(0_i64)
            ])),
            "COALESCE((attempts - $1), $2)"
        );
    }

    #[test]
    fn set_list_orders_values_then_expressions_then_version() {
        let values = [SqlColumnValue {
            column: "note",
            value: SqlValue::NullString,
        }];
        let exprs = [SetExpr {
            column: "attempts",
            expr: ValueExpr::Column("attempts") + SqlValue::Int(1),
        }];
        let mut query = sqlx::QueryBuilder::<sqlx::Postgres>::new("UPDATE t");
        push_set_list(&mut query, &values, &exprs, Some("version"));
        assert_eq!(
            query.sql().as_str(),
            "UPDATE t SET note = $1, attempts = (attempts + $2), version = version + 1"
        );
        assert!(validate_set(&values, &exprs).is_ok());
        assert!(validate_set(&[], &[]).is_err());
        assert!(validate_set(&values, &[exprs[0].clone(), exprs[0].clone()]).is_err());
    }
}
