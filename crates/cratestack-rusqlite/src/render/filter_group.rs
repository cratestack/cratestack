//! `all` / `any` groups of the filter renderer, split from [`super::filter`].

use cratestack_sql::{Dialect, FilterExpr, SqlValue};

use super::filter::render_filter_expr;

pub(super) fn render_group(
    dialect: &dyn Dialect,
    filters: &[FilterExpr],
    joiner: &str,
    sql: &mut String,
    binds: &mut Vec<SqlValue>,
    bind_index: &mut usize,
) {
    sql.push('(');
    for (idx, filter) in filters.iter().enumerate() {
        if idx > 0 {
            sql.push_str(joiner);
        }
        render_filter_expr(dialect, filter, sql, binds, bind_index);
    }
    sql.push(')');
}
