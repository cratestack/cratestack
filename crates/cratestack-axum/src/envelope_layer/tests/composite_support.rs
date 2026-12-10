//! The composite envelope's fixtures: one server accepting both message
//! types, and a client for each, with distinct keys per mode.

use std::sync::Arc;

use bytes::Bytes;
use cratestack_core::{CratestackError, InMemoryNonceStore, RequestDigest, ResponseBinding};
use cratestack_cose::{
    CoseAlg, CoseEnvelope, CoseMode, HmacSigner, StaticVerifierResolver, thumbprint,
};
use http::StatusCode;

use super::support::{Call, client_signer, server_signer};
use crate::envelope_layer::CompositeEnvelope;

pub const MAC0: &str = "application/cose; cose-type=\"cose-mac0\"";

const CLIENT_SECRET: [u8; 32] = [0x11; 32];
const SERVER_SECRET: [u8; 32] = [0x22; 32];

pub fn mac_client_signer() -> HmacSigner {
    HmacSigner::new(CoseAlg::Hmac256_256, CLIENT_SECRET).expect("secret")
}

pub fn mac_server_signer() -> HmacSigner {
    HmacSigner::new(CoseAlg::Hmac256_256, SERVER_SECRET).expect("secret")
}

/// The principal the Mac0 caller maps to: `cose:` + its key's thumbprint.
pub fn mac_principal() -> String {
    format!(
        "cose:{}",
        hex(&thumbprint::symmetric_thumbprint(&CLIENT_SECRET))
    )
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn sign1_server() -> CoseEnvelope {
    super::support::server_envelope()
}

pub fn mac0_server_with(resolver: StaticVerifierResolver) -> CoseEnvelope {
    CoseEnvelope::server(
        CoseMode::Mac0,
        Arc::new(mac_server_signer()),
        Arc::new(resolver),
        Arc::new(InMemoryNonceStore::new()),
    )
    .build()
    .expect("mac0 server")
}

pub fn mac0_server() -> CoseEnvelope {
    mac0_server_with(StaticVerifierResolver::new().with_key(mac_client_signer().verify_key()))
}

pub fn composite() -> CompositeEnvelope {
    CompositeEnvelope::new(sign1_server(), mac0_server()).expect("composite")
}

pub fn mac0_client() -> CoseEnvelope {
    CoseEnvelope::client(
        CoseMode::Mac0,
        Arc::new(mac_client_signer()),
        Arc::new(StaticVerifierResolver::new().with_key(mac_server_signer().verify_key())),
    )
    .build()
    .expect("mac0 client")
}

pub fn sign1_client() -> CoseEnvelope {
    super::support::client_envelope()
}

/// A request as `client` seals it.
pub async fn seal(client: &CoseEnvelope, call: &Call, payload: &[u8]) -> Bytes {
    client
        .seal_request(payload, &call.binding(None))
        .await
        .expect("seal")
}

/// A response, opened as `client` would.
pub async fn open(
    client: &CoseEnvelope,
    call: &Call,
    request: RequestDigest,
    status: StatusCode,
    body: Bytes,
) -> Result<Bytes, CratestackError> {
    let response = ResponseBinding {
        request,
        status: status.as_u16(),
    };
    client
        .open_response(body, &call.binding(Some(response)))
        .await
        .map(|opened| opened.payload)
}

/// `keys` both clients' keys known to *both* inner envelopes: the worst
/// mix-up a deployer can configure.
pub fn crossed_composite() -> CompositeEnvelope {
    let both = || {
        StaticVerifierResolver::new()
            .with_key(client_signer().verify_key())
            .with_key(mac_client_signer().verify_key())
    };
    let sign1 = CoseEnvelope::server(
        CoseMode::Sign1,
        Arc::new(server_signer()),
        Arc::new(both()),
        Arc::new(InMemoryNonceStore::new()),
    )
    .build()
    .expect("sign1 server");
    CompositeEnvelope::new(sign1, mac0_server_with(both())).expect("composite")
}
