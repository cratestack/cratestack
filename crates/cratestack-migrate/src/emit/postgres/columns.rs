//! Column-level DDL: ADD / DROP / RENAME / ALTER (type, nullability,
//! default), plus the `render_column` / `render_type` helpers that
//! [`super::tables::emit_create_table`] also leans on.

use std::fmt::Write as _;

use crate::ir::{
    AddColumn, AlterColumnDefault, AlterColumnNullability, AlterColumnType, Column, ColumnArity,
    ColumnDefault, ColumnType, DropColumn, RenameColumn,
};
use crate::naming;

use super::defaults::{render_default, render_generation};
use super::idents::quote_ident;

pub(super) fn emit_add_column(sql: &mut String, add: &AddColumn) {
    writeln!(
        sql,
        "ALTER TABLE {} ADD COLUMN {};",
        quote_ident(&add.table),
        render_column(&add.column)
    )
    .unwrap();
}

pub(super) fn emit_drop_column(sql: &mut String, drop: &DropColumn) {
    writeln!(
        sql,
        "ALTER TABLE {} DROP COLUMN {};",
        quote_ident(&drop.table),
        quote_ident(&drop.column)
    )
    .unwrap();
}

pub(super) fn emit_rename_column(sql: &mut String, rename: &RenameColumn) {
    writeln!(
        sql,
        "ALTER TABLE {} RENAME COLUMN {} TO {};",
        quote_ident(&rename.table),
        quote_ident(&rename.from),
        quote_ident(&rename.to)
    )
    .unwrap();
}

pub(super) fn emit_alter_column_type(sql: &mut String, alter: &AlterColumnType) {
    let rendered = render_type(&alter.to, alter.to_arity);
    if let Some(cast) = &alter.enum_cast {
        return super::enum_cast::emit_enum_cast(sql, alter, cast, &rendered);
    }
    writeln!(
        sql,
        "ALTER TABLE {} ALTER COLUMN {} TYPE {} USING ({}::{});",
        quote_ident(&alter.table),
        quote_ident(&alter.column),
        rendered,
        quote_ident(&alter.column),
        rendered
    )
    .unwrap();
}

pub(super) fn emit_alter_column_nullability(sql: &mut String, alter: &AlterColumnNullability) {
    match (alter.from, alter.to) {
        (ColumnArity::Required, ColumnArity::Optional) => writeln!(
            sql,
            "ALTER TABLE {} ALTER COLUMN {} DROP NOT NULL;",
            quote_ident(&alter.table),
            quote_ident(&alter.column)
        )
        .unwrap(),
        (ColumnArity::Optional, ColumnArity::Required) => writeln!(
            sql,
            "ALTER TABLE {} ALTER COLUMN {} SET NOT NULL;",
            quote_ident(&alter.table),
            quote_ident(&alter.column)
        )
        .unwrap(),
        // List ↔ scalar flips reshape data and ride along with
        // AlterColumnType — no standalone nullability statement.
        _ => {}
    }
}

pub(super) fn emit_alter_column_default(sql: &mut String, alter: &AlterColumnDefault) {
    if super::generation::emit_alter_generation(sql, alter) {
        return;
    }
    match &alter.to {
        // `@default(dbgenerated())` asserts that a real database-level
        // default *exists*, supplied some way cratestack cannot see: a
        // trigger, `GENERATED ... AS IDENTITY`, hand-authored DDL. See
        // `ColumnDefault::DbGenerated`.
        //
        // So there is nothing to emit — and emitting `DROP DEFAULT`
        // would be worse than nothing: it destroys the very default the
        // marker says is there. On a `@version` column promoted from
        // optional (cratestack#843) that means a hand-written `INSERT`
        // omitting the column starts failing with a NOT NULL violation
        // the moment the migration lands, against a schema that
        // declares the column has a default. A comment records the
        // transition for the reader instead.
        Some(ColumnDefault::DbGenerated) => writeln!(
            sql,
            "-- {}.{} switches to `@default(dbgenerated())`: no DDL emitted. \
             cratestack does not manage this column's default and will not drop \
             the existing one — the schema asserts a database-level default is \
             supplied some other way (trigger, IDENTITY, hand-authored DDL).",
            alter.table, alter.column
        )
        .unwrap(),
        to => match to.as_ref().and_then(render_default) {
            Some(rendered) => emit_set_default(sql, alter, &rendered),
            // No database default any more: none at all, or `cuid()`,
            // which cratestack fills on create.
            //
            // Removing a default cratestack set is cratestack's to do.
            // Removing one it never set is not — and `down.rs` reverses
            // this op by swapping `from`/`to`, so if this arm dropped
            // unconditionally, the reversal of the no-op above would
            // destroy the external default that the forward direction was
            // careful to leave alone. Symmetry here is what makes
            // `up`-then-`down` a round trip.
            None => match &alter.from {
                Some(ColumnDefault::DbGenerated) => writeln!(
                    sql,
                    "-- {}.{} drops `@default(dbgenerated())`: no DDL emitted. \
                     cratestack never set this column's default, so it does not \
                     remove it — drop it by hand if the external mechanism \
                     supplying it is also going away.",
                    alter.table, alter.column
                )
                .unwrap(),
                _ => writeln!(
                    sql,
                    "ALTER TABLE {} ALTER COLUMN {} DROP DEFAULT;",
                    quote_ident(&alter.table),
                    quote_ident(&alter.column)
                )
                .unwrap(),
            },
        },
    }
}

