//! `CoseEnvelope::with_counter`: sealing under a caller-allocated device
//! counter, which a `window` server reads back as exactly that counter.

mod common;

use std::sync::Arc;

use common::{IAT, rest_request};
use cratestack_core::{InMemoryReplayWindowStore, ReplayWindowStore};
use cratestack_cose::{CoseAlg, CoseEnvelope};

#[test]
fn the_counter_cti_is_the_minimal_big_endian_form() {
    assert_eq!(CoseEnvelope::counter_cti(0), [0]);
    assert_eq!(CoseEnvelope::counter_cti(1), [1]);
    assert_eq!(CoseEnvelope::counter_cti(255), [255]);
    assert_eq!(CoseEnvelope::counter_cti(256), [1, 0]);
    assert_eq!(CoseEnvelope::counter_cti(0x0102_0304), [1, 2, 3, 4]);
    assert_eq!(CoseEnvelope::counter_cti(u32::MAX), [255; 4]);
}

#[tokio::test]
async fn a_sealed_request_carries_the_chosen_counter() {
    let alg = CoseAlg::Ed25519;
    let window = Arc::new(InMemoryReplayWindowStore::default());
    let server = CoseEnvelope::server_windowed(
        alg.mode(),
        common::signer(alg),
        common::resolver(),
        window.clone(),
    )
    .clock(|| i64::try_from(IAT).unwrap())
    .build()
    .unwrap();
    let client = common::client(alg, IAT, common::CTI_16);
    let payload = common::fixture::payment_bytes();
    let sealed = client
        .with_counter(300)
        .seal_request(&payload, &rest_request())
        .await
        .unwrap();
    server.open_request(sealed, &rest_request()).await.unwrap();
    // Counter 300 is recorded: a request under 300 again is a replay.
    let again = client
        .with_counter(300)
        .seal_request(&payload, &rest_request())
        .await
        .unwrap();
    assert!(server.open_request(again, &rest_request()).await.is_err());
    assert!(
        window
            .accept(client.kid(), 301)
            .await
            .unwrap()
            .is_accepted()
    );
}
