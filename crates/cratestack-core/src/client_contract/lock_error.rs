//! Why a contract lock was refused.

use super::lock::LOCK_FORMAT;

/// Why a lock could not be read or used.
#[derive(Debug, thiserror::Error)]
pub enum LockError {
    /// Not JSON of the lock's shape.
    #[error("the contract lock is not valid: {0}")]
    Parse(#[from] serde_json::Error),
    /// A format this build does not know.
    #[error("the contract lock has format {0}, this build reads format {LOCK_FORMAT}")]
    Format(u32),
    /// Digests taken under another derivation.
    #[error("the contract lock was made under domain {0:?}, not the current op-contract domain")]
    Domain(String),
    /// A stored contract does not hash to the digest it is filed under.
    #[error("the contract filed under {claimed} hashes to {actual}: the lock was edited by hand")]
    Integrity {
        /// The key in `contracts`.
        claimed: String,
        /// The digest of its content.
        actual: String,
    },
    /// A generation names a digest that the lock does not hold.
    #[error("generation {generation} lists `{op}` under {digest}, which the lock lacks")]
    Dangling {
        /// The generation's client contract digest.
        generation: String,
        /// The op key.
        op: String,
        /// The missing digest.
        digest: String,
    },
    /// A digest that is not 64 lowercase hex digits.
    #[error("`{0}` is not a 64-digit lowercase hex digest")]
    NotHex(String),
    /// A date that is not a real `YYYY-MM-DD` calendar date.
    #[error("`{0}` is not a date: use a real calendar date as YYYY-MM-DD")]
    Date(String),
    /// `prune --generation` matched no generation, or several.
    #[error("{0}")]
    Generation(String),
    /// Locked contracts the current one broke.
    #[error("{}", join_incompatible(.0))]
    Incompatible(Vec<super::lock_ops::Incompatible>),
}

fn join_incompatible(entries: &[super::lock_ops::Incompatible]) -> String {
    let lines: Vec<String> = entries.iter().map(ToString::to_string).collect();
    lines.join("\n")
}
