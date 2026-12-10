//! `window` replay mode through the envelope (ADR 0006 §5): a per-kid
//! counter instead of skew plus a nonce store.

mod common;

use std::sync::Arc;

use bytes::Bytes;
use common::{IAT, rest_request};
use cratestack_core::{
    CratestackError, InMemoryReplayWindowStore, ReplayVerdict, ReplayWindowStore,
};
use cratestack_cose::{CoseAlg, CoseEnvelope, UNAUTHENTICATED};

const ALG: CoseAlg = CoseAlg::Ed25519;

fn is_coarse_401<T: std::fmt::Debug>(result: &Result<T, CratestackError>) -> bool {
    matches!(result, Err(CratestackError::Unauthorized(m)) if m == UNAUTHENTICATED)
}

fn server(store: Arc<dyn ReplayWindowStore>, now: u64) -> CoseEnvelope {
    let now = i64::try_from(now).expect("fits");
    CoseEnvelope::server_windowed(ALG.mode(), common::signer(ALG), common::resolver(), store)
        .clock(move || now)
        .build()
        .expect("server")
}

/// A request signed at `iat` carrying `counter` as its `cti`.
async fn request(iat: u64, cti_hex: &str) -> Bytes {
    common::client(ALG, iat, cti_hex)
        .seal_request(&common::fixture::payment_bytes(), &rest_request())
        .await
        .expect("seal")
}

fn counter(n: u32) -> String {
    let bytes = n.to_be_bytes();
    let skip = bytes.iter().take(3).take_while(|b| **b == 0).count();
    common::hex(&bytes[skip..])
}

async fn open(server: &CoseEnvelope, iat: u64, n: u32) -> Result<(), CratestackError> {
    server
        .open_request(request(iat, &counter(n)).await, &rest_request())
        .await
        .map(|_| ())
}

#[tokio::test]
async fn in_order_counters_open_and_a_reuse_is_a_replay() {
    let server = server(Arc::new(InMemoryReplayWindowStore::default()), IAT);
    for n in 1..=3 {
        open(&server, IAT, n).await.expect("new counter");
    }
    assert!(is_coarse_401(&open(&server, IAT, 2).await), "reuse");
}

#[tokio::test]
async fn a_counter_at_the_floor_is_refused_and_one_inside_the_window_is_not() {
    let server = server(Arc::new(InMemoryReplayWindowStore::default()), IAT);
    open(&server, IAT, 1000).await.expect("highest");
    assert!(is_coarse_401(&open(&server, IAT, 936).await), "floor");
    assert!(is_coarse_401(&open(&server, IAT, 1).await), "far below");
    open(&server, IAT, 937).await.expect("oldest in the window");
    open(&server, IAT, 990).await.expect("out of order");
    assert!(is_coarse_401(&open(&server, IAT, 990).await), "then reuse");
}

/// The point of `window` (§5): validity has no time limit. A request signed
/// 72 hours before the server's clock opens; in `nonce` mode it is a `401`.
#[tokio::test]
async fn an_old_request_opens_when_its_counter_is_new() {
    let now = IAT + 72 * 3600;
    let server = server(Arc::new(InMemoryReplayWindowStore::default()), now);
    open(&server, IAT, 1).await.expect("signed three days ago");
    let nonce_server = common::server(ALG, now);
    let old = common::sealed_request_at(ALG, &rest_request(), IAT).await;
    assert!(is_coarse_401(
        &nonce_server.open_request(old, &rest_request()).await
    ));
}

#[tokio::test]
async fn a_random_or_non_minimal_cti_is_refused_in_window_mode() {
    let store = Arc::new(InMemoryReplayWindowStore::default());
    let server = server(store.clone(), IAT);
    for cti in ["3c9a5e71d20b48f6a1c7e4029b6d5f83", "0005", "0000"] {
        let result = server
            .open_request(request(IAT, cti).await, &rest_request())
            .await;
        assert!(is_coarse_401(&result), "cti {cti}: {result:?}");
    }
    // Nothing was recorded, so counter 5 is still new.
    open(&server, IAT, 5).await.expect("5 was not burned");
}

/// A forged message must not burn the sender's counter.
#[tokio::test]
async fn the_counter_is_recorded_only_after_verification() {
    let store = Arc::new(InMemoryReplayWindowStore::default());
    let server = server(store.clone(), IAT);
    let sealed = request(IAT, &counter(7)).await;
    let mut forged = sealed.to_vec();
    let last = forged.len() - 1;
    forged[last] ^= 1;
    let result = server
        .open_request(Bytes::from(forged), &rest_request())
        .await;
    assert!(is_coarse_401(&result));
    server
        .open_request(sealed, &rest_request())
        .await
        .expect("the genuine message still opens");
}

struct DownStore;

#[async_trait::async_trait]
impl ReplayWindowStore for DownStore {
    async fn accept(&self, _kid: &[u8], _counter: u32) -> Result<ReplayVerdict, CratestackError> {
        Err(CratestackError::Unavailable("redis down".to_owned()))
    }
}

/// Fail closed: a store that cannot answer refuses the request with a
/// non-401 error (a `500`), and never opens it.
#[tokio::test]
async fn a_failing_store_refuses_the_request() {
    let server = server(Arc::new(DownStore), IAT);
    let result = open(&server, IAT, 1).await;
    assert!(
        matches!(result, Err(CratestackError::Internal(_))),
        "{result:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_opens_of_one_message_have_one_winner() {
    let server = server(Arc::new(InMemoryReplayWindowStore::default()), IAT);
    let sealed = request(IAT, &counter(9)).await;
    let tasks: Vec<_> = (0..32)
        .map(|_| {
            let (server, sealed) = (server.clone(), sealed.clone());
            tokio::spawn(async move { server.open_request(sealed, &rest_request()).await.is_ok() })
        })
        .collect();
    let mut opened = 0;
    for task in tasks {
        opened += usize::from(task.await.expect("task"));
    }
    assert_eq!(opened, 1);
}
