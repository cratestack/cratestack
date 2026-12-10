//! Schema bootstrap with no application SQL (cratestack#1382).
//!
//! `include_embedded_schema!` emits a `store` module whose `bootstrap`,
//! `open` and their `_or_reset` forms call into here with the schema's
//! DDL and digest. One transaction creates every table and index and
//! records the schema digest (`SCHEMA_SHA256`) and this crate's version in
//! a small `_cratestack_store` table. A later open compares the stored
//! digest with the build's:
//!
//! - equal: the statements run again (they are all `IF NOT EXISTS`), so a
//!   half-created store is repaired, and the outcome is
//!   [`BootstrapOutcome::UpToDate`];
//! - different: the plain functions fail with
//!   [`BootstrapError::SchemaMismatch`] and change nothing; the
//!   `_or_reset` forms wipe the database and re-create it
//!   ([`BootstrapOutcome::Reset`]), for a cache that is rebuilt from the
//!   server;
//! - absent (a store created before this existed, with the generated DDL
//!   run by hand): the tables are adopted, `IF NOT EXISTS` leaving the
//!   existing ones alone, and the digest is recorded.
//!
//! The digest is the mismatch test, not the version: a CrateStack upgrade
//! that leaves the schema's meaning alone does not wipe a store. The
//! version is recorded so a mismatch can say which build wrote the store.
//!
//! A wipe drops every table, view and index in the database, not only the
//! schema's: the file is the cache's.

mod meta;
mod wipe;

use rusqlite::Connection;

use crate::runtime::{RusqliteError, RusqliteRuntime};

pub use meta::{StoredSchema, stored_schema};

/// What a bootstrap did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootstrapOutcome {
    /// A new store, or a store without a recorded digest, now has the schema.
    Created,
    /// The store already matched this build's schema.
    UpToDate,
    /// The digest differed and the store was wiped and re-created.
    Reset,
}

/// The schema a store must hold, built by the generated `store::plan()`.
#[derive(Debug, Clone)]
pub struct BootstrapPlan {
    /// `SCHEMA_SHA256`: the schema's canonical digest, 64 hex digits.
    pub schema_sha256: &'static str,
    /// `CREATE TABLE IF NOT EXISTS` and `CREATE INDEX IF NOT EXISTS`
    /// statements, tables first.
    pub statements: Vec<String>,
}

/// The stored digest is not this build's, and the caller did not ask for a wipe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaMismatch {
    pub stored: StoredSchema,
    pub expected_sha256: &'static str,
    pub expected_version: &'static str,
}

impl std::fmt::Display for SchemaMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the store holds schema {} (written by cratestack {}), this build's is {} \
             (cratestack {}); use the `_or_reset` form to wipe and re-create it",
            self.stored.sha256,
            self.stored.version.as_deref().unwrap_or("unknown"),
            self.expected_sha256,
            self.expected_version,
        )
    }
}

/// Why a bootstrap failed.
#[derive(Debug)]
pub enum BootstrapError {
    Sqlite(rusqlite::Error),
    /// Opening the store failed before any SQL ran.
    Runtime(RusqliteError),
    /// See [`SchemaMismatch`]. Boxed to keep the error small.
    SchemaMismatch(Box<SchemaMismatch>),
}

impl std::fmt::Display for BootstrapError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sqlite(error) => write!(f, "bootstrap failed: {error}"),
            Self::Runtime(error) => write!(f, "opening the store failed: {error}"),
            Self::SchemaMismatch(mismatch) => write!(f, "{mismatch}"),
        }
    }
}

impl std::error::Error for BootstrapError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Sqlite(error) => Some(error),
            Self::Runtime(error) => Some(error),
            Self::SchemaMismatch(_) => None,
        }
    }
}

impl From<rusqlite::Error> for BootstrapError {
    fn from(value: rusqlite::Error) -> Self {
        Self::Sqlite(value)
    }
}

impl From<RusqliteError> for BootstrapError {
    fn from(value: RusqliteError) -> Self {
        Self::Runtime(value)
    }
}

/// The version recorded next to the digest: this crate's.
pub const CRATESTACK_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Create the schema if the store is new, accept it if it matches, and fail
/// with [`BootstrapError::SchemaMismatch`] if it does not. One transaction.
pub fn bootstrap(
    conn: &mut Connection,
    plan: &BootstrapPlan,
) -> Result<BootstrapOutcome, BootstrapError> {
    run(conn, plan, false)
}

/// Like [`bootstrap`], but a digest mismatch wipes the database and
/// re-creates the schema, in the same transaction.
pub fn bootstrap_or_reset(
    conn: &mut Connection,
    plan: &BootstrapPlan,
) -> Result<BootstrapOutcome, BootstrapError> {
    run(conn, plan, true)
}

/// Open the store at `path` and [`bootstrap`] it.
pub fn open(
    path: impl AsRef<std::path::Path>,
    plan: &BootstrapPlan,
) -> Result<RusqliteRuntime, BootstrapError> {
    open_with(path, plan, bootstrap)
}

/// Open the store at `path` and [`bootstrap_or_reset`] it.
pub fn open_or_reset(
    path: impl AsRef<std::path::Path>,
    plan: &BootstrapPlan,
) -> Result<RusqliteRuntime, BootstrapError> {
    open_with(path, plan, bootstrap_or_reset)
}

type Strategy = fn(&mut Connection, &BootstrapPlan) -> Result<BootstrapOutcome, BootstrapError>;

fn open_with(
    path: impl AsRef<std::path::Path>,
    plan: &BootstrapPlan,
    strategy: Strategy,
) -> Result<RusqliteRuntime, BootstrapError> {
    let runtime = RusqliteRuntime::open(path)?;
    runtime.with_connection(|conn| Ok(strategy(conn, plan)))??;
    Ok(runtime)
}

fn run(
    conn: &mut Connection,
    plan: &BootstrapPlan,
    reset: bool,
) -> Result<BootstrapOutcome, BootstrapError> {
    let tx = conn.transaction()?;
    // An application-added foreign key must not stop a wipe from dropping its parent.
    tx.pragma_update(None, "defer_foreign_keys", true)?;
    meta::ensure_table(&tx)?;
    let outcome = match meta::read(&tx)? {
        None => BootstrapOutcome::Created,
        Some(stored) if stored.sha256 == plan.schema_sha256 => BootstrapOutcome::UpToDate,
        Some(_) if reset => {
            wipe::drop_everything(&tx)?;
            meta::ensure_table(&tx)?;
            BootstrapOutcome::Reset
        }
        Some(stored) => {
            return Err(BootstrapError::SchemaMismatch(Box::new(SchemaMismatch {
                stored,
                expected_sha256: plan.schema_sha256,
                expected_version: CRATESTACK_VERSION,
            })));
        }
    };
    for statement in &plan.statements {
        tx.execute_batch(statement)?;
    }
    meta::write(&tx, plan.schema_sha256, CRATESTACK_VERSION)?;
    tx.commit()?;
    Ok(outcome)
}
