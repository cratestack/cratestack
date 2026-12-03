//! Shared test support: fixed keys, bindings, the payment fixture, fake
//! backends, and an independent (`coset`-based) way to sign arbitrary
//! protected bytes for the strict-parsing cases.
//!
//! Every key here is a TEST KEY, published in this repository. None of them
//! may ever be used outside tests.

#![allow(dead_code)]

pub mod backends;
pub mod fixture;
pub mod forge;

use std::borrow::Cow;
use std::sync::Arc;

use bytes::Bytes;
use cratestack_core::{
    Binding, BoundHeaders, CratestackError, InMemoryNonceStore, NonceStore, PathParams,
    RequestDigest, RequestKind, ResponseBinding,
};
use cratestack_cose::{
    CoseAlg, CoseEnvelope, CoseMode, CoseSigner, CoseVerifierResolver, Ed25519Signer, HmacSigner,
    P256Signer, StaticVerifierResolver,
};

/// Ed25519 seed: the bytes 0x00..=0x1f.
pub const ED25519_SEED: [u8; 32] = seq(0x00);
/// P-256 private scalar: RFC 6979 A.2.5's key.
pub const P256_SCALAR: &str = "c9afa9d845ba75166b5c215767b1d6934e50c3db36e89b127b8a622b120f6721";
/// HMAC secret: the bytes 0x40..=0x5f.
pub const HMAC_SECRET: [u8; 32] = seq(0x40);
/// A second Ed25519 seed, for "wrong key" candidates.
pub const OTHER_ED25519_SEED: [u8; 32] = seq(0x80);

/// `iat` of every vector: 2026-09-21T13:46:40Z.
pub const IAT: u64 = 1_790_000_000;
/// The 16-byte random-shaped `cti` (§5 `nonce` mode).
pub const CTI_16: &str = "3c9a5e71d20b48f6a1c7e4029b6d5f83";
/// The 2-byte counter-shaped `cti` (the ADR's §3 measurements).
pub const CTI_2: &str = "002a";

/// The op contract digest of every binding: SHA-256 of the ASCII text
/// `cratestack-cose test contract`.
pub fn contract_sha() -> [u8; 32] {
    use sha2::Digest;
    sha2::Sha256::digest(b"cratestack-cose test contract").into()
}

/// The digest of another op: SHA-256 of `cratestack-cose test contract
/// (another op)`.
pub fn other_contract_sha() -> [u8; 32] {
    use sha2::Digest;
    sha2::Sha256::digest(b"cratestack-cose test contract (another op)").into()
}

const fn seq(start: u8) -> [u8; 32] {
    let mut out = [0; 32];
    let mut i = 0;
    while i < 32 {
        out[i] = start + i as u8;
        i += 1;
    }
    out
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn unhex(text: &str) -> Vec<u8> {
    let text: String = text.split_whitespace().collect();
    assert!(text.len().is_multiple_of(2), "odd hex length");
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).expect("hex digit"))
        .collect()
}

pub fn unhex32(text: &str) -> [u8; 32] {
    unhex(text).try_into().expect("32 bytes")
}

pub fn ed25519() -> Ed25519Signer {
    Ed25519Signer::from_seed(&ED25519_SEED)
}

pub fn p256() -> P256Signer {
    P256Signer::from_scalar(&unhex32(P256_SCALAR)).expect("valid scalar")
}

pub fn hmac(alg: CoseAlg) -> HmacSigner {
    HmacSigner::new(alg, HMAC_SECRET.to_vec()).expect("valid HMAC key")
}

/// The signer for `alg`, as a trait object.
pub fn signer(alg: CoseAlg) -> Arc<dyn CoseSigner> {
    match alg {
        CoseAlg::Ed25519 => Arc::new(ed25519()),
        CoseAlg::Esp256 => Arc::new(p256()),
        _ => Arc::new(hmac(alg)),
    }
}

/// A resolver holding every fixed key: one per algorithm. An HMAC key is
/// bound to one algorithm, so the shared secret is listed twice, once for
/// HMAC 256/64 and once for 256/256 (the two share a `kid`).
pub fn resolver() -> Arc<dyn CoseVerifierResolver> {
    Arc::new(
        StaticVerifierResolver::new()
            .with_key(ed25519().verify_key())
            .with_key(p256().verify_key())
            .with_key(hmac(CoseAlg::Hmac256_64).verify_key())
            .with_key(hmac(CoseAlg::Hmac256_256).verify_key()),
    )
}

/// The audience every test binding is addressed to.
pub const AUDIENCE: &str = "payments";

pub fn rpc_request() -> Binding<'static> {
    Binding {
        audience: Cow::Borrowed(AUDIENCE),
        method: Cow::Borrowed("POST"),
        route: Cow::Borrowed("model.Payment.create"),
        path_params: PathParams::EMPTY,
        query: None,
        contract_sha: contract_sha(),
        payload_media_type: Cow::Borrowed("application/cbor"),
        bound_headers: BoundHeaders::NONE,
        response: None,
    }
}

pub const REST_PATH_PARAMS: &[&str] = &["acc_42", "pay_7"];

