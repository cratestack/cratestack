//! What the composite refuses: every refusal is the layer's coarse,
//! unsigned `401` and the router never runs. A message is never tried
//! against the other envelope.

use bytes::Bytes;
use cratestack_core::{CratestackError, VerifiedSigner};
use cratestack_cose::CoseMode;
use http::{Method, StatusCode};

use super::composite_support::*;
use super::fixtures::{Hits, REST_ROUTES, rest_router};
use super::support::*;
use crate::envelope_layer::{
    CompositeEnvelope, EnvelopeLayer, EnvelopeMode, OpenedRequest, SealContext, ServerEnvelope,
};

fn router(envelope: CompositeEnvelope, hits: &Hits) -> axum::Router {
    let layer = EnvelopeLayer::builder(envelope, AUDIENCE, CONTRACTS)
        .policy(EnvelopeMode::Required)
        .rest("", &REST_ROUTES)
        .build()
        .expect("layer");
    rest_router(layer, hits)
}

fn call() -> Call {
    Call::new(Method::POST, "/widgets", &[])
}

/// `body` with its first byte replaced.
fn retagged(body: &Bytes, tag: u8) -> Bytes {
    let mut bytes = body.to_vec();
    bytes[0] = tag;
    Bytes::from(bytes)
}

async fn refused(envelope: CompositeEnvelope, body: Bytes, media: &str) {
    let hits = Hits::default();
    let mut req = cose_request(Method::POST, "/widgets", body);
    req.headers_mut()
        .insert(http::header::CONTENT_TYPE, media.parse().expect("value"));
    let answer = send(&router(envelope, &hits), req).await;
    assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
    assert_eq!(answer.content_type(), "application/cbor", "D4: unsigned");
    assert_eq!(error_code(&answer.body), "UNAUTHORIZED");
    assert_eq!(hits.get(), 0, "the router never ran");
}

#[tokio::test]
async fn an_unknown_tag_is_a_401() {
    let sign1 = seal(&sign1_client(), &call(), PAYLOAD).await;
    // 19 and 16 are the neighbours; 0xc0 is a tag-0 date; 0xd8 0x12 is
    // tag 18 spelled in two bytes; 0x84 is an untagged array.
    for tag in [0xd3, 0xd0, 0xc0, 0xd8, 0x84, 0x00, 0xff] {
        refused(composite(), retagged(&sign1, tag), SIGN1).await;
    }
    refused(composite(), Bytes::new(), SIGN1).await;
}

#[tokio::test]
async fn a_mac0_message_relabelled_sign1_or_back_is_a_401() {
    let sign1 = seal(&sign1_client(), &call(), PAYLOAD).await;
    let mac0 = seal(&mac0_client(), &call(), PAYLOAD).await;
    refused(composite(), retagged(&sign1, 0xd1), SIGN1).await;
    refused(composite(), retagged(&mac0, 0xd2), MAC0).await;
}

#[tokio::test]
async fn a_message_is_never_tried_against_the_other_envelope() {
    // Every key is known to both inner envelopes, so a fallback to "the
    // other one" would succeed. It must not even be attempted: a Mac0
    // message with a Sign1 tag fails in the Sign1 envelope, and the reverse.
    let sign1 = seal(&sign1_client(), &call(), PAYLOAD).await;
    let mac0 = seal(&mac0_client(), &call(), PAYLOAD).await;
    refused(crossed_composite(), retagged(&sign1, 0xd1), SIGN1).await;
    refused(crossed_composite(), retagged(&mac0, 0xd2), MAC0).await;
}

#[tokio::test]
async fn a_message_from_an_unknown_key_is_a_401_in_either_mode() {
    use cratestack_cose::StaticVerifierResolver;
    // The Mac0 envelope knows no clients; the Sign1 key it does not hold
    // elsewhere is not consulted either.
    let nobody = || {
        CompositeEnvelope::new(
            sign1_server(),
            mac0_server_with(StaticVerifierResolver::new()),
        )
        .expect("composite")
    };
    refused(nobody(), seal(&mac0_client(), &call(), PAYLOAD).await, MAC0).await;
    // The reverse: the Sign1 envelope knows no clients but the Mac0 one
    // knows the Sign1 client's key.
    let sign1 = cratestack_cose::CoseEnvelope::server(
        CoseMode::Sign1,
        std::sync::Arc::new(server_signer()),
        std::sync::Arc::new(StaticVerifierResolver::new()),
        std::sync::Arc::new(cratestack_core::InMemoryNonceStore::new()),
    )
    .build()
    .expect("sign1");
    let mac0 =
        mac0_server_with(StaticVerifierResolver::new().with_key(client_signer().verify_key()));
    let only_mac0_knows = CompositeEnvelope::new(sign1, mac0).expect("composite");
    refused(
        only_mac0_knows,
        seal(&sign1_client(), &call(), PAYLOAD).await,
        SIGN1,
    )
    .await;
}

