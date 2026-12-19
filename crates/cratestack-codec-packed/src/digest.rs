//! The three domains and the hashes made with them.

use sha2::{Digest, Sha256};

use crate::shape::Shape;

/// `v1` is the version of the encoding. A change to any rule of sections 3 to
/// 9 is `v2`, and every digest moves with it.
pub(crate) const SHAPE_DOMAIN: &[u8] = b"cratestack/wire-shape/v1\0";
/// Names the version of a batch, not an operation.
pub(crate) const BATCH_DOMAIN: &[u8] = b"cratestack/wire-batch/v1\0";
/// The fingerprint of one call, for idempotency.
pub(crate) const CALL_DOMAIN: &[u8] = b"cratestack/wire-call/v1\0";

pub(crate) fn shape_digest(canonical: &str) -> [u8; 32] {
    Sha256::new()
        .chain_update(SHAPE_DOMAIN)
        .chain_update(canonical.as_bytes())
        .finalize()
        .into()
}

pub(crate) fn prefix_of(digest: &[u8; 32]) -> [u8; 8] {
    let mut out = [0; 8];
    out.copy_from_slice(&digest[..8]);
    out
}

/// The 8 bytes that `Cratestack-Contract` holds for a batch.
pub(crate) fn batch_prefix() -> [u8; 8] {
    let whole: [u8; 32] = Sha256::new().chain_update(BATCH_DOMAIN).finalize().into();
    prefix_of(&whole)
}

/// What idempotency compares for one call: the same for a call sent alone
/// and for the same call inside a batch, and different under another shape.
///
/// It takes all 32 bytes of the digest, not the prefix: the prefix is enough
/// to find a shape among those a server serves, but a fingerprint must not
/// collide across shapes that the server no longer serves.
pub fn call_fingerprint(shape: &Shape, body: &[u8]) -> [u8; 32] {
    Sha256::new()
        .chain_update(CALL_DOMAIN)
        .chain_update(shape.digest())
        .chain_update(body)
        .finalize()
        .into()
}
