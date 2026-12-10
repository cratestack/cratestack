//! The collations an `ORDER BY` clause can ask for.

/// A collation a caller may ask an `ORDER BY` for. A closed enum, never a
/// caller-supplied name, so no collation text reaches the SQL from outside
/// this crate (cratestack#1447).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Collation {
    /// Byte order. On Postgres it renders `COLLATE "C"`, so the sort does
    /// not depend on the database's locale. SQLite's `BINARY` is the same
    /// order.
    C,
}

impl Collation {
    /// The Postgres `COLLATE` clause, without the leading space.
    pub const fn postgres_sql(self) -> &'static str {
        match self {
            Self::C => "COLLATE \"C\"",
        }
    }

    /// The SQLite `COLLATE` clause, without the leading space.
    pub const fn sqlite_sql(self) -> &'static str {
        match self {
            Self::C => "COLLATE BINARY",
        }
    }
}
