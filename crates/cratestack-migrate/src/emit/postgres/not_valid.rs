//! The `NOT VALID` two-step form for a constraint added to an existing table
//! (cratestack#1452, `postgres_min_version >= 18`).
//!
//! `ADD CONSTRAINT ... NOT VALID` enforces the constraint for new and updated
//! rows without scanning the table; `VALIDATE CONSTRAINT` scans it later under
//! a lock that lets reads and writes through. Doing both in one transaction
//! would hold the first statement's `ACCESS EXCLUSIVE` lock across the scan and
//! gain nothing, and the runner gives every migration its own transaction, so
//! the validation is a second migration (`EmittedMigration::validate`).

use std::fmt::Write as _;

use crate::emit::ValidateMigration;
use cratestack_core::schema::postgres_version::NOT_VALID_CONSTRAINTS;

use crate::ir::{AlterColumnNullability, BlockingReason, ColumnArity, Op, blocking_reasons_by_op};
use crate::naming::not_null_name;

use super::checks::emit_add_check_not_valid;
use super::idents::quote_ident;

/// The blocking reasons of a migration, split by whether they stay in
/// `up.pre.sql` or move to the validate migration.
pub(super) struct Split {
    /// Reasons whose op has no `NOT VALID` form, or all of them below 18.
    pub blocking: Vec<BlockingReason>,
    /// Reasons whose op is added `NOT VALID` and validated afterwards.
    pub deferred: Vec<BlockingReason>,
    /// Per op: written in the `NOT VALID` form.
    pub deferred_ops: Vec<bool>,
}

pub(super) fn split_blocking(ops: &[Op], postgres_min_version: Option<u32>) -> Split {
    let two_step = postgres_min_version.is_some_and(|v| v >= NOT_VALID_CONSTRAINTS);
    let mut split = Split {
        blocking: Vec::new(),
        deferred: Vec::new(),
        deferred_ops: vec![false; ops.len()],
    };
    for (index, (op, reason)) in ops.iter().zip(blocking_reasons_by_op(ops)).enumerate() {
        match reason {
            Some(reason) if two_step && is_deferrable(op) => {
                split.deferred_ops[index] = true;
                split.deferred.push(reason);
            }
            Some(reason) => split.blocking.push(reason),
            None => {}
        }
    }
    split
}

/// Whether `op`, when it is blocking, has a `NOT VALID` form. A new required
/// column with no default does not: the column does not exist yet.
pub(super) fn is_deferrable(op: &Op) -> bool {
    match op {
        Op::AddCheck(_) => true,
        Op::AlterColumnNullability(alter) => is_promotion(alter),
        _ => false,
    }
}

fn is_promotion(alter: &AlterColumnNullability) -> bool {
    matches!(
        (alter.from, alter.to),
        (ColumnArity::Optional, ColumnArity::Required)
    )
}

/// The `ADD CONSTRAINT ... NOT VALID` statement for a deferrable `op`, and the
/// `VALIDATE CONSTRAINT` statement that completes it.
pub(super) fn emit_not_valid(sql: &mut String, validate: &mut String, op: &Op) {
    let (table, name) = match op {
        Op::AddCheck(check) => {
            emit_add_check_not_valid(sql, check);
            (&check.table, check.name.clone())
        }
        Op::AlterColumnNullability(alter) => {
            let name = not_null_name(&alter.table, &alter.column);
            writeln!(
                sql,
                "ALTER TABLE {} ADD CONSTRAINT {} NOT NULL {} NOT VALID;",
                quote_ident(&alter.table),
                quote_ident(&name),
                quote_ident(&alter.column)
            )
            .unwrap();
            (&alter.table, name)
        }
        _ => return,
    };
    writeln!(
        validate,
        "ALTER TABLE {} VALIDATE CONSTRAINT {};",
        quote_ident(table),
        quote_ident(&name)
    )
    .unwrap();
}

/// The second migration: the backfill scaffold for `reasons` and the
/// validation `up`.
pub(super) fn validate_migration(reasons: &[BlockingReason], up: String) -> ValidateMigration {
    let mut up_pre = String::new();
    up_pre.push_str("-- up.pre.sql — backfill for the constraints `up.sql` validates.\n");
    up_pre.push_str("--\n");
    up_pre.push_str("-- The previous migration added them NOT VALID: new and updated rows\n");
    up_pre.push_str("-- already obey them, rows written earlier may not. `up.sql` here\n");
    up_pre.push_str("-- runs VALIDATE CONSTRAINT, which fails while any such row is left.\n");
    up_pre.push_str("-- This file runs immediately before it, in the same transaction.\n");
    up_pre.push_str("-- Leaving it comments-only is valid when no row needs fixing.\n");
    up_pre.push_str("--\n");
    super::up_pre::push_reasons(&mut up_pre, reasons);
    ValidateMigration {
        up_pre,
        up,
        down: "-- VALIDATE CONSTRAINT has no inverse. Roll the previous migration back to \
               drop the constraints.\n"
            .to_owned(),
    }
}
