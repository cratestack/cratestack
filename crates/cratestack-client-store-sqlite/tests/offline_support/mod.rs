//! Shared fixtures for the offline queue tests: a device, a queue, and a
//! server that opens requests in `window` replay mode.
#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::post;
use cratestack_client_rust::cose::{
    CoseAlg, CoseEnvelope, CoseMode, Ed25519Signer, StaticVerifierResolver,
};
use cratestack_client_rust::{ClientEnvelope, OfflineQueue, RouteRef, SealCall};
use cratestack_client_store_sqlite::SqliteStateStore;
use cratestack_core::{
    Binding, BoundHeaders, InMemoryReplayWindowStore, PathParams, ReplayWindowStore,
};

pub const CONTRACT: [u8; 32] = [0x42; 32];
/// When the device made its mutations: 2026-09-21T13:46:40Z.
pub const CREATED_AT: i64 = 1_790_000_000;
const DEVICE_SEED: [u8; 32] = [7; 32];
const SERVER_SEED: [u8; 32] = [9; 32];

pub fn tmp_path(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/client-store-sqlite-tests")
        .join(format!("offline-{label}-{nanos}.sqlite"))
}

/// The device's envelope; the clock is pinned so sealing is deterministic.
pub fn device_envelope() -> ClientEnvelope {
    let signer = Ed25519Signer::from_seed(&DEVICE_SEED);
    let server_keys = StaticVerifierResolver::new();
    let cose = CoseEnvelope::client(CoseMode::Sign1, Arc::new(signer), Arc::new(server_keys))
        .clock(|| CREATED_AT)
        .build()
        .unwrap();
    ClientEnvelope::new(cose, "payments").unwrap()
}

pub fn queue(store: &Arc<SqliteStateStore>) -> OfflineQueue {
    OfflineQueue::new(device_envelope(), store.clone())
}

pub fn call(payload: &[u8]) -> SealCall<'_> {
    SealCall::new("POST", RouteRef::new("/charges", &[]), CONTRACT)
        .payload(payload, "application/cbor")
}

pub fn binding_for_tests() -> Binding<'static> {
    binding()
}

fn binding() -> Binding<'static> {
    Binding {
        audience: "payments".into(),
        method: "POST".into(),
        route: "/charges".into(),
        path_params: PathParams::EMPTY,
        query: None,
        contract_sha: CONTRACT,
        payload_media_type: "application/cbor".into(),
        bound_headers: BoundHeaders::NONE,
        response: None,
    }
}

/// A server envelope in `window` mode that knows the device's key. Its clock
/// is 72 hours after the mutations were made.
pub fn server_envelope(window: Arc<dyn ReplayWindowStore>) -> CoseEnvelope {
    let device = Ed25519Signer::from_seed(&DEVICE_SEED);
    let resolver = StaticVerifierResolver::new().with_key(device.verify_key());
    let signer = Ed25519Signer::from_seed(&SERVER_SEED);
    CoseEnvelope::server_windowed(
        CoseAlg::Ed25519.mode(),
        Arc::new(signer),
        Arc::new(resolver),
        window,
    )
    .clock(|| CREATED_AT + 72 * 3600)
    .build()
    .unwrap()
}

pub struct TestServer {
    pub url: String,
    pub executed: Arc<Mutex<Vec<Vec<u8>>>>,
    pub unavailable: Arc<AtomicBool>,
}

struct ServerState {
    envelope: CoseEnvelope,
    executed: Arc<Mutex<Vec<Vec<u8>>>>,
    unavailable: Arc<AtomicBool>,
}

async fn charges(State(state): State<Arc<ServerState>>, body: Bytes) -> StatusCode {
    if state.unavailable.load(Ordering::SeqCst) {
        return StatusCode::SERVICE_UNAVAILABLE;
    }
    match state.envelope.open_request(body, &binding()).await {
        Ok(opened) => {
            state.executed.lock().unwrap().push(opened.payload.to_vec());
            StatusCode::OK
        }
        Err(cratestack_core::CratestackError::Unauthorized(_)) => StatusCode::UNAUTHORIZED,
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

/// A server that opens `POST /charges` with `server_windowed` and the given store.
pub async fn spawn_server(window: Arc<dyn ReplayWindowStore>) -> TestServer {
    cratestack_client_rust::ensure_crypto_provider();
    let executed = Arc::new(Mutex::new(Vec::new()));
    let unavailable = Arc::new(AtomicBool::new(false));
    let state = Arc::new(ServerState {
        envelope: server_envelope(window),
        executed: executed.clone(),
        unavailable: unavailable.clone(),
    });
    let router = Router::new()
        .route("/charges", post(charges))
        .with_state(state);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/charges", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    TestServer {
        url,
        executed,
        unavailable,
    }
}

pub fn default_window() -> Arc<dyn ReplayWindowStore> {
    Arc::new(InMemoryReplayWindowStore::default())
}
