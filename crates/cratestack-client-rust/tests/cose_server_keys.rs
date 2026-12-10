//! Fetch-and-pin of the server's COSE keys at enrolment (ADR 0006 §8,
//! cratestack#1012): the key set is fetched, checked against the pins the
//! enrolment returned, and a response signed by an unpinned key is refused.

#![cfg(feature = "cose")]

use std::borrow::Cow;
use std::sync::{Arc, Mutex};

use cratestack_client_rust::cose::keyset::{
    COSE_KEY_SET_MEDIA_TYPE, COSE_KEYS_WELL_KNOWN_PATH, encode_cose_keyset, pin_of,
};
use cratestack_client_rust::cose::{
    CoseEnvelope, CoseMode, Ed25519Signer, StaticVerifierResolver, request_digest,
};
use cratestack_client_rust::transport::{
    HttpTransport, HttpTransportError, TransportRequest, TransportResponse,
};
use cratestack_client_rust::{
    ClientEnvelope, ClientError, EnvelopeError, MAX_KEY_SET_BYTES, RouteRef, SealCall,
    fetch_pinned_server_keys, pin_server_keys,
};
use cratestack_core::{Binding, BoundHeaders, InMemoryNonceStore, PathParams, ResponseBinding};
use http::header::CONTENT_TYPE;
use http::{HeaderMap, HeaderValue, StatusCode};
use url::Url;

const CBOR: &str = "application/cbor";
const CONTRACT: [u8; 32] = [0x55; 32];

fn seed(first: u8) -> [u8; 32] {
    std::array::from_fn(|i| first.wrapping_add(i as u8))
}

fn signer(first: u8) -> Ed25519Signer {
    Ed25519Signer::from_seed(&seed(first))
}

/// Answers every request with a fixed key set, and records the URLs asked.
struct Stub {
    status: StatusCode,
    content_type: &'static str,
    body: Vec<u8>,
    asked: Mutex<Vec<String>>,
}

impl Stub {
    fn serving(keys: &[&Ed25519Signer]) -> Self {
        let keys: Vec<_> = keys.iter().map(|key| key.verify_key()).collect();
        Self::raw(encode_cose_keyset(&keys).unwrap())
    }

    fn raw(body: Vec<u8>) -> Self {
        Self {
            status: StatusCode::OK,
            content_type: COSE_KEY_SET_MEDIA_TYPE,
            body,
            asked: Mutex::new(Vec::new()),
        }
    }
}

#[async_trait::async_trait]
impl HttpTransport for Stub {
    async fn send(
        &self,
        request: TransportRequest,
    ) -> Result<TransportResponse, HttpTransportError> {
        self.asked.lock().unwrap().push(request.url.to_string());
        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static(self.content_type));
        Ok(TransportResponse::buffered(
            self.status,
            headers,
            self.body.clone(),
        ))
    }
}

fn base() -> Url {
    Url::parse("https://api.example.com/v1").unwrap()
}

fn pins(keys: &[&Ed25519Signer]) -> Vec<String> {
    keys.iter().map(|key| pin_of(&key.verify_key())).collect()
}

fn binding(response: Option<ResponseBinding>) -> Binding<'static> {
    Binding {
        audience: Cow::Borrowed("payments"),
        method: Cow::Borrowed("POST"),
        route: Cow::Borrowed("/charges"),
        path_params: PathParams::Borrowed(&[]),
        query: None,
        contract_sha: CONTRACT,
        payload_media_type: Cow::Borrowed(CBOR),
        bound_headers: BoundHeaders::default(),
        response,
    }
}

/// A client (key 0x10) that trusts `resolver` for responses, and a server
/// signing with `server_key`, which answers one request.
async fn round_trip(
    resolver: Arc<dyn cratestack_client_rust::cose::CoseVerifierResolver>,
    server_key: Ed25519Signer,
) -> Result<(), ClientError> {
    let client_key = signer(0x10);
    let cose = CoseEnvelope::client(CoseMode::Sign1, Arc::new(client_key.clone()), resolver)
        .build()
        .unwrap();
    let client = ClientEnvelope::new(cose, "payments").unwrap();
    let route = RouteRef::new("/charges", &[]);
    let sealed = client
        .seal_call(SealCall::new("POST", route, CONTRACT).payload(b"\xa0", CBOR))
        .await
        .unwrap();
    let server = CoseEnvelope::server(
        CoseMode::Sign1,
        Arc::new(server_key),
        Arc::new(StaticVerifierResolver::new().with_key(client_key.verify_key())),
        Arc::new(InMemoryNonceStore::new()),
    )
    .build()
    .unwrap();
    server
        .open_request(sealed.body.clone(), &binding(None))
        .await
        .expect("the server opens the request");
    let answer = server
        .seal_response(
            b"\xa0",
            &binding(Some(ResponseBinding {
                request: request_digest(&sealed.body),
                status: 200,
            })),
        )
        .await
        .unwrap();
    let mut headers = HeaderMap::new();
    headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_static(CoseMode::Sign1.media_type()),
    );
    sealed.pending.open(200, &headers, answer).await.map(|_| ())
}

