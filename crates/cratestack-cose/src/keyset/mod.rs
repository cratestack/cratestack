//! A server's published verification keys as a COSE_KeySet (RFC 9052 §7,
//! ADR 0006 §8), and the pin a client takes from them.
//!
//! Only public keys can be published: [`encode_cose_keyset`] takes
//! [`CoseVerifyKey`]s, which hold no private half, and refuses HMAC keys
//! (a MAC secret is the signing key). The decoder is as strict as the
//! encoder is deterministic, so one key set has one encoding.
//!
//! Each COSE_Key carries `kty`, `kid` (the 8-byte thumbprint prefix, §3),
//! `alg` and the public coordinates, in deterministic map order. Nothing
//! else is allowed on decode, so a `d` (private) parameter is a rejection,
//! not an ignored extra.

mod decode;
mod encode;
mod pin;
mod pinned;

pub use decode::decode_cose_keyset;
pub use encode::encode_cose_keyset;
pub use pin::{parse_pins, pin_of};
pub use pinned::PinnedVerifierResolver;

/// The media type of a COSE_KeySet (IANA: `application/cose-key-set`).
pub const COSE_KEY_SET_MEDIA_TYPE: &str = "application/cose-key-set";

/// Where a server publishes its response-signing keys.
pub const COSE_KEYS_WELL_KNOWN_PATH: &str = "/.well-known/cratestack/cose-keys";

/// The most keys a key set may hold (rotation needs a handful).
pub const MAX_KEYSET_KEYS: usize = 32;

pub(crate) const LABEL_KTY: i64 = 1;
pub(crate) const LABEL_KID: i64 = 2;
pub(crate) const LABEL_ALG: i64 = 3;
pub(crate) const LABEL_CRV: i64 = -1;
pub(crate) const LABEL_X: i64 = -2;
pub(crate) const LABEL_Y: i64 = -3;
pub(crate) const KTY_OKP: i64 = 1;
pub(crate) const KTY_EC2: i64 = 2;
pub(crate) const CRV_P256: i64 = 1;
pub(crate) const CRV_ED25519: i64 = 6;
