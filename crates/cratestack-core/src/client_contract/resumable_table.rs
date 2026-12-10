//! The resumable-streams table: which procedures a schema marks
//! `@stream(resumable)` (cratestack#1019), keyed by the op key the contract
//! tables use, and how a route finds its row.

use crate::schema::Schema;

use super::ops::{OpTarget, client_ops};

/// The op key of every `@stream(resumable)` procedure of `schema`, sorted
/// (what the macros emit as `RESUMABLE_STREAMS`). Any other op has no row.
pub fn resumable_streams(schema: &Schema) -> Vec<String> {
    client_ops(schema)
        .into_iter()
        .filter_map(|op| match op.target {
            OpTarget::Procedure(procedure) if procedure.is_resumable_stream() => Some(op.key),
            _ => None,
        })
        .collect()
}

/// Whether the call `method route` is a resumable stream: the same row rule
/// as [`find_contract`](crate::find_contract) (an RPC route is its bare op
/// id, a REST route is `"<METHOD> <template>"`, a `HEAD` is the `GET`'s). An
/// empty table, or no row, is `false`: a consumer fails closed.
///
/// ```
/// use cratestack_core::is_resumable_stream;
///
/// let table = ["procedure.feed", "GET /$procs/feed"];
/// assert!(is_resumable_stream(&table, "POST", "procedure.feed"));
/// assert!(is_resumable_stream(&table, "GET", "/$procs/feed"));
/// assert!(!is_resumable_stream(&table, "POST", "/$procs/feed"));
/// assert!(!is_resumable_stream(&[], "POST", "procedure.feed"));
/// ```
pub fn is_resumable_stream(table: &[&str], method: &str, route: &str) -> bool {
    let method = if method == "HEAD" { "GET" } else { method };
    table.iter().any(|key| {
        *key == route
            || key
                .strip_prefix(method)
                .and_then(|rest| rest.strip_prefix(' '))
                == Some(route)
    })
}
