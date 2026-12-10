//! SQLite SQL emitter for the migration IR.
//!
//! Two SQLite-specific design choices, both inherited from the
//! `cratestack-rusqlite` runtime:
//!
//! 1. **Every column is declared `BLOB`.** SQLite's type affinity
//!    silently coerces stored values (TEXT-numbers become REAL under
//!    NUMERIC affinity, INTEGERs become text under TEXT affinity).
//!    BLOB affinity is the only one that preserves the bound storage
//!    class — see `crates/cratestack-rusqlite/src/ddl.rs` for the full
//!    discussion. Migrations must match the runtime's expectation,
//!    so every `.cstack` scalar maps to `BLOB` here.
//!
//! 2. **Enums are not emitted.** Variant changes are a Rust-side
//!    concern only — the runtime stores enum values as text via BLOB
//!    affinity. The enum membership `CHECK` the Postgres emitter uses
//!    to stand in for a native enum type (issue #228) is deliberately
//!    dropped here; see `checks::is_enum_membership`.
//!
//! SQLite supports `ALTER TABLE … DROP COLUMN` from version 3.35
//! (March 2021), well below any version cratestack-rusqlite cares
//! about, so drops are emitted directly without the table-rebuild
//! dance.

mod checks;
mod columns;
mod defaults;
mod down;
mod foreign_keys;
mod idents;
mod indexes;
mod tables;
mod views;

#[cfg(test)]
mod tests;

use std::fmt::Write as _;

use crate::emit::EmittedMigration;
use crate::ir::{
    BlockingReason, Destructiveness, Op, blocking_reasons, unverified_dbgenerated_columns,
};

use checks::{emit_add_check, emit_drop_check};
use columns::{
    emit_add_column, emit_alter_column_default, emit_alter_column_nullability,
    emit_alter_column_type, emit_drop_column, emit_rename_column,
};
use down::{describe_lossy, emit_down_op};
use foreign_keys::{emit_add_foreign_key, emit_drop_foreign_key};
use idents::quote_ident;
use indexes::{emit_add_index, emit_drop_index};
use tables::{emit_create_table, emit_rename_table};
use views::{emit_create_view, emit_drop_view, emit_replace_view};

pub fn emit(ops: &[Op]) -> EmittedMigration {
    let mut has_lossy = false;
    for op in ops {
        match op.destructiveness() {
            Destructiveness::Safe | Destructiveness::Blocking => {}
            Destructiveness::Lossy => has_lossy = true,
        }
    }

    let blocking = blocking_reasons(ops);
    let unverified_dbgenerated = unverified_dbgenerated_columns(ops);

    EmittedMigration {
        // Deliberately never `Some` on SQLite. `up.pre.sql` is executed
        // by `cratestack_sqlx::apply_pending`, which is Postgres-only —
        // cratestack ships no migration runner for the embedded backend
        // at all, so a scaffold here would be a file nothing reads,
        // which is precisely the defect this mechanism was added to fix
        // (cratestack#843). SQLite's guidance goes in `up.sql`, where
        // whatever runner the operator does use will at least show it.
        up_pre: None,
        up: emit_up(ops, &blocking, &unverified_dbgenerated),
        down: emit_down(ops, has_lossy),
        has_lossy,
        has_blocking: !blocking.is_empty(),
        unverified_dbgenerated,
        validate: None,
    }
}

