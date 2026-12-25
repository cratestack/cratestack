//! `cratestack-cose`: the COSE envelope of ADR 0006, unary part (P0).
//!
//! A signed body is the codec's output wrapped as a COSE_Sign1 (tag 18) or
//! COSE_Mac0 (tag 17), bound to the request through external AAD that is
//! rebuilt on both sides and never sent:
//!
//! ```text
//! typed value ──CborCodec──▶ payload bytes ──CoseEnvelope──▶ COSE_Sign1 / COSE_Mac0
//!                                 ▲                               │
//!                                 └──────── verified as-is ◀──────┘
//! ```
//!
//! - [`CoseEnvelope`] implements `cratestack_core::CratestackEnvelope`, and
//!   also offers typed methods ([`CoseEnvelope::open_request`] and the
//!   rest) that need no `CratestackContext`, for the axum layer
//!   (cratestack#1006), which runs before a context exists.
//! - [`CoseSigner`] and [`CoseVerifierResolver`] are the key seams: a KMS or
//!   HSM signs without exporting the key, and a resolver may return several
//!   candidates for one `kid`.
//! - [`external_aad`] defines the binding (§4), which includes the
//!   receiving service's `audience` (never empty, and distinct from the
//!   audience the service seals its own outbound requests for);
//!   [`request_digest`] and [`request_digest_unsigned`] bind a response to
//!   its request, the latter through the client's [`RequestNonce`]
//!   (`Cratestack-Nonce`), and each returns its digest together with the
//!   `RequestKind` the response AAD binds; [`thumbprint`] the RFC 9679 key
//!   ids (§3).
//! - [`KeyProviderMacKeys`] turns `cratestack_core::KeyProvider` secrets
//!   into Mac0 keys.
//!
//! **Wire format:** the server layer (cratestack#1006) and the Rust client
//! (cratestack#1007) ship together in the release that freezes binding
//! version 1 (#1082); from it on the wire format changes only with a new
//! [`BINDING_VERSION`].
//!
//! **Algorithms:** Ed25519 (`-19`, the default) and ESP256 (`-9`) for
//! Sign1, HMAC 256/64 (`4`) and 256/256 (`5`) for Mac0. Nothing else is
//! accepted, including the deprecated `-8` and `-7` (see [`CoseAlg`]).
//!
//! **Errors (§10):** every failed check is the same
//! `CratestackError::Unauthorized` carrying [`UNAUTHENTICATED`]; a failing
//! key resolver, nonce store or signer is `CratestackError::Internal`, and
//! so is local misuse (see [`CoseEnvelope`]).
//!
//! **The `auth` feature** (off by default) adds `cratestack_cose::auth`: the
//! `cratestack-auth` adapters (`ServiceSigningKey` as a signer,
//! `DeviceKeyResolver` as a resolver), the bridge to its Redis nonce
//! store, and the COSE enrolment challenge code moved out of
//! `cratestack-auth`. It is this crate's only edge to `cratestack-auth`.
//!
//! **Claim objects** ([`claims`]): [`sign_claims`] / [`open_claims`] produce and
//! verify a self-contained `COSE_Sign1` with a mandatory `typ`, RFC 9597 CWT
//! claims and no freshness or replay check, for a payload signed offline and
//! delivered later. Unrelated to the envelope: neither opens as the other.
//!
//! **Chain streams:** [`CoseEnvelope::chain_sealer`] signs one, [`CoseEnvelope::chain_verifier`] verifies it incrementally (cratestack#1009). **Not here yet:** `window` replay (P2).
//!
//! # Where this departs from the ADR's sketch
//!
//! - The outer structure is emitted and parsed by hand, not with `coset`
//!   (see the private `cbor` module's doc); `coset` is a dev-dependency
//!   that the tests check the bytes against.
//! - Algorithms are the closed [`CoseAlg`], not `coset::iana::Algorithm`.
//! - The payload is encoded in place only on the `seal_value` path
//!   (`CratestackEnvelope::seal_value`, [`CoseEnvelope::seal_request_value`]
//!   and [`CoseEnvelope::seal_response_value`]). `seal` receives bytes that
//!   are already encoded and copies them into the message once.
//! - For in-process signers (HMAC, ESP256 and Ed25519) the signature is
//!   computed over the to-be-signed structure in pieces, with no copy of
//!   the payload; Ed25519 runs both PureEdDSA passes over the pieces (see
//!   [`Ed25519Signer`]). A KMS or HSM signer keeps the default
//!   [`CoseSigner::sign_chunks`] and is handed the structure in one buffer.
//!   Verification never builds it contiguously.
//! - ESP256 signatures are low-`s` only: the sealer normalises them, the
//!   opener rejects a high `s`, so no third party can re-spell a signed
//!   message.

mod aad;
mod alg;
#[cfg(feature = "auth")]
pub mod auth;
mod call;
mod cbor;
mod chain;
mod chain_types;
mod chain_verify;
mod chain_verify_resume;
pub mod claims;
mod envelope;
mod error;
mod header;
mod keys;
pub mod keyset;
mod maybe_send;
mod open;
mod open_replay;
mod opened;
mod replay;
mod seal;
mod seal_parts;
mod seal_prepare;
mod tbs;
pub mod thumbprint;
mod wire;

pub use aad::{BINDING_VERSION, external_aad};
pub use alg::{CoseAlg, CoseMode};
pub use call::{CallBinding, contract_header_value};
#[cfg(not(target_arch = "wasm32"))]
pub use chain::ChainSealer;
pub use chain_verify::{
    ChainEnd, ChainError, ChainFrame, ChainVerifier, Checkpoint, ResumeCheckpoint,
};
pub use claims::{
    ClaimsError, CwtClaims, MAX_AUD_LEN, MAX_CTI_LEN, MAX_ISS_LEN, MAX_SUB_LEN, MAX_TYP_LEN,
    OpenedClaims, open_claims, sign_claims,
};
/// Defined in `cratestack-core` since the cratestack#1006 API review (so
/// the axum layer's `envelope` feature needs no COSE crate), and
/// re-exported here unchanged: every path under `cratestack_cose` keeps
/// working.
pub use cratestack_core::{
    NONCE_HEADER, NONCE_HEADER_VALUE_LEN, REQUEST_NONCE_LEN, RequestNonce, request_digest,
    request_digest_unsigned,
};
pub use envelope::{CoseEnvelope, CoseEnvelopeBuilder, CoseRole};
pub use error::UNAUTHENTICATED;
pub use keys::{
    CoseSigner, CoseVerifierResolver, CoseVerifyKey, Ed25519Signer, ExternalSigner, HmacSecret,
    HmacSigner, KeyProviderMacKeys, MIN_HMAC_SECRET_LEN, P256Signer, RegistryVerifierResolver,
    StaticVerifierResolver,
};
pub use maybe_send::{MaybeSend, MaybeSendSync};
pub use opened::Opened;
pub use replay::{DEFAULT_SKEW_SECS, RANDOM_CTI_LEN, random_request_nonce};
pub use seal_parts::SealedParts;
