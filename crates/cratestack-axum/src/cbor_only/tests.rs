//! The guard on its own, and in front of the rate-limit layer.

use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::Request;
use axum::routing::post;
use cratestack_codec_cbor::CborCodec;
use cratestack_core::rpc::RpcErrorBody;
use cratestack_core::{CratestackCodec, RateLimitConfig};
use http::{StatusCode, header};
use tower::ServiceExt;

use super::CborOnlyLayer;
use crate::ratelimit::{InMemoryRateLimitStore, RateLimitLayer};

/// Echoes the `Accept` it was handed, so a rewrite is observable.
async fn echo(req: Request) -> String {
    req.headers()
        .get(header::ACCEPT)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("<absent>")
        .to_owned()
}

fn app() -> Router {
    Router::new()
        .route("/rpc/{op}", post(echo))
        .layer(CborOnlyLayer::new())
}

fn call(content_type: &str, accept: Option<&str>, uri: &str) -> Request {
    let mut request = Request::post(uri).header(header::CONTENT_TYPE, content_type);
    if let Some(accept) = accept {
        request = request.header(header::ACCEPT, accept);
    }
    request
        .header(header::AUTHORIZATION, "Bearer t")
        .body(Body::empty())
        .unwrap()
}

async fn cbor_refusal(response: axum::response::Response, status: StatusCode) -> RpcErrorBody {
    assert_eq!(response.status(), status);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "application/cbor");
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    CborCodec.decode(&body).expect("a CBOR RpcErrorBody")
}

#[tokio::test]
async fn a_json_body_is_a_cbor_415() {
    for content_type in [
        "application/json",
        "Application/JSON; charset=utf-8",
        "application/problem+json",
    ] {
        let response = app()
            .oneshot(call(content_type, None, "/rpc/model.W.list"))
            .await
            .unwrap();
        let body = cbor_refusal(response, StatusCode::UNSUPPORTED_MEDIA_TYPE).await;
        assert_eq!(body.code, "invalid_argument", "{content_type}");
    }
}

#[tokio::test]
async fn an_accept_naming_only_json_is_a_cbor_406() {
    for accept in ["application/json", "application/json;q=0.9, text/json"] {
        let response = app()
            .oneshot(call("application/cbor", Some(accept), "/rpc/model.W.list"))
            .await
            .unwrap();
        cbor_refusal(response, StatusCode::NOT_ACCEPTABLE).await;
    }
}

#[tokio::test]
async fn json_is_removed_from_an_accept_that_names_more() {
    let response = app()
        .oneshot(call(
            "application/cbor",
            Some("application/json, application/cbor;q=0.5"),
            "/rpc/model.W.list",
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(&body[..], b"application/cbor;q=0.5");
}

#[tokio::test]
async fn cbor_requests_pass_untouched() {
    for accept in [None, Some("application/cbor"), Some("*/*")] {
        let response = app()
            .oneshot(call("application/cbor", accept, "/rpc/model.W.list"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(&body[..], accept.unwrap_or("<absent>").as_bytes());
    }
}

#[tokio::test]
async fn a_json_websocket_codec_is_refused_before_the_upgrade() {
    let response = app()
        .oneshot(call("application/cbor", None, "/rpc/ws?codec=json"))
        .await
        .unwrap();
    cbor_refusal(response, StatusCode::NOT_ACCEPTABLE).await;

    let json_only = Request::post("/rpc/ws")
        .header("sec-websocket-protocol", "cratestack.rpc.v1+json")
        .body(Body::empty())
        .unwrap();
    let response = app().oneshot(json_only).await.unwrap();
    cbor_refusal(response, StatusCode::NOT_ACCEPTABLE).await;
}

/// The rate limiter answers in whatever `Accept` names: behind the guard a
/// JSON `Accept` can no longer reach it, and a throttle is CBOR.
#[tokio::test]
async fn a_throttle_is_cbor_whatever_the_accept() {
    let limiter = RateLimitLayer::new(
        Arc::new(InMemoryRateLimitStore::new()),
        RateLimitConfig::new(1, 0.001),
    );
    let app = Router::new()
        .route("/rpc/{op}", post(echo))
        .layer(limiter)
        .layer(CborOnlyLayer::new());
    let send = |accept: &'static str| {
        let app = app.clone();
        async move {
            app.oneshot(call("application/cbor", Some(accept), "/rpc/model.W.list"))
                .await
                .unwrap()
        }
    };
    assert_eq!(
        send("application/json, application/cbor").await.status(),
        StatusCode::OK
    );
    let throttled = send("application/json, application/cbor").await;
    let body = cbor_refusal(throttled, StatusCode::TOO_MANY_REQUESTS).await;
    assert_eq!(body.code, "resource_exhausted");
}
