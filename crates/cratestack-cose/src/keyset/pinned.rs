//! A client's pin: only keys whose thumbprint was learned at enrolment.

use cratestack_core::CratestackError;

use super::decode_cose_keyset;
use crate::alg::CoseAlg;
use crate::keys::{CoseVerifierResolver, CoseVerifyKey};

/// A [`CoseVerifierResolver`] over a fetched key set, restricted to the
/// thumbprints pinned at enrolment (ADR 0006 §8).
///
/// The key set is fetched over the network, so it is never trusted on its
/// own: a key in it that was not pinned is unknown, however well it
/// verifies. Rotation works because the enrolment response pins every key
/// the server will sign with (old and new), and the `kid` then selects
/// between them. A server that adds a key later must be re-pinned; a key
/// set that grows is not a trust grant.
#[derive(Debug, Clone)]
pub struct PinnedVerifierResolver {
    keys: Vec<CoseVerifyKey>,
}

impl PinnedVerifierResolver {
    /// Keep the members of `published` whose full RFC 9679 thumbprint is in
    /// `pinned`. Fails with `CratestackError::Validation` when none match
    /// (every key unpinned), because a client that pinned keys and sees
    /// none of them has been handed the wrong set.
    pub fn new(
        published: Vec<CoseVerifyKey>,
        pinned: &[[u8; 32]],
    ) -> Result<Self, CratestackError> {
        let keys: Vec<_> = published
            .into_iter()
            .filter(|key| pinned.contains(&key.thumbprint()))
            .collect();
        if keys.is_empty() {
            return Err(CratestackError::Validation(
                "none of the published keys is pinned".to_owned(),
            ));
        }
        Ok(Self { keys })
    }

    /// As [`new`](Self::new), from the bytes served at
    /// [`COSE_KEYS_WELL_KNOWN_PATH`](super::COSE_KEYS_WELL_KNOWN_PATH).
    pub fn from_keyset(bytes: &[u8], pinned: &[[u8; 32]]) -> Result<Self, CratestackError> {
        Self::new(decode_cose_keyset(bytes)?, pinned)
    }

    /// The pinned keys, for a client that builds its trust root from them.
    pub fn keys(&self) -> &[CoseVerifyKey] {
        &self.keys
    }
}

#[cfg_attr(not(target_arch = "wasm32"), async_trait::async_trait)]
#[cfg_attr(target_arch = "wasm32", async_trait::async_trait(?Send))]
impl CoseVerifierResolver for PinnedVerifierResolver {
    async fn resolve(
        &self,
        kid: &[u8],
        alg: CoseAlg,
    ) -> Result<Vec<CoseVerifyKey>, CratestackError> {
        Ok(self
            .keys
            .iter()
            .filter(|key| key.kid().as_slice() == kid && key.supports(alg))
            .cloned()
            .collect())
    }
}
