//! The bootstrap errors: [`SchemaMismatch`] and [`BootstrapError`].

use crate::runtime::RusqliteError;

use super::meta::StoredSchema;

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
