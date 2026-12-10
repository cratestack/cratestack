//! `@db.SmallInt` and `@db.Integer`: an `Int` field bound to a 16- or 32-bit
//! Postgres column (cratestack#1448).
//!
//! `Int` is `BIGINT` and `i64`. The two native-type attributes bind it to an
//! existing `smallint` (`i16`) or `integer` (`i32`) column instead. The parser
//! records the width on the field's type as `int_args = [16]` or `[32]` once
//! the attribute is read (a plain `Int` has no `int_args`), so every reader
//! that has a [`TypeRef`] (the Rust type, the wire type, the query-string
//! parser, the migration emitter, the clients) sees the width without
//! looking at attributes again.

use super::model::{Field, TypeRef};

/// The attribute that binds an `Int` to a `SMALLINT` column.
pub const DB_SMALLINT_ATTRIBUTE: &str = "@db.SmallInt";
/// The attribute that binds an `Int` to an `INTEGER` column.
pub const DB_INTEGER_ATTRIBUTE: &str = "@db.Integer";

/// The width of a narrowed `Int`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntWidth {
    /// `SMALLINT`, `i16`.
    Small,
    /// `INTEGER`, `i32`.
    Medium,
}

impl IntWidth {
    /// The width written on a type: `16` or `32`.
    pub const fn bits(self) -> u32 {
        match self {
            Self::Small => 16,
            Self::Medium => 32,
        }
    }

    /// The width for a bit count, if it is one of the two.
    pub const fn from_bits(bits: u32) -> Option<Self> {
        match bits {
            16 => Some(Self::Small),
            32 => Some(Self::Medium),
            _ => None,
        }
    }

    /// The attribute that spells this width.
    pub const fn attribute(self) -> &'static str {
        match self {
            Self::Small => DB_SMALLINT_ATTRIBUTE,
            Self::Medium => DB_INTEGER_ATTRIBUTE,
        }
    }

    /// The Rust type name: `i16` or `i32`.
    pub const fn rust_type(self) -> &'static str {
        match self {
            Self::Small => "i16",
            Self::Medium => "i32",
        }
    }

    /// The smallest value the column holds.
    pub const fn min(self) -> i64 {
        match self {
            Self::Small => i16::MIN as i64,
            Self::Medium => i32::MIN as i64,
        }
    }

    /// The largest value the column holds.
    pub const fn max(self) -> i64 {
        match self {
            Self::Small => i16::MAX as i64,
            Self::Medium => i32::MAX as i64,
        }
    }

    /// The Postgres column type: `SMALLINT` or `INTEGER`.
    pub const fn sql_type(self) -> &'static str {
        match self {
            Self::Small => "SMALLINT",
            Self::Medium => "INTEGER",
        }
    }

    /// The width an attribute's whole text spells, if it is one of the two.
    pub fn from_attribute(raw: &str) -> Option<Self> {
        [Self::Small, Self::Medium]
            .into_iter()
            .find(|width| width.attribute() == raw)
    }
}

impl TypeRef {
    /// The width of an `Int` bound to a 16- or 32-bit column, `None` for a
    /// plain (64-bit) `Int` and for every other type.
    pub fn int_width(&self) -> Option<IntWidth> {
        match (self.name.as_str(), self.int_args.as_slice()) {
            ("Int", [bits]) => IntWidth::from_bits(*bits),
            _ => None,
        }
    }
}

impl Field {
    /// The width the field's `@db.SmallInt` / `@db.Integer` attribute spells.
    pub fn db_int_width(&self) -> Option<IntWidth> {
        self.attributes
            .iter()
            .find_map(|attribute| IntWidth::from_attribute(&attribute.raw))
    }
}
