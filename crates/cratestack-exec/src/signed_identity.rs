//! The `(kid, cti)` of a verified signed request, and the idempotency key
//! derived from it (ADR 0006 sections 5 and 12; cratestack#1017).

use std::borrow::Cow;
use std::fmt::Write;

use crate::OpInput;

/// Who signed a request (`kid`) and which token it carried (`cti`), both
/// already verified by the transport. L3 only derives a key from them; it
/// does not check signatures, and the replay window stays the verifier's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignedIdentity<'a> {
    /// Signing key id.
    pub kid: &'a str,
    /// The token's unique id, as raw bytes (a CWT `cti` is a byte string).
    pub cti: &'a [u8],
}

impl SignedIdentity<'_> {
    /// The derived key: `cti:<kid byte length>:<kid>:<cti hex>`. The length
    /// prefix keeps it injective when `kid` contains `:`, so two distinct
    /// `(kid, cti)` pairs never share a key.
    pub fn idempotency_key(&self) -> String {
        let mut key = format!("cti:{}:{}:", self.kid.len(), self.kid);
        for byte in self.cti {
            let _ = write!(key, "{byte:02x}");
        }
        key
    }
}

impl<'a> OpInput<'a> {
    /// Attach the verified `(kid, cti)`; used only when the call carries no
    /// explicit idempotency key.
    pub fn with_signed_identity(mut self, identity: SignedIdentity<'a>) -> Self {
        self.signed_identity = Some(identity);
        self
    }

    /// The key [`crate::OpExecutor::admit`] reserves under: the explicit
    /// key if present, else the one derived from the signed identity. Pass
    /// this to `complete`/`release`.
    pub fn effective_idempotency_key(&self) -> Option<Cow<'a, str>> {
        match (self.idempotency_key, self.signed_identity) {
            (Some(key), _) => Some(Cow::Borrowed(key)),
            (None, Some(id)) => Some(Cow::Owned(id.idempotency_key())),
            (None, None) => None,
        }
    }
}
