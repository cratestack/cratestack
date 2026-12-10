//! `transport rpc cbor_only` (cratestack#1380), through the real generated
//! `rpc_router()`: the only subscription binding is `application/cbor-seq`,
//! and every refusal of the RPC layer is CBOR, whatever the caller asks for:
//! codec, envelope-shaped, auth and rate-limit refusals, the subscribe route's
//! own included. A control schema without the option is
//! `subscription_cbor_seq_rpc.rs` (SSE, JSON refusals).

use std::sync::Arc;

use cratestack::axum::body::{Body, to_bytes};
use cratestack::axum::http::{Request, Response, StatusCode, header};
use cratestack::cbor_only::CborOnlyLayer;
use cratestack::rpc::RpcErrorBody;
use cratestack::{
    CratestackContext, CratestackError, RateLimitConfig, SubscriptionStream, include_server_schema,
};
use cratestack_codec_cbor::CborCodec;
use cratestack_codec_json::JsonCodec;
use cratestack_core::CratestackCodec;
use tower::{Layer, ServiceExt};

include_server_schema!("tests/fixtures/cbor_only_rpc.cstack", db = None);

#[allow(dead_code)]
mod cbor_seq_support;

use cbor_seq_support::Caller;
use cratestack_schema::procedures::{ping, readings};

#[derive(Clone)]
struct Procedures;

impl cratestack_schema::procedures::ProcedureRegistry for Procedures {
    async fn ping(
        &self,
        _db: &cratestack_schema::Cratestack,
        _ctx: &CratestackContext,
        args: ping::Args,
        _authorized: ping::Authorized,
    ) -> Result<ping::Output, CratestackError> {
        Ok(cratestack_schema::PingReply {
            nonce: args.args.nonce,
        })
    }

    async fn readings(
        &self,
        _db: &cratestack_schema::Cratestack,
        _ctx: &CratestackContext,
        args: readings::Args,
        _authorized: readings::Authorized,
    ) -> Result<SubscriptionStream<readings::Output>, CratestackError> {
        let items: Vec<_> = (1..=args.args.count)
            .map(|n| Ok(cratestack_schema::Reading { n }))
            .collect();
        Ok(Box::pin(cratestack::futures::stream::iter(items)))
    }
}

/// The router with the codec set that would otherwise answer JSON too.
fn router() -> cratestack::axum::Router {
    cratestack_schema::axum::rpc_router(
        cratestack_schema::Cratestack::builder().build(),
        Procedures,
        (),
        cratestack::CodecSet::new(CborCodec, JsonCodec),
        Caller,
        cratestack::DEFAULT_BODY_LIMIT_BYTES,
    )
}

async fn cbor_error(response: Response<Body>, status: StatusCode) -> RpcErrorBody {
    assert_eq!(response.status(), status);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "application/cbor",
        "a refusal in {:?}",
        response.headers()
    );
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    CborCodec.decode(&bytes).expect("a CBOR RpcErrorBody")
}

fn ping_body() -> Vec<u8> {
    CborCodec
        .encode(&ping::Args {
            args: cratestack_schema::PingArgs { nonce: "n".into() },
        })
        .unwrap()
}

fn unary(content_type: &str, accept: &str, caller: bool) -> Request<Body> {
    let mut request = Request::post("/rpc/procedure.ping")
        .header(header::CONTENT_TYPE, content_type)
        .header(header::ACCEPT, accept);
    if caller {
        request = request.header("x-caller", "1");
    }
    request.body(Body::from(ping_body())).unwrap()
}

fn subscribe(method: &str, accept: &str, caller: bool) -> Request<Body> {
    let mut request = Request::builder()
        .method(method)
        .uri("/rpc/subscribe/procedure.readings?args=%7B%22count%22%3A2%7D")
        .header(header::ACCEPT, accept)
        .header(header::CONTENT_TYPE, "application/cbor");
    if caller {
        request = request.header("x-caller", "1");
    }
    request.body(Body::empty()).unwrap()
}

