//! Per-op contract digests (cratestack#1123, EXT-14): the 32 bytes that move
//! only when the wire shape of *one op* changes.
//!
//! [`schema_digest`](crate::schema_digest) hashes the whole IR, so a policy,
//! an `@@index`, a view's SQL or a new procedure changes it and every signed
//! client built before that edit is refused. An op's contract is the closure
//! a peer decodes it under: its transport, key and kind, its input and
//! output roots, and every model, type, enum and view reachable from them
//! (through fields, generic arguments, relations and `@computed(params:)`),
//! each in its wire projection (`@server_only` fields removed).
//!
//! Out entirely: the datasource, config blocks, `extension` blocks, the
//! `auth` block, the schema-level MCP config, mixins (the parser expands
//! them into fields), queries, every other op, docs and spans. Attributes
//! on the reviewed `DROPPED_ATTRIBUTES` list are filtered; every other
//! attribute, known or not, stays in, so a new one moves digests until it is
//! reviewed onto that list. The digest is
//! `SHA-256(OP_CONTRACT_DOMAIN || canonical JSON)`; if the derivation rules
//! change, the domain tag moves to `op-contract/v2`.
//!
//! The COSE AAD binds the digest of the op a message calls (binding
//! version 2; ADR 0006 §4); [`table`] holds the tables generated code
//! carries and how a route finds its row. `cratestack contract
//! digest|print` shows the digests.
//!
//! A server may keep accepting older contracts of an op: [`ContractLock`]
//! records the ones in the field, [`classify`] decides which are still
//! wire-compatible with the current one, and `include_server_schema!`'s
//! `contracts =` argument turns the survivors into `ACCEPTED_CONTRACTS`
//! (an incompatible entry is a compile error). `cratestack contract
//! lock|check|prune` maintain the file.

pub(crate) mod attrs;
mod build;
mod canon;
mod canonical_json;
mod compat;
mod compat_decl;
mod compat_enum;
mod compat_op;
mod compat_ty;
mod frames_table;
mod lock;
mod lock_date;
mod lock_error;
mod lock_ops;
mod lock_prune;
mod lock_shapes;
mod ops;
mod owned;
mod project;
mod resumable_table;
mod table;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_bytes;
#[cfg(test)]
mod tests_compat;
#[cfg(test)]
mod tests_compat_default;
#[cfg(test)]
mod tests_compat_ordinals;
#[cfg(test)]
mod tests_compat_retype;
#[cfg(test)]
mod tests_compat_table;
#[cfg(test)]
mod tests_drop;
#[cfg(test)]
mod tests_lock;
#[cfg(test)]
mod tests_lock_dates;
#[cfg(test)]
mod tests_lock_format;
#[cfg(test)]
mod tests_lock_shapes;
#[cfg(test)]
mod tests_ops;
#[cfg(test)]
mod tests_readers;
#[cfg(test)]
mod tests_readers_storage;
#[cfg(test)]
mod tests_readers_symbols;
#[cfg(test)]
mod tests_readers_table;
#[cfg(test)]
mod tests_readers_table_tail;
#[cfg(test)]
mod tests_table;

use sha2::{Digest, Sha256};

use crate::schema::Schema;
use build::canonical;
use ops::ops;

pub use compat::{Verdict, classify};
pub use frames_table::subscription_frames;
pub use lock::{ContractLock, Generation, LOCK_FORMAT};
pub use lock_error::LockError;
pub use lock_ops::Incompatible;
pub use lock_prune::Pruned;
pub use ops::{ClientOp, OpTarget, client_ops, op_keys};
pub use resumable_table::{is_resumable_stream, resumable_streams};
pub use table::{
    AcceptedContracts, BATCH_CONTRACT_KEY, OpContracts, bound_contracts, find_contract,
};

/// Domain-separation tag of an op digest.
pub const OP_CONTRACT_DOMAIN: &[u8] = b"cratestack/op-contract/v1\0";
/// Domain-separation tag of [`client_contract_digest`].
pub const CLIENT_CONTRACT_DOMAIN: &[u8] = b"cratestack/client-contract/v1\0";

fn digest_of(bytes: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(OP_CONTRACT_DOMAIN);
    hasher.update(bytes);
    hasher.finalize().into()
}

/// The canonical JSON an op digest hashes (what `cratestack contract print`
/// shows), or `None` when the schema exposes no op with that key.
pub fn op_contract_json(schema: &Schema, key: &str) -> Option<String> {
    let all = ops(schema);
    let op = all.iter().find(|op| op.key == key)?;
    // `canonical` is serde_json's output, always UTF-8: lossy never alters it.
    Some(String::from_utf8_lossy(&canonical(schema, op)).into_owned())
}

/// The digest of the op `key` (an RPC `op_id`, or `"<METHOD> <route>"` on
/// REST), or `None` when the schema exposes no such op.
///
/// ```
/// let schema: cratestack_core::Schema = serde_json::from_str(
///     r#"{"datasource":null,"auth":null,"config_blocks":[],"mixins":[],
///         "models":[],"types":[],"enums":[],"procedures":[]}"#,
/// )
/// .unwrap();
/// assert!(cratestack_core::op_contract_digest(&schema, "procedure.ping").is_none());
/// assert!(cratestack_core::op_contract_digests(&schema).is_empty());
/// ```
pub fn op_contract_digest(schema: &Schema, key: &str) -> Option<[u8; 32]> {
    let all = ops(schema);
    let op = all.iter().find(|op| op.key == key)?;
    Some(digest_of(&canonical(schema, op)))
}

/// Every op's digest, sorted by key.
pub fn op_contract_digests(schema: &Schema) -> Vec<(String, [u8; 32])> {
    ops(schema)
        .iter()
        .map(|op| (op.key.clone(), digest_of(&canonical(schema, op))))
        .collect()
}

/// Lowercase hex of a digest.
pub fn digest_hex(digest: &[u8; 32]) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// A build identity for the client-facing contract: a hash over the sorted
/// `[key, hex(op digest)]` table. It moves when any op's contract moves, a
/// new op appears or one disappears.
pub fn client_contract_digest(schema: &Schema) -> [u8; 32] {
    let table: Vec<[String; 2]> = op_contract_digests(schema)
        .into_iter()
        .map(|(key, digest)| [key, digest_hex(&digest)])
        .collect();
    let mut hasher = Sha256::new();
    hasher.update(CLIENT_CONTRACT_DOMAIN);
    // Infallible: a list of string pairs is always valid JSON.
    hasher.update(serde_json::to_vec(&table).expect("strings always serialize"));
    hasher.finalize().into()
}
