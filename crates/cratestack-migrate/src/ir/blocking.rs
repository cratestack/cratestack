//! Naming *why* a migration is blocking, not just *that* it is.
//!
//! [`Destructiveness::Blocking`](super::Destructiveness::Blocking) is a
//! single bit, but it is reachable three different ways, each needing a
//! different remedy from the operator. Emitting one generic sentence
//! for all three is how the warning this module exists to support came
//! to describe the wrong operation: it said "a required column was
//! added without a default" even when the actual blocking op was an
//! `Optional → Required` promotion of a column that already existed
//! (cratestack#843).

use std::collections::HashSet;

use super::{AddCheck, ColumnArity, Destructiveness, Op};

mod narrowing;

/// One blocking operation, described in terms the operator can act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockingReason {
    /// Table the blocking op targets.
    pub table: String,
    /// Column it targets, or `None` for a table-level constraint.
    pub column: Option<String>,
    /// Why it blocks — one clause, no trailing period.
    pub cause: String,
    /// The shape of the SQL that would unblock it, as a template for
    /// the operator to adapt. `None` when no pre-script can help.
    pub remedy: Option<String>,
}

impl BlockingReason {
    /// `products.version` / `orders` — how this op is addressed in a
    /// comment line.
    pub fn target(&self) -> String {
        match &self.column {
            Some(column) => format!("{}.{}", self.table, column),
            None => self.table.clone(),
        }
    }
}

/// Every blocking op in `ops`, in emission order.
///
/// Empty exactly when no op is blocking in context (see
/// [`destructiveness_in_context`]), so callers can use `!is_empty()` in
/// place of the `has_blocking` bit and get the per-op detail for free.
pub fn blocking_reasons(ops: &[Op]) -> Vec<BlockingReason> {
    blocking_reasons_by_op(ops).into_iter().flatten().collect()
}

/// [`blocking_reasons`] kept aligned with `ops`: entry `i` is the reason op
/// `i` blocks, or `None` when it does not. The `NOT VALID` emission needs to
/// know which op each reason belongs to.
pub fn blocking_reasons_by_op(ops: &[Op]) -> Vec<Option<BlockingReason>> {
    let context = Context::of(ops);
    ops.iter().map(|op| reason_for(op, &context)).collect()
}

/// The destructiveness of each op in `ops`, in order, as the migration
/// as a whole classifies it.
///
/// This is [`Op::destructiveness`] with one context-dependent
/// exemption. A validator CHECK on a table that `ops` itself creates is
/// Safe, because that table has no rows the CHECK could reject
/// (cratestack#1129). `Op` cannot see the rest of the list, so the
/// exemption lives here. Every *blocking* decision and label
/// (`has_blocking`, the `up.pre.sql` scaffold, the WARNING header, the
/// drift report) must come through this module, not from
/// `Op::destructiveness` directly. Lossy and down-migration code may
/// still read `Op::destructiveness`, since the exemption never changes
/// those.
pub fn destructiveness_in_context(ops: &[Op]) -> Vec<Destructiveness> {
    let context = Context::of(ops);
    ops.iter().map(|op| class_in(op, &context)).collect()
}

/// What an op's class depends on beyond the op itself.
struct Context<'a> {
    created: HashSet<&'a str>,
    /// Enum `CHECK`s rebuilt with fewer values (`narrowing`), Blocking
    /// although an enum `AddCheck` alone is Safe.
    narrowed: Vec<(&'a AddCheck, Vec<String>)>,
}

impl<'a> Context<'a> {
    fn of(ops: &'a [Op]) -> Self {
        Context {
            created: tables_created_in(ops),
            narrowed: narrowing::narrowed_enum_checks(ops),
        }
    }

    fn removed_values(&self, check: &AddCheck) -> Option<&[String]> {
        self.narrowed
            .iter()
            .find(|(add, _)| std::ptr::eq(*add, check))
            .map(|(_, removed)| removed.as_slice())
    }
}

/// Names of the tables `ops` creates. Keyed on the name in the same op
/// list, never on the previous snapshot, so a table that merely
/// exists before the migration is not mistaken for a new one.
fn tables_created_in(ops: &[Op]) -> HashSet<&str> {
    ops.iter()
        .filter_map(|op| match op {
            Op::CreateTable(create) => Some(create.name.as_str()),
            _ => None,
        })
        .collect()
}

fn class_in(op: &Op, context: &Context<'_>) -> Destructiveness {
    match op {
        Op::AddCheck(check) if context.created.contains(check.table.as_str()) => {
            Destructiveness::Safe
        }
        Op::AddCheck(check) if context.removed_values(check).is_some() => Destructiveness::Blocking,
        _ => op.destructiveness(),
    }
}

fn reason_for(op: &Op, context: &Context<'_>) -> Option<BlockingReason> {
    match op {
        // An enum lost a value that rows may still hold. The remedy moves
        // them to a value the rebuilt CHECK still accepts.
        Op::AddCheck(check) if context.removed_values(check).is_some() => {
            let removed = context.removed_values(check).unwrap_or_default();
            Some(narrowing::reason(check, removed))
        }
        // A brand-new required column with no default: every existing
        // row needs a value, and no `UPDATE` can supply one before the
        // column exists. The remedy is a two-step add (nullable, then
        // backfill, then promote), which is why there is no one-liner.
        Op::AddColumn(add) if add.column.destructiveness_on_add().is_blocking() => {
            Some(BlockingReason {
                table: add.table.clone(),
                column: Some(add.column.name.clone()),
                cause: "new required column with no default; existing rows have no value for it"
                    .to_owned(),
                remedy: None,
            })
        }
        // The column already exists, so a plain backfill works — this
        // is the case `up.pre.sql` was invented for.
        Op::AlterColumnNullability(alter)
            if matches!(
                (alter.from, alter.to),
                (ColumnArity::Optional, ColumnArity::Required)
            ) =>
        {
            Some(BlockingReason {
                table: alter.table.clone(),
                column: Some(alter.column.clone()),
                cause: "column becomes NOT NULL; existing NULL rows would violate it".to_owned(),
                remedy: Some(format!(
                    "UPDATE {} SET {} = <value> WHERE {} IS NULL;",
                    alter.table, alter.column, alter.column
                )),
            })
        }
        // A CHECK the existing rows may not satisfy. The remedy is
        // row-shape-specific, so we can only gesture at it. Not reached
        // for a table this list creates: `class_in` makes that Safe.
        Op::AddCheck(check) if class_in(op, context).is_blocking() => Some(BlockingReason {
            table: check.table.clone(),
            column: Some(check.column.clone()),
            cause: format!(
                "new CHECK constraint `{}`; existing rows must already satisfy it",
                check.name
            ),
            remedy: Some(format!(
                "UPDATE {} SET {} = <value> WHERE NOT (<the check predicate>);",
                check.table, check.column
            )),
        }),
        _ => None,
    }
}

#[cfg(test)]
mod same_migration_tests;
#[cfg(test)]
mod tests;
