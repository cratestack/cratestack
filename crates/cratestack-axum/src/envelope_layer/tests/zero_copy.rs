//! The layer seals the handler's payload without copying it, and says how
//! long the sealed body is (cratestack#1076).

use axum::Router;
use axum::body::Body;
use axum::extract::Request;
use axum::response::Response;
use axum::routing::post;
use bytes::Bytes;
use cratestack_cose::request_digest;
use http::{Method, StatusCode, header};
use http_body_util::BodyExt;
use tower::ServiceExt;

use super::fixtures::REST_ROUTES;
use super::support::*;
use crate::envelope_layer::{EnvelopeLayer, EnvelopeMode};

fn router(payload: Bytes) -> Router {
    let layer = EnvelopeLayer::builder(server_envelope(), AUDIENCE, CONTRACTS)
        .policy(EnvelopeMode::Required)
        .rest("", &REST_ROUTES)
        .build()
        .expect("layer");
    Router::new()
        .route(
            "/widgets",
            post(move |_: Request| {
                let payload = payload.clone();
                async move {
                    let mut response = Response::new(Body::from(payload));
                    response.headers_mut().insert(
                        header::CONTENT_TYPE,
                        header::HeaderValue::from_static("application/cbor"),
                    );
                    response
                }
            }),
        )
        .layer(layer)
}

#[tokio::test]
async fn the_payload_is_sent_as_the_middle_chunk_and_content_length_is_exact() {
    for len in [0usize, 1, 24, 256, 70_000, 400_000] {
        let payload = Bytes::from((0..len).map(|i| (i % 251) as u8).collect::<Vec<u8>>());
        let call = Call::new(Method::POST, "/widgets", &[]);
        let sealed_request = call.seal(PAYLOAD).await;
        let response = router(payload.clone())
            .oneshot(cose_request(
                Method::POST,
                "/widgets",
                sealed_request.clone(),
            ))
            .await
            .expect("infallible");
        assert_eq!(response.status(), StatusCode::OK, "{len}");
        let length: usize = response.headers()[header::CONTENT_LENGTH]
            .to_str()
            .expect("ascii")
            .parse()
            .expect("number");
        let status = response.status();
        let mut body = response.into_body();
        let mut chunks = Vec::new();
        while let Some(frame) = body.frame().await {
            chunks.push(frame.expect("frame").into_data().expect("data"));
        }
        let total: usize = chunks.iter().map(Bytes::len).sum();
        assert_eq!(total, length, "Content-Length is the sealed length ({len})");
        if len == 0 {
            assert_eq!(chunks.len(), 2, "head and tail only");
        } else {
            assert_eq!(chunks.len(), 3, "head, payload, tail ({len})");
            assert_eq!(
                chunks[1].as_ptr(),
                payload.as_ptr(),
                "the payload was copied ({len})"
            );
        }
        let joined: Vec<u8> = chunks.concat();
        let opened = call
            .open(request_digest(&sealed_request), status, Bytes::from(joined))
            .await
            .expect("the response verifies");
        assert_eq!(opened, payload, "{len}");
    }
}
