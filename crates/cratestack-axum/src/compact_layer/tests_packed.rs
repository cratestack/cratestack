//! Packed bodies at the layer, over a hand-written shape.

use axum::Router;
use axum::body::{Body, Bytes, to_bytes};
use axum::http::{HeaderMap, Request, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use cratestack_codec_cbor::CborCodec;
use cratestack_codec_cbor::packed::{
    Limits, MEDIA_TYPE, Shape, header_value, pack_request, unpack_answer,
};
use cratestack_core::CratestackCodec;
use cratestack_core::compact::KeyTables;
use serde_json::{Value, json};
use tower::ServiceExt;

use super::CompactLayer;

const ECHO: &str = r#"{"key":"procedure.echo","kind":"unary","request":["struct",0],"response":["struct",0],"selectable":false,"structs":[[[["count","Int"],["name","String"]],[]]]}"#;
const OTHER: &str = r#"{"key":"procedure.other","kind":"unary","request":["struct",0],"response":"Boolean","selectable":false,"structs":[[[["count","Int"]],[]]]}"#;

/// Answers the named CBOR it reads, in the one type packed can be made of.
async fn echo(headers: HeaderMap, body: Bytes) -> Response {
    let types = (&headers[header::CONTENT_TYPE], &headers[header::ACCEPT]);
    let types = (types.0.to_str().unwrap(), types.1.to_str().unwrap());
    let named: Value = CborCodec.decode(&body).unwrap();
    if named["count"] == 13 {
        return (StatusCode::NOT_FOUND, "no").into_response();
    }
    let accept = [("x-saw", format!("{} {}", types.0, types.1))];
    let kind = [(header::CONTENT_TYPE, "application/cbor")];
    (accept, kind, CborCodec.encode(&named).unwrap()).into_response()
}

fn app(packed: bool) -> Router {
    let mut layer = CompactLayer::new(KeyTables::default(), 64);
    if packed {
        layer = layer.with_packed(&[ECHO, OTHER].join("\n")).unwrap();
    }
    Router::new()
        .route("/api/rpc/procedure.echo", post(echo))
        .layer(layer)
}

fn shape(text: &str) -> Shape {
    Shape::from_canonical(text).unwrap()
}

fn body(value: &Value) -> Vec<u8> {
    let named = CborCodec.encode(value).unwrap();
    pack_request(&shape(ECHO), &named, &Limits::default()).unwrap()
}

/// Content type, accept, contract header, body.
async fn call(app: Router, kind: &str, accept: &str, contract: &str, body: Vec<u8>) -> Response {
    let mut request = Request::post("/api/rpc/procedure.echo")
        .header(header::CONTENT_TYPE, kind)
        .header(header::ACCEPT, accept);
    if !contract.is_empty() {
        request = request.header("cratestack-contract", contract);
    }
    let request = request.body(Body::from(body)).unwrap();
    app.oneshot(request).await.unwrap()
}

fn contract(text: &str) -> String {
    header_value(shape(text).prefix())
}

async fn code(response: Response) -> (u16, String) {
    let status = response.status().as_u16();
    let bytes = to_bytes(response.into_body(), 4096).await.unwrap();
    let error: Value = CborCodec.decode(&bytes).unwrap();
    (status, error["code"].as_str().unwrap().to_owned())
}

#[tokio::test]
async fn a_packed_call_reaches_the_handler_named_and_is_answered_packed() {
    let ask = json!({"count": 5, "name": "Ada"});
    let accept = format!("{MEDIA_TYPE}, application/cbor");
    let answer = call(app(true), MEDIA_TYPE, &accept, &contract(ECHO), body(&ask)).await;
    assert_eq!(answer.status(), StatusCode::OK);
    let headers = answer.headers();
    assert_eq!(headers["x-saw"], "application/cbor application/cbor");
    assert_eq!(headers[header::CONTENT_TYPE], MEDIA_TYPE);
    assert_eq!(headers["cratestack-contract"], contract(ECHO));
    assert_eq!(headers[header::VARY], "Accept, Cratestack-Contract");
    let bytes = to_bytes(answer.into_body(), 4096).await.unwrap();
    assert_eq!(bytes.as_ref(), [0x0a, 0x03, b'A', b'd', b'a']);
    let named = unpack_answer(&shape(ECHO), &bytes, &Limits::default()).unwrap();
    assert_eq!(CborCodec.decode::<Value>(&named).unwrap(), ask);
}

#[tokio::test]
async fn each_unreadable_request_has_its_refusal() {
    let good = body(&json!({"count": 5, "name": "Ada"}));
    let accept = format!("{MEDIA_TYPE}, application/cbor");
    let echo = contract(ECHO);
    let other = contract(OTHER);
    let long = body(&json!({"count": 5, "name": "x".repeat(80)}));
    let cases = [
        (
            false,
            echo.as_str(),
            good.clone(),
            415,
            "payload_type_unsupported",
        ),
        (true, "", good.clone(), 400, "invalid_argument"),
        (true, "short", good.clone(), 400, "invalid_argument"),
        (
            true,
            "AAAAAAAAAAA",
            good.clone(),
            426,
            "contract_unsupported",
        ),
        (true, &other, good.clone(), 426, "contract_unsupported"),
        (true, &echo, good[..3].to_vec(), 400, "invalid_argument"),
        (true, &echo, long, 413, "invalid_argument"),
    ];
    for (packed, contract, body, status, name) in cases {
        let answer = call(app(packed), MEDIA_TYPE, &accept, contract, body).await;
        assert!(crate::idempotency::tag_of(&answer).is_some(), "{status}");
        assert_eq!(code(answer).await, (status, name.to_owned()), "{contract}");
    }
}

/// A newer client asks before it sends packed: an older server answers named.
#[tokio::test]
async fn an_unknown_shape_or_a_service_without_packed_falls_back_to_the_other_type() {
    let named = CborCodec
        .encode(&json!({"count": 5, "name": "Ada"}))
        .unwrap();
    let accept = format!("{MEDIA_TYPE}, application/cbor");
    for (packed, contract) in [(true, "AAAAAAAAAAA"), (false, "AAAAAAAAAAA"), (true, "")] {
        let answer = call(
            app(packed),
            "application/cbor",
            &accept,
            contract,
            named.clone(),
        )
        .await;
        assert_eq!(answer.headers()[header::CONTENT_TYPE], "application/cbor");
    }
    // Nothing else is accepted: refused, and nothing ran.
    let kind = "application/cbor";
    let answer = call(app(true), kind, MEDIA_TYPE, "AAAAAAAAAAA", named.clone()).await;
    assert_eq!(answer.status(), StatusCode::UPGRADE_REQUIRED);
    let answer = call(app(false), kind, MEDIA_TYPE, "AAAAAAAAAAA", named).await;
    assert_eq!(answer.status(), StatusCode::NOT_ACCEPTABLE);
}

#[tokio::test]
async fn an_error_answer_is_never_packed() {
    let ask = body(&json!({"count": 13, "name": "x"}));
    let answer = call(app(true), MEDIA_TYPE, MEDIA_TYPE, &contract(ECHO), ask).await;
    assert_eq!(answer.status(), StatusCode::NOT_FOUND);
    assert_ne!(answer.headers()[header::CONTENT_TYPE], MEDIA_TYPE);
}