fn emit_set_default(sql: &mut String, alter: &AlterColumnDefault, rendered: &str) {
    writeln!(
        sql,
        "ALTER TABLE {} ALTER COLUMN {} SET DEFAULT {};",
        quote_ident(&alter.table),
        quote_ident(&alter.column),
        rendered
    )
    .unwrap();
}

pub(super) fn render_column(column: &Column) -> String {
    let mut buf = quote_ident(&column.name);
    buf.push(' ');
    buf.push_str(&render_type(&column.ty, column.arity));
    if matches!(column.arity, ColumnArity::Required | ColumnArity::List) {
        buf.push_str(" NOT NULL");
    }
    if let Some(rendered) = column.default.as_ref().and_then(render_default) {
        buf.push_str(" DEFAULT ");
        buf.push_str(&rendered);
    }
    if let Some(generation) = column.default.as_ref().and_then(render_generation) {
        buf.push(' ');
        buf.push_str(&generation);
    }
    buf
}

fn render_type(ty: &ColumnType, arity: ColumnArity) -> String {
    let base = match ty {
        ColumnType::Scalar(name) => scalar_to_postgres(name).to_owned(),
        // Enums are stored as TEXT, not as a native `CREATE TYPE ...
        // AS ENUM`. The generated row decoders read every enum field
        // with `try_get::<String>` and `.parse()`, so a native enum
        // column fails to decode on every read (issue #228). The
        // validation the native type would have given is recovered by
        // a `CHECK (col IN (...))` constraint — see
        // `super::checks` and `crate::convert::enum_check_kind`.
        ColumnType::Enum(_) => "TEXT".to_owned(),
        // An ordinal enum holds its variant's number (`Pending = 1`), at
        // most `i16::MAX` (`cratestack_core::ENUM_ORDINAL_MAX`).
        ColumnType::OrdinalEnum(_) => "SMALLINT".to_owned(),
        // Composite type identifiers are snake-cased so the SQL type
        // name matches the convention used elsewhere in the generator
        // (tables, columns) and so that case-mismatched references
        // don't silently resolve to different identifiers under
        // Postgres's unquoted-lowercase rule.
        ColumnType::UserDefined(name) => quote_ident(&naming::column_name(name)),
        ColumnType::Vector(dimension) => render_vector_type(*dimension),
        ColumnType::Spatial {
            geography,
            subtype,
            srid,
        } => render_spatial_type(*geography, subtype.as_deref(), *srid),
    };
    match arity {
        ColumnArity::List => format!("{base}[]"),
        _ => base,
    }
}

/// Renders `Vector(n)` as Postgres's parametric `vector(n)` column
/// type (the `pgvector` extension — see `docs/design/extensions.md`
/// §6). Gated behind the `pgvector` Cargo feature: reaching this with
/// the feature disabled means an `Op::EnsureExtension`/`ColumnType::
/// Vector` was constructed without going through the parser's own
/// gate (`extension pgvector { }` must be declared for `Vector(n)` to
/// parse at all), so a hard panic is the right failure mode rather
/// than silently emitting a `vector(n)` column type this build never
/// opted into supporting.
#[cfg(feature = "pgvector")]
fn render_vector_type(dimension: u32) -> String {
    format!("vector({dimension})")
}

#[cfg(not(feature = "pgvector"))]
fn render_vector_type(dimension: u32) -> String {
    unreachable!(
        "ColumnType::Vector({dimension}) reached the Postgres emitter without the \
         `pgvector` Cargo feature enabled on cratestack-migrate — this should be \
         unreachable because only a schema declaring `extension pgvector {{ }}` produces a \
         `Vector(n)` column, and cratestack-parser requires that declaration up front"
    );
}