pub fn rest_request() -> Binding<'static> {
    Binding {
        method: Cow::Borrowed("PUT"),
        route: Cow::Borrowed("/accounts/{account_id}/payments/{id}"),
        path_params: PathParams::Borrowed(REST_PATH_PARAMS),
        query: Some(Cow::Borrowed("dry_run=false")),
        // A keyed, conditional update: the REST vectors carry both bound
        // headers (S1, cratestack#1006), the RPC ones neither.
        bound_headers: BoundHeaders {
            idempotency_key: Some(Cow::Borrowed("idem-7f3a")),
            if_match: Some(Cow::Borrowed("\"3\"")),
        },
        ..rpc_request()
    }
}

/// The response binding for `request`, answering the signed request
/// `request_body`.
pub fn response_to(
    request: &Binding<'static>,
    request_body: &[u8],
    status: u16,
) -> Binding<'static> {
    answering(
        request,
        cratestack_cose::request_digest(request_body),
        status,
    )
}

/// The response binding for `request`, answering the request `digest`
/// names (signed or unsigned).
pub fn answering(
    request: &Binding<'static>,
    digest: RequestDigest,
    status: u16,
) -> Binding<'static> {
    Binding {
        response: Some(ResponseBinding {
            request: digest,
            status,
        }),
        ..request.clone()
    }
}

/// The `RequestKind` a vector file's `request_kind` number names.
pub fn request_kind(code: u64) -> RequestKind {
    match code {
        0 => RequestKind::Unsigned,
        1 => RequestKind::Signed,
        other => panic!("unknown request_kind {other}"),
    }
}

/// A client envelope with the clock pinned at `iat` and `cti` pinned.
pub fn client(alg: CoseAlg, iat: u64, cti: &str) -> CoseEnvelope {
    let cti = unhex(cti);
    let iat = i64::try_from(iat).expect("iat fits");
    CoseEnvelope::client(alg.mode(), signer(alg), resolver())
        .clock(move || iat)
        .cti_source(move || Ok(cti.clone()))
        .build()
        .expect("client envelope")
}

/// A server envelope whose clock reads `now`, with a fresh nonce store.
pub fn server(alg: CoseAlg, now: u64) -> CoseEnvelope {
    server_with(alg, now, resolver(), Arc::new(InMemoryNonceStore::new()))
}

pub fn server_with(
    alg: CoseAlg,
    now: u64,
    resolver: Arc<dyn CoseVerifierResolver>,
    store: Arc<dyn NonceStore>,
) -> CoseEnvelope {
    let now = i64::try_from(now).expect("now fits");
    CoseEnvelope::server(alg.mode(), signer(alg), resolver, store)
        .clock(move || now)
        .build()
        .expect("server envelope")
}

/// Seal the payment fixture as a request with the fixed `iat`/`cti`.
pub async fn sealed_request(alg: CoseAlg, bind: &Binding<'_>) -> Bytes {
    client(alg, IAT, CTI_16)
        .seal_request(&fixture::payment_bytes(), bind)
        .await
        .expect("seal request")
}

pub fn mode_of(alg: CoseAlg) -> CoseMode {
    alg.mode()
}

/// Render an error as everything a peer or a log could see of it.
pub fn render(error: &CratestackError) -> String {
    format!(
        "{error:?}|{error}|{}|{}|{}|{:?}",
        error.code(),
        error.status_code(),
        error.public_message(),
        error.detail(),
    )
}

/// The real current time. Replay tests run on it rather than on [`IAT`]:
/// `InMemoryNonceStore` expires entries against the wall clock, so a nonce
/// recorded for a days-old `iat` is forgotten at once.
pub fn now() -> u64 {
    u64::try_from(cratestack_core::DateTime::now().unix_seconds()).expect("after 1970")
}

/// Seal the payment fixture as a request with `iat` and the fixed `cti`.
pub async fn sealed_request_at(alg: CoseAlg, bind: &Binding<'_>, iat: u64) -> Bytes {
    client(alg, iat, CTI_16)
        .seal_request(&fixture::payment_bytes(), bind)
        .await
        .expect("seal request")
}

/// A `Binding` rebuilt from a vector file's `binding` object, the way
/// another implementation would read it.
pub fn binding_from_json(json: &serde_json::Value) -> Binding<'static> {
    let text = |field: &str| Cow::Owned(json[field].as_str().expect(field).to_owned());
    let digest = |value: &serde_json::Value| -> Option<[u8; 32]> {
        value
            .as_str()
            .map(|hex| unhex(hex).try_into().expect("32 bytes"))
    };
    Binding {
        audience: text("audience"),
        method: text("method"),
        route: text("route"),
        path_params: PathParams::Owned(
            json["path_params"]
                .as_array()
                .expect("path_params")
                .iter()
                .map(|value| value.as_str().expect("tstr").to_owned())
                .collect(),
        ),
        query: json["query"]
            .as_str()
            .map(|query| Cow::Owned(query.to_owned())),
        contract_sha: digest(&json["contract_sha"]).expect("contract_sha"),
        payload_media_type: text("payload_type"),
        bound_headers: BoundHeaders {
            idempotency_key: json["bound_headers"]["idempotency_key"]
                .as_str()
                .map(|value| Cow::Owned(value.to_owned())),
            if_match: json["bound_headers"]["if_match"]
                .as_str()
                .map(|value| Cow::Owned(value.to_owned())),
        },
        response: json["status"].as_u64().map(|status| ResponseBinding {
            request: RequestDigest {
                kind: request_kind(json["request_kind"].as_u64().expect("request_kind")),
                digest: digest(&json["request_digest"]).expect("request_digest"),
            },
            status: u16::try_from(status).expect("status"),
        }),
    }
}