fn emit_up(
    ops: &[Op],
    blocking: &[BlockingReason],
    unverified_dbgenerated: &[(String, String)],
) -> String {
    let mut sql = String::new();
    if !blocking.is_empty() {
        sql.push_str("-- WARNING: this migration contains blocking operations. It cannot\n");
        sql.push_str("-- succeed against a table that already has rows:\n");
        sql.push_str("--\n");
        for reason in blocking {
            writeln!(sql, "--   - {}: {}", reason.target(), reason.cause).ok();
        }
        sql.push_str("--\n");
        sql.push_str("-- Resolve it in the schema (give the column an `@default`), or\n");
        sql.push_str("-- hand-write the fix at the top of THIS file. SQLite has no\n");
        sql.push_str("-- ALTER COLUMN, so a NOT NULL promotion means the 12-step table\n");
        sql.push_str("-- rebuild: create the new table, copy the rows, drop, rename.\n");
        sql.push_str("--\n");
        sql.push_str("-- Note there is no `up.pre.sql` on this backend: that file is run\n");
        sql.push_str("-- by cratestack's Postgres migration runner, and cratestack ships\n");
        sql.push_str("-- no runner for the embedded backend. Everything goes here.\n\n");
    }
    if !unverified_dbgenerated.is_empty() {
        sql.push_str("-- NOTE: the following column(s) use `@default(dbgenerated())`, a\n");
        sql.push_str("-- marker meaning the value is expected to come from a real\n");
        sql.push_str("-- default set some other way (hand-authored SQL, a trigger,\n");
        sql.push_str("-- etc). cratestack does not emit a DEFAULT clause for it. If no\n");
        sql.push_str("-- such default exists, INSERTs that omit the column will fail\n");
        sql.push_str("-- with a NOT NULL violation:\n");
        for (table, column) in unverified_dbgenerated {
            writeln!(sql, "--   - {table}.{column}").ok();
        }
        sql.push('\n');
    }
    for op in ops {
        emit_up_op(&mut sql, op);
        sql.push('\n');
    }
    sql
}

fn emit_down(ops: &[Op], has_lossy: bool) -> String {
    if has_lossy {
        let mut sql = String::new();
        sql.push_str("-- This migration contains destructive operations and cannot be\n");
        sql.push_str("-- auto-reversed. Affected ops:\n");
        for op in ops {
            if op.destructiveness() == Destructiveness::Lossy {
                writeln!(sql, "--   - {}", describe_lossy(op)).ok();
            }
        }
        sql.push_str("--\n");
        sql.push_str("-- Write a real reverse migration before running `down`, or accept\n");
        sql.push_str("-- that this migration is forward-only.\n");
        sql.push_str(
            "SELECT RAISE(FAIL, 'destructive migration; reversal must be hand-written');\n",
        );
        return sql;
    }

    let mut sql = String::new();
    for op in ops.iter().rev() {
        emit_down_op(&mut sql, op);
        sql.push('\n');
    }
    sql
}

fn emit_up_op(sql: &mut String, op: &Op) {
    match op {
        Op::CreateTable(create) => emit_create_table(sql, create),
        Op::DropTable(drop) => writeln!(sql, "DROP TABLE {};", quote_ident(&drop.name)).unwrap(),
        Op::AddColumn(add) => emit_add_column(sql, add),
        Op::DropColumn(drop) => emit_drop_column(sql, drop),
        Op::AddIndex(index) => emit_add_index(sql, index),
        Op::DropIndex(drop) => emit_drop_index(sql, drop),
        Op::AlterColumnType(alter) => emit_alter_column_type(sql, alter),
        Op::AlterColumnNullability(alter) => emit_alter_column_nullability(sql, alter),
        Op::AlterColumnDefault(alter) => emit_alter_column_default(sql, alter),
        Op::RenameTable(rename) => emit_rename_table(sql, rename),
        Op::RenameColumn(rename) => emit_rename_column(sql, rename),
        Op::AddCheck(check) => emit_add_check(sql, check),
        Op::DropCheck(check) => emit_drop_check(sql, check),
        Op::AddForeignKey(fk) => emit_add_foreign_key(sql, fk),
        Op::DropForeignKey(fk) => emit_drop_foreign_key(sql, fk),
        Op::CreateView(view) => emit_create_view(sql, view),
        Op::DropView(view) => emit_drop_view(sql, view),
        Op::ReplaceView(view) => emit_replace_view(sql, view),
        Op::CreateMaterializedView(_) | Op::DropMaterializedView(_) => {
            // The macro's embedded composer hard-errors at expansion
            // time on `@@materialized` views, so the diff engine
            // should never produce one of these ops on a SQLite emit
            // path. If it ever does, it's an upstream invariant
            // violation rather than a recoverable runtime case.
            unreachable!(
                "materialized view ops have no SQLite equivalent and should never reach the SQLite emitter"
            );
        }
        Op::EnsureExtension(_) => {
            // SQLite has no extension mechanism, and `pgvector` is
            // rejected outright for `include_embedded_schema!` (#161)
            // — this op should never actually reach the SQLite
            // emitter for a real schema, but a no-op is harmless if
            // it ever does (e.g. a schema targeting both backends
            // that only uses pgvector on the Postgres side).
        }
    }
}