#[tokio::test]
async fn the_cbor_sequence_binding_still_serves() {
    let response = router()
        .oneshot(subscribe("GET", "application/cbor-seq", true))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "application/cbor-seq"
    );
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body = cbor_seq_support::read(&bytes);
    assert_eq!(body.frames.len(), 4, "ready, two readings, end");
}

#[tokio::test]
async fn a_cbor_call_still_works_with_json_on_the_codec_set() {
    let response = router()
        .oneshot(unary("application/cbor", "application/cbor", true))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "application/cbor");
}

#[tokio::test]
async fn sse_is_not_a_binding_and_its_refusal_is_cbor() {
    for accept in ["text/event-stream", "application/json"] {
        for method in ["GET", "POST"] {
            let response = router()
                .oneshot(subscribe(method, accept, true))
                .await
                .unwrap();
            let status = StatusCode::NOT_ACCEPTABLE;
            // A JSON `Accept` never reaches the route: the guard refuses it.
            cbor_error(response, status).await;
        }
    }
}

#[tokio::test]
async fn a_subscribe_refusal_is_cbor_for_auth_and_for_an_unknown_op() {
    let anonymous = router()
        .oneshot(subscribe("GET", "application/cbor-seq", false))
        .await
        .unwrap();
    let body = cbor_error(anonymous, StatusCode::FORBIDDEN).await;
    assert_eq!(body.code, "permission_denied");

    let unknown = Request::get("/rpc/subscribe/procedure.nope")
        .header(header::ACCEPT, "application/cbor-seq")
        .body(Body::empty())
        .unwrap();
    let response = router().oneshot(unknown).await.unwrap();
    assert_eq!(
        cbor_error(response, StatusCode::NOT_FOUND).await.code,
        "not_found"
    );
}

#[tokio::test]
async fn a_json_body_to_a_subscribe_post_is_a_cbor_415() {
    let mut request = subscribe("POST", "application/cbor-seq", true);
    request
        .headers_mut()
        .insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
    let response = router().oneshot(request).await.unwrap();
    cbor_error(response, StatusCode::UNSUPPORTED_MEDIA_TYPE).await;
}

#[tokio::test]
async fn codec_refusals_are_cbor() {
    let json_body = router()
        .oneshot(unary("application/json", "application/cbor", true))
        .await
        .unwrap();
    cbor_error(json_body, StatusCode::UNSUPPORTED_MEDIA_TYPE).await;

    let json_accept = router()
        .oneshot(unary("application/cbor", "application/json", true))
        .await
        .unwrap();
    cbor_error(json_accept, StatusCode::NOT_ACCEPTABLE).await;
}

#[tokio::test]
async fn an_auth_refusal_is_cbor_whatever_the_accept() {
    let response = router()
        .oneshot(unary(
            "application/cbor",
            "application/json, application/cbor",
            false,
        ))
        .await
        .unwrap();
    let body = cbor_error(response, StatusCode::FORBIDDEN).await;
    assert_eq!(body.code, "permission_denied");
}

/// A rate limiter wrapped around the router by the service, the guard
/// outside it: the throttle is CBOR for a caller that asks for JSON first.
#[tokio::test]
async fn a_rate_limit_refusal_is_cbor_under_the_outer_guard() {
    let limiter = cratestack::ratelimit::RateLimitLayer::new(
        Arc::new(cratestack::ratelimit::InMemoryRateLimitStore::new()),
        RateLimitConfig::new(1, 0.001),
    );
    let app = CborOnlyLayer::new().layer(limiter.layer(router()));
    let call = || {
        let mut request = unary(
            "application/cbor",
            "application/json, application/cbor",
            true,
        );
        // The limiter keys on a verifiable identity.
        request
            .headers_mut()
            .insert(header::AUTHORIZATION, "Bearer t".parse().unwrap());
        request
    };
    let first = app.clone().oneshot(call()).await.unwrap();
    assert_eq!(first.status(), StatusCode::OK);
    let throttled = app.oneshot(call()).await.unwrap();
    let body = cbor_error(throttled, StatusCode::TOO_MANY_REQUESTS).await;
    assert_eq!(body.code, "resource_exhausted");
}