#[tokio::test]
async fn a_replay_is_a_401_in_either_mode() {
    for (client, media) in [(sign1_client(), SIGN1), (mac0_client(), MAC0)] {
        let hits = Hits::default();
        let router = router(composite(), &hits);
        let sealed = seal(&client, &call(), PAYLOAD).await;
        let once = send(
            &router,
            cose_request(Method::POST, "/widgets", sealed.clone()),
        )
        .await;
        assert_eq!(once.status, StatusCode::OK, "{media}");
        let twice = send(&router, cose_request(Method::POST, "/widgets", sealed)).await;
        assert_eq!(twice.status, StatusCode::UNAUTHORIZED, "{media}");
        assert_eq!(twice.content_type(), "application/cbor", "unsigned");
        assert_eq!(hits.get(), 1);
    }
}

#[tokio::test]
async fn a_tampered_message_is_a_401_in_either_mode() {
    for client in [sign1_client(), mac0_client()] {
        let mut sealed = seal(&client, &call(), PAYLOAD).await.to_vec();
        let last = sealed.len() - 1;
        sealed[last] ^= 1;
        refused(composite(), Bytes::from(sealed), SIGN1).await;
    }
}

#[test]
fn the_slots_must_hold_the_right_server_envelopes() {
    let swapped = CompositeEnvelope::new(mac0_server(), sign1_server());
    assert!(matches!(swapped, Err(CratestackError::Validation(_))));
    let twice = CompositeEnvelope::new(sign1_server(), sign1_server());
    assert!(matches!(twice, Err(CratestackError::Validation(_))));
    let client = CompositeEnvelope::new(sign1_client(), mac0_server());
    assert!(matches!(client, Err(CratestackError::Validation(_))));
    let client = CompositeEnvelope::new(sign1_server(), mac0_client());
    assert!(matches!(client, Err(CratestackError::Validation(_))));
}

#[tokio::test]
async fn a_response_with_no_request_form_is_not_guessed() {
    let call = call();
    let bind = call.binding(Some(cratestack_core::ResponseBinding {
        request: cratestack_core::request_digest(b"x"),
        status: 200,
    }));
    let envelope = composite();
    let unsigned = ServerEnvelope::seal_response(&envelope, PAYLOAD, &bind, &SealContext::empty())
        .await
        .expect_err("no form, no guess");
    assert!(matches!(unsigned, CratestackError::Internal(_)));
    let foreign = ServerEnvelope::seal_response(&envelope, PAYLOAD, &bind, &SealContext::new(7u8))
        .await
        .expect_err("a foreign context");
    assert!(matches!(foreign, CratestackError::Internal(_)));

    let chosen = composite().unsigned_reply(CoseMode::Mac0);
    let sealed = ServerEnvelope::seal_response(&chosen, PAYLOAD, &bind, &SealContext::empty())
        .await
        .expect("the configured mode");
    assert_eq!(sealed.media_type(), MAC0);
}

#[tokio::test]
async fn the_seal_context_a_request_carries_is_its_own_form() {
    // A request opened as Mac0 is sealed as Mac0 whatever else is configured.
    let envelope = composite().unsigned_reply(CoseMode::Sign1);
    let call = call();
    let sealed = seal(&mac0_client(), &call, PAYLOAD).await;
    let opened: OpenedRequest =
        ServerEnvelope::open_request(&envelope, sealed, &call.binding(None))
            .await
            .expect("opens");
    let signer: &VerifiedSigner = opened.signer();
    assert_eq!(signer.alg(), 5);
    let bind = call.binding(Some(cratestack_core::ResponseBinding {
        request: cratestack_core::request_digest(b"x"),
        status: 200,
    }));
    let reply = ServerEnvelope::seal_response(&envelope, PAYLOAD, &bind, opened.seal_context())
        .await
        .expect("seals");
    assert_eq!(reply.media_type(), MAC0);
}
