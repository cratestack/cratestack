//! `preview_sql` + `preview_scoped_sql` for `FindMany`. The "preview"
//! string-builders never bind values — they exist for the studio's
//! "show me the SQL that'll run" pane.

use cratestack_core::CratestackContext;

use crate::render::{render_filter_expr_sql, render_order_clause_sql, render_scoped_select_sql};

use super::find_many::FindMany;

pub(super) fn preview_sql<M, PK>(find: &FindMany<'_, M, PK>) -> String {
    let mut sql = format!(
        "SELECT {} FROM {}",
        find.descriptor.select_projection(),
        find.descriptor.table_name(),
    );
    let order_by = find.effective_order_by();

    let mut bind_index = 1usize;
    if !find.filters.is_empty() {
        sql.push_str(" WHERE ");
        for (index, filter) in find.filters.iter().enumerate() {
            if index > 0 {
                sql.push_str(" AND ");
            }
            render_filter_expr_sql(filter, &mut sql, &mut bind_index, None);
        }
    }

    if !order_by.is_empty() {
        sql.push_str(" ORDER BY ");
        for (index, clause) in order_by.iter().enumerate() {
            if index > 0 {
                sql.push_str(", ");
            }
            render_order_clause_sql(clause, &mut sql, &mut bind_index, None);
        }
    }

    match (find.limit, find.offset) {
        (Some(_), Some(_)) => {
            sql.push_str(&format!(" LIMIT ${bind_index} OFFSET ${}", bind_index + 1));
        }
        (Some(_), None) => {
            sql.push_str(&format!(" LIMIT ${bind_index}"));
        }
        (None, Some(_)) => {
            sql.push_str(&format!(" OFFSET ${bind_index}"));
        }
        (None, None) => {}
    }

    sql.push_str(&find.lock.sql());

    sql
}

pub(super) fn preview_scoped_sql<M, PK>(
    find: &FindMany<'_, M, PK>,
    ctx: &CratestackContext,
) -> String {
    let order_by = find.effective_order_by();
    let mut sql = render_scoped_select_sql(
        find.descriptor,
        &find.filters,
        &order_by,
        find.limit,
        find.offset,
        ctx,
    );
    sql.push_str(&find.lock.sql());
    sql
}