#[tokio::test]
async fn the_key_set_is_fetched_from_the_well_known_path_under_the_base() {
    let stub = Stub::serving(&[&signer(0x20)]);
    fetch_pinned_server_keys(&stub, &base(), &pins(&[&signer(0x20)]))
        .await
        .expect("pinned");
    assert_eq!(
        stub.asked.lock().unwrap().as_slice(),
        [format!(
            "https://api.example.com/v1{COSE_KEYS_WELL_KNOWN_PATH}"
        )]
    );
}

#[tokio::test]
async fn a_response_signed_by_a_pinned_key_opens() {
    let (old, new) = (signer(0x20), signer(0x30));
    let stub = Stub::serving(&[&new, &old]);
    // Rotation: both keys pinned, and each signs its own responses.
    let resolver = Arc::new(
        fetch_pinned_server_keys(&stub, &base(), &pins(&[&new, &old]))
            .await
            .unwrap(),
    );
    round_trip(resolver.clone(), old).await.expect("old key");
    round_trip(resolver, new).await.expect("new key");
}

#[tokio::test]
async fn a_response_signed_by_a_published_but_unpinned_key_is_refused() {
    let (pinned, rogue) = (signer(0x20), signer(0x30));
    // The server publishes both, but enrolment pinned only one.
    let stub = Stub::serving(&[&pinned, &rogue]);
    let resolver = Arc::new(
        fetch_pinned_server_keys(&stub, &base(), &pins(&[&pinned]))
            .await
            .unwrap(),
    );
    round_trip(resolver.clone(), pinned).await.expect("pinned");
    let error = round_trip(resolver, rogue).await.expect_err("unpinned");
    assert!(
        matches!(error, ClientError::Envelope(EnvelopeError::Unverified)),
        "{error:?}"
    );
}

#[tokio::test]
async fn a_key_set_with_no_pinned_key_pins_nothing() {
    let stub = Stub::serving(&[&signer(0x30)]);
    let error = fetch_pinned_server_keys(&stub, &base(), &pins(&[&signer(0x20)]))
        .await
        .expect_err("wrong set");
    assert!(matches!(error, ClientError::Codec(_)), "{error:?}");
}

#[tokio::test]
async fn no_pins_or_a_malformed_pin_is_refused_before_any_request() {
    let stub = Stub::serving(&[&signer(0x20)]);
    let none: [&str; 0] = [];
    let error = fetch_pinned_server_keys(&stub, &base(), &none)
        .await
        .expect_err("no pins");
    assert!(matches!(error, ClientError::BadInput(_)), "{error:?}");
    let error = fetch_pinned_server_keys(&stub, &base(), &["not-a-pin"])
        .await
        .expect_err("bad pin");
    assert!(matches!(error, ClientError::Codec(_)), "{error:?}");
    assert!(stub.asked.lock().unwrap().is_empty());
    assert!(pin_server_keys(&[], &none).is_err());
}

#[tokio::test]
async fn a_bad_answer_is_refused() {
    let good = Stub::serving(&[&signer(0x20)]);
    let pins = pins(&[&signer(0x20)]);
    let mut not_found = Stub::raw(good.body.clone());
    not_found.status = StatusCode::NOT_FOUND;
    let mut wrong_type = Stub::raw(good.body.clone());
    wrong_type.content_type = "text/html";
    let oversized = Stub::raw(vec![0; MAX_KEY_SET_BYTES + 1]);
    for (name, stub) in [
        ("404", not_found),
        ("media type", wrong_type),
        ("size", oversized),
    ] {
        let error = fetch_pinned_server_keys(&stub, &base(), &pins)
            .await
            .expect_err(name);
        assert!(
            matches!(error, ClientError::InvalidResponse(_)),
            "{name}: {error:?}"
        );
    }
    let garbage = Stub::raw(vec![0xff; 12]);
    let error = fetch_pinned_server_keys(&garbage, &base(), &pins)
        .await
        .expect_err("garbage");
    assert!(matches!(error, ClientError::Codec(_)), "{error:?}");
}
