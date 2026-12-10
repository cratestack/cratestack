//! A server's published key set, narrowed to the keys pinned at enrolment
//! (ADR 0006 §8). Decoding, thumbprints and the pin check are
//! `cratestack-cose`'s; this is the shape JS gets back.

use cratestack_cose::keyset::{PinnedVerifierResolver, parse_pins};

use super::fail::Fail;
use super::spec::{self, ServerKey};

/// The members of `keyset` (the bytes served at
/// `/.well-known/cratestack/cose-keys`) whose RFC 9679 thumbprint is one of
/// `pins` (unpadded base64url), as the `{ alg, bytes }` keys a client trusts.
/// Misuse for a malformed key set or pin, or when none of the keys is pinned.
pub(crate) fn pinned_server_keys(keyset: &[u8], pins: &[String]) -> Result<Vec<ServerKey>, Fail> {
    let pinned = PinnedVerifierResolver::from_keyset(keyset, &parse_pins(pins)?)?;
    pinned
        .keys()
        .iter()
        .map(|key| {
            let bytes = match (key.ed25519_bytes(), key.p256_sec1_uncompressed()) {
                (Some(public), _) => public.to_vec(),
                (None, Some(point)) => point.to_vec(),
                (None, None) => return Err(Fail::misuse("a key set holds public keys only")),
            };
            Ok(ServerKey {
                alg: spec::alg_name(key.alg())?.to_owned(),
                bytes,
            })
        })
        .collect()
}
