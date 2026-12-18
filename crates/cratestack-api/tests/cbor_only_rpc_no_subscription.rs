//! `transport rpc cbor_only` on a schema with no subscription op
//! (cratestack#1380): the router mounts no `/rpc/subscribe/{op}` route at all,
//! so there is no JSON `not_found` to answer (the control, a schema without
//! the option, answers one: `subscription_procedure_no_database.rs` and kin).

use cratestack::axum::body::Body;
use cratestack::axum::http::{Request, StatusCode, header};
use cratestack::{CratestackContext, CratestackError, include_server_schema};
use cratestack_codec_cbor::CborCodec;
use tower::ServiceExt;

include_server_schema!(
    "tests/fixtures/cbor_only_rpc_no_subscription.cstack",
    db = None
);

#[allow(dead_code)]
mod cbor_seq_support;

use cbor_seq_support::Caller;
use cratestack_schema::procedures::ping;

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
}

#[tokio::test]
async fn no_subscribe_route_is_mounted() {
    let router = cratestack_schema::axum::rpc_router(
        cratestack_schema::Cratestack::builder().build(),
        Procedures,
        (),
        CborCodec,
        Caller,
        cratestack::DEFAULT_BODY_LIMIT_BYTES,
    );
    for method in ["GET", "POST"] {
        for accept in ["text/event-stream", "application/cbor-seq"] {
            let request = Request::builder()
                .method(method)
                .uri("/rpc/subscribe/procedure.anything")
                .header(header::ACCEPT, accept)
                .header("x-caller", "1")
                .body(Body::empty())
                .unwrap();
            let response = router.clone().oneshot(request).await.unwrap();
            assert!(
                matches!(
                    response.status(),
                    StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED
                ),
                "{method} {accept}: {}",
                response.status()
            );
            assert!(
                !response
                    .headers()
                    .get(header::CONTENT_TYPE)
                    .is_some_and(|value| value.to_str().unwrap_or("").contains("json")),
                "no JSON body from the unmounted route"
            );
        }
    }
    // The unary route is unaffected.
    let call = Request::post("/rpc/procedure.ping")
        .header(header::CONTENT_TYPE, "application/cbor")
        .header("x-caller", "1")
        .body(Body::from(
            cratestack_core::CratestackCodec::encode(
                &CborCodec,
                &ping::Args {
                    args: cratestack_schema::PingArgs { nonce: "n".into() },
                },
            )
            .unwrap(),
        ))
        .unwrap();
    assert_eq!(router.oneshot(call).await.unwrap().status(), StatusCode::OK);
}
