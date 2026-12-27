//! The wire shapes a [`ContractLock`] keeps beside its contracts, for a schema
//! that switches packed on. A packed body is read by the exact shape it was
//! written for, so a server goes on serving the shapes that locked clients were
//! built with, as it goes on accepting their contracts.

use std::collections::{BTreeMap, BTreeSet};

use sha2::{Digest, Sha256};

use super::digest_hex;
use super::lock::{ContractLock, is_hex_digest};
use super::lock_error::LockError;
use crate::schema::Schema;
use crate::wire_shape::{WIRE_SHAPE_DOMAIN, wire_shapes};

/// Every op with a wire shape: key, digest (hex) and canonical text. None for
/// a schema without the packed switch. An op whose shape cannot be made has
/// none: it is not served packed.
pub(super) fn current_shapes(schema: &Schema) -> Vec<(String, String, String)> {
    if !schema.packed {
        return Vec::new();
    }
    let shapes = wire_shapes(schema).into_iter();
    shapes
        .filter_map(|(key, shape)| {
            shape
                .ok()
                .map(|s| (key, digest_hex(&s.digest), s.canonical))
        })
        .collect()
}

fn shape_digest(canonical: &str) -> String {
    let hash = Sha256::new()
        .chain_update(WIRE_SHAPE_DOMAIN)
        .chain_update(canonical.as_bytes());
    digest_hex(&hash.finalize().into())
}

impl ContractLock {
    /// Every stored shape hashes to its key, and every generation names stored
    /// shapes only.
    pub(super) fn check_shapes(&self) -> Result<(), LockError> {
        for (claimed, canonical) in &self.shapes {
            if !is_hex_digest(claimed) {
                return Err(LockError::NotHex(claimed.clone()));
            }
            let actual = shape_digest(canonical);
            if &actual != claimed {
                return Err(LockError::Integrity {
                    claimed: claimed.clone(),
                    actual,
                });
            }
        }
        for generation in &self.generations {
            for (op, digest) in &generation.shapes {
                if !self.shapes.contains_key(digest) {
                    return Err(LockError::Dangling {
                        generation: generation.client_contract.clone(),
                        op: op.clone(),
                        digest: digest.clone(),
                    });
                }
            }
        }
        Ok(())
    }

    /// The canonical texts a server of `schema` reads packed bodies by: for each
    /// op the current shape, then the locked ones, newest first. Empty for a
    /// schema without the packed switch. A locked op that is gone is left out.
    pub fn served_shapes(&self, schema: &Schema) -> Vec<String> {
        let mut by_op: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (op, _, canonical) in current_shapes(schema) {
            by_op.insert(op, vec![canonical]);
        }
        let mut seen: BTreeSet<&String> = BTreeSet::new();
        for generation in self.generations.iter().rev() {
            for (op, digest) in &generation.shapes {
                if let (Some(texts), Some(old)) = (by_op.get_mut(op), self.shapes.get(digest))
                    && seen.insert(digest)
                    && !texts.contains(old)
                {
                    texts.push(old.clone());
                }
            }
        }
        by_op.into_values().flatten().collect()
    }
}
