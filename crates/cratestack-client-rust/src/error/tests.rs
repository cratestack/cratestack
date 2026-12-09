use super::*;

/// Connecting to a port nothing listens on is a reliable, offline way
/// to synthesize a genuine `reqwest::Error` (connection-refused on
/// loopback is near-instant and doesn't require real network access),
/// so tests can exercise the actual `TransportError`/`ClientError::
/// Transport` code path rather than only the untouched variants.
async fn synthesize_reqwest_error() -> reqwest::Error {
    // `reqwest`'s `rustls-no-provider` feature requires a crypto
    // provider installed before the first `Client` is built (#440) —
    // mirrors `client/core.rs`'s `ensure_crypto_provider`.
    // rustls 0.23.48 deprecates ring's provider (no post-quantum key exchange);
    // ring is chosen here on purpose (cratestack#440): aws-lc-rs is cratestack#334.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();

    reqwest::Client::new()
        .get("http://127.0.0.1:1")
        .send()
        .await
        .expect_err("connecting to a closed loopback port should fail")
}

#[tokio::test]
async fn transport_error_display_and_accessor_forward_to_reqwest() {
    let reqwest_err = synthesize_reqwest_error().await;
    let expected_message = reqwest_err.to_string();

    let transport = TransportError::from(reqwest_err);

    assert_eq!(transport.to_string(), expected_message);
    assert_eq!(transport.reqwest_error().to_string(), expected_message);
}

#[tokio::test]
async fn transport_error_into_source_round_trips_the_reqwest_error() {
    let reqwest_err = synthesize_reqwest_error().await;
    let expected_message = reqwest_err.to_string();

    let recovered = TransportError::from(reqwest_err).into_source();

    assert_eq!(recovered.to_string(), expected_message);
}

#[tokio::test]
async fn client_error_transport_chains_via_std_error_source() {
    let reqwest_err = synthesize_reqwest_error().await;
    let expected_message = reqwest_err.to_string();

    let client_err = ClientError::from(reqwest_err);

    // `From<reqwest::Error>` must land in the `Transport` variant.
    assert!(matches!(client_err, ClientError::Transport(_)));
    // The outer `Display` must include the inner reqwest message.
    assert!(client_err.to_string().contains(&expected_message));

    // Any caller walking the error chain via the std trait (anyhow,
    // tracing-error, generic e.source() logging) must still reach the
    // underlying reqwest::Error — this is the behavior that regressed
    // when `#[from] reqwest::Error` was replaced by the opaque
    // `TransportError` wrapper without wiring `#[source]`/`impl Error`.
    let source = std::error::Error::source(&client_err)
        .expect("ClientError::Transport should chain to the reqwest::Error via source()");
    assert_eq!(source.to_string(), expected_message);
}

#[test]
fn client_error_variants() {
    let transport_err = ClientError::State("state error".to_string());
    assert!(matches!(transport_err, ClientError::State(_)));

    let invalid_resp = ClientError::InvalidResponse("invalid".to_string());
    assert!(matches!(invalid_resp, ClientError::InvalidResponse(_)));

    let bad_input = ClientError::BadInput("bad".to_string());
    assert!(matches!(bad_input, ClientError::BadInput(_)));
}

#[test]
fn client_error_displays_correctly() {
    let err = ClientError::State("test error".to_string());
    assert_eq!(err.to_string(), "state error: test error");

    let err = ClientError::InvalidResponse("invalid".to_string());
    assert_eq!(err.to_string(), "invalid response: invalid");
}