/// Renders a `Geography`/`Geometry` field as its PostGIS column type
/// (cratestack#842). Gated behind the `postgis` Cargo feature for the
/// same reason as [`render_vector_type`]: reaching this without the
/// feature means a `ColumnType::Spatial` was constructed without going
/// through the parser's own `extension postgis { }` gate.
///
/// The modifier is positional and rendered without a space
/// (`geography(Polygon,4326)`), matching how PostGIS itself formats the
/// type in `information_schema` — so a later introspection diff of the
/// same column compares equal instead of reporting a phantom change.
#[cfg(feature = "postgis")]
fn render_spatial_type(geography: bool, subtype: Option<&str>, srid: Option<u32>) -> String {
    let base = if geography { "geography" } else { "geometry" };
    match (subtype, srid) {
        (Some(subtype), Some(srid)) => format!("{base}({subtype},{srid})"),
        (Some(subtype), None) => format!("{base}({subtype})"),
        // An SRID with no subtype is rejected at parse time (PostGIS's
        // modifier is positional), so this collapses to the bare type.
        (None, _) => base.to_owned(),
    }
}

#[cfg(not(feature = "postgis"))]
fn render_spatial_type(geography: bool, _subtype: Option<&str>, _srid: Option<u32>) -> String {
    let written = if geography { "Geography" } else { "Geometry" };
    unreachable!(
        "ColumnType::Spatial reached the Postgres emitter without the `postgis` Cargo feature \
         enabled on cratestack-migrate — this should be unreachable because only a schema \
         declaring `extension postgis {{ }}` produces a `{written}` column, and cratestack-parser \
         requires that declaration up front"
    );
}

/// Maps a `.cstack` builtin scalar name to its Postgres column type.
///
/// `name` is only ever one of `cratestack_parser::builtin_type_names()`
/// (minus `Page`, which never reaches here — see `convert/fields.rs`'s
/// `ColumnType::Scalar` vs `Enum`/`UserDefined` split) or an unrecognized
/// name from a schema this crate doesn't validate directly. There is
/// deliberately no `"Date"` arm: `BUILTIN_TYPES` has never contained a
/// bare `Date` type (only `DateTime`), so that arm was unreachable dead
/// code that read as a supported feature — see cratestack#232. New
/// builtins need a matching arm added here.
fn scalar_to_postgres(name: &str) -> &'static str {
    match name {
        "String" | "Cuid" => "TEXT",
        "Int" => "BIGINT",
        // `Int @db.SmallInt` and `Int @db.Integer` (cratestack#1448): the
        // column an existing table already has. The names are the ones
        // `convert::fields` and the introspector write into the IR.
        "SmallInt" => "SMALLINT",
        "Integer" => "INTEGER",
        // `BigInt` is the permanent 64-bit scalar (ADR 0019). Its arm is
        // explicit rather than left to the `_ => "TEXT"` fallback below,
        // which would create a TEXT column that every i64 bind and read
        // then fails against.
        "BigInt" => "BIGINT",
        "Float" => "DOUBLE PRECISION",
        "Decimal" => "NUMERIC",
        "Boolean" => "BOOLEAN",
        "DateTime" => "TIMESTAMPTZ",
        "Json" => "JSONB",
        "Bytes" => "BYTEA",
        "Uuid" => "UUID",
        // Unknown scalars fall back to TEXT. Note this arm discards
        // `name` rather than passing it through — an earlier version of
        // this comment claimed the opposite ("passed through unquoted —
        // the developer is responsible"), which is not what the code
        // does and cannot be: `-> &'static str` can't return a borrowed
        // `name`. That wrong comment was read as documenting a real
        // escape hatch and led to cratestack#842 being filed against
        // behaviour this function doesn't have.
        //
        // The fallback is *not* reachable from a `.cstack` file: every
        // entry point that parses one (`parse_schema`,
        // `parse_schema_file`, and therefore `cratestack migrate diff`)
        // runs `validate_type_ref`, which rejects any name outside
        // `cratestack_parser::builtin_type_names()` with "unknown type
        // `X`". It survives only for `Schema` values this crate doesn't
        // validate — a hand-edited or older `schema.snapshot.json`
        // deserialized by `read_snapshot` — where a deterministic TEXT
        // column beats a panic. New built-ins need an arm added above.
        _ => "TEXT",
    }
}
