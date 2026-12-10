//! cratestack#1000: `POST /rpc/batch` accepts an `application/cbor-seq`
//! request body (ADR 0005, "the cbor-seq batch upload") through the
//! generated router: frames dispatched as they arrive, the item and byte
//! limits on the streamed form, malformed / truncated / trailing-garbage
//! bodies, and the JSON and CBOR-array forms unchanged. Needs no database.

use std::convert::Infallible;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use cratestack::axum::Router;
use cratestack::axum::body::{Body, Bytes, to_bytes};
use cratestack::axum::http::{Request, StatusCode, header};
use cratestack::rpc::{RpcErrorBody, RpcFrameValue, RpcRequest, RpcResponseFrame};
use cratestack::serde_json::{self, json};
use cratestack::{AuthProvider, RequestContext, include_server_schema};
use cratestack::{BATCH_MAX_ITEMS, CodecSet, CratestackCodec, CratestackContext, CratestackError};
use cratestack_codec_cbor::{CborCodec, CborSeqChunkDecoder};
use cratestack_codec_json::JsonCodec;
use tower::util::ServiceExt;

include_server_schema!("tests/fixtures/rpc_batch_cbor_seq.cstack", db = None);

const SEQ: &str = "application/cbor-seq";
const ERROR_TAG: [u8; 3] = [0xd9, 0xbf, 0x04];

#[derive(Clone, Default)]
struct Procedures;

impl cratestack_schema::procedures::ProcedureRegistry for Procedures {
    fn ping(
        &self,
        _db: &cratestack_schema::Cratestack,
        _ctx: &CratestackContext,
        args: cratestack_schema::procedures::ping::Args,
        _authorized: cratestack_schema::procedures::ping::Authorized,
    ) -> impl core::future::Future<
        Output = Result<cratestack_schema::procedures::ping::Output, CratestackError>,
    > + Send {
        async move { Ok(args.args) }
    }
}

/// Counts `authenticate` calls and the body each one saw; refuses a request
/// carrying `x-deny`.
#[derive(Clone, Default)]
struct CountingAuth {
    calls: Arc<AtomicUsize>,
    body_lens: Arc<std::sync::Mutex<Vec<usize>>>,
}

impl AuthProvider for CountingAuth {
    type Error = CratestackError;

    fn authenticate(
        &self,
        request: &RequestContext<'_>,
    ) -> impl core::future::Future<Output = Result<CratestackContext, Self::Error>> + Send {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.body_lens.lock().unwrap().push(request.body.len());
        let denied = request.headers.contains_key("x-deny");
        core::future::ready(if denied {
            Err(CratestackError::Unauthorized("denied".to_owned()))
        } else {
            Ok(CratestackContext::authenticated([(
                "id".to_owned(),
                cratestack::Value::Int(1),
            )]))
        })
    }
}

fn router_with(auth: CountingAuth, limit: usize) -> Router {
    cratestack_schema::axum::rpc_router(
        cratestack_schema::Cratestack::builder().build(),
        Procedures,
        (),
        CodecSet::new(CborCodec, JsonCodec),
        auth,
        limit,
    )
}

fn router() -> Router {
    router_with(
        CountingAuth::default(),
        cratestack::DEFAULT_BODY_LIMIT_BYTES,
    )
}

fn ping(id: u64, message: &str) -> Vec<u8> {
    frame(
        id,
        "procedure.ping",
        json!({ "args": { "message": message } }),
    )
}

fn frame(id: u64, op: &str, input: serde_json::Value) -> Vec<u8> {
    let request = RpcRequest {
        id,
        op: op.to_owned(),
        input: RpcFrameValue::from(input),
        idem: None,
    };
    CborCodec.encode(&request).expect("encode frame")
}

fn pings(count: usize) -> Vec<u8> {
    (0..count as u64)
        .flat_map(|id| ping(id, &format!("m{id}")))
        .collect()
}

fn chunks(bytes: &[u8], size: usize) -> Body {
    let parts: Vec<Result<Bytes, Infallible>> = bytes
        .chunks(size)
        .map(|chunk| Ok(Bytes::copy_from_slice(chunk)))
        .collect();
    Body::from_stream(futures_util::stream::iter(parts))
}

async fn send(router: &Router, content_type: &str, body: Body) -> (StatusCode, String, Vec<u8>) {
    let request = Request::post("/rpc/batch")
        .header(header::CONTENT_TYPE, content_type)
        .body(body)
        .expect("request");
    let response = router.clone().oneshot(request).await.expect("dispatch");
    let status = response.status();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .map(|v| v.to_str().unwrap().to_owned())
        .unwrap_or_default();
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    (status, content_type, bytes.to_vec())
}

/// A cbor-seq answer: the frames, then the terminal error item if any.
fn read_seq(bytes: &[u8]) -> (Vec<RpcResponseFrame>, Option<RpcErrorBody>) {
    let items = CborSeqChunkDecoder::new()
        .feed_chunk(bytes)
        .expect("cbor-seq");
    let mut frames = Vec::new();
    let mut error = None;
    for (index, item) in items.iter().enumerate() {
        if item.starts_with(&ERROR_TAG) {
            assert_eq!(index, items.len() - 1, "the error item is the last");
            error = Some(CborCodec.decode(&item[3..]).expect("RpcErrorBody"));
        } else {
            frames.push(CborCodec.decode(item).expect("RpcResponseFrame"));
        }
    }
    (frames, error)
}

fn output(frame: &RpcResponseFrame) -> serde_json::Value {
    frame.output.clone().expect("an output").into()
}

#[tokio::test]
async fn a_cbor_seq_batch_is_dispatched_and_answered_as_cbor_seq() {
    let (status, content_type, bytes) = send(&router(), SEQ, chunks(&pings(3), 7)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type, SEQ);
    let (frames, error) = read_seq(&bytes);
    assert!(error.is_none());
    let ids: Vec<u64> = frames.iter().map(|f| f.id).collect();
    assert_eq!(ids, [0, 1, 2]);
    assert_eq!(output(&frames[2]), json!({ "message": "m2" }));
}

#[tokio::test]
async fn the_envelope_is_authenticated_once_against_an_empty_body() {
    let auth = CountingAuth::default();
    let router = router_with(auth.clone(), cratestack::DEFAULT_BODY_LIMIT_BYTES);
    let (_, _, bytes) = send(&router, SEQ, chunks(&pings(5), 16)).await;
    assert_eq!(read_seq(&bytes).0.len(), 5);
    assert_eq!(auth.calls.load(Ordering::SeqCst), 1, "once, not per frame");
    assert_eq!(*auth.body_lens.lock().unwrap(), [0]);
}

#[tokio::test]
async fn a_refused_envelope_dispatches_nothing_and_uses_the_plain_error_shape() {
    let request = Request::post("/rpc/batch")
        .header(header::CONTENT_TYPE, SEQ)
        .header("x-deny", "1")
        .body(Body::from(pings(2)))
        .unwrap();
    let response = router().oneshot(request).await.expect("dispatch");
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let error: RpcErrorBody = CborCodec.decode(&bytes).expect("RpcErrorBody");
    assert_eq!(error.code, "unauthenticated");
}

#[tokio::test]
async fn an_idempotency_key_header_is_refused_as_on_the_array_form() {
    let request = Request::post("/rpc/batch")
        .header(header::CONTENT_TYPE, SEQ)
        .header("idempotency-key", "k")
        .body(Body::from(pings(1)))
        .unwrap();
    let response = router().oneshot(request).await.expect("dispatch");
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_failing_frame_fails_only_itself() {
    let mut body = ping(1, "a");
    body.extend(frame(2, "procedure.nope", json!({})));
    body.extend(frame(
        3,
        "procedure.ping",
        json!({ "args": { "message": 5 } }),
    ));
    body.extend(ping(4, "d"));
    let (_, _, bytes) = send(&router(), SEQ, chunks(&body, 11)).await;
    let (frames, error) = read_seq(&bytes);
    assert!(error.is_none());
    assert_eq!(frames.len(), 4);
    assert_eq!(frames[1].error.as_ref().expect("error").code, "not_found");
    assert!(frames[2].error.is_some(), "an input that does not decode");
    assert!(frames[0].error.is_none() && frames[3].error.is_none());
}

#[tokio::test]
async fn the_item_cap_cuts_the_stream_with_a_typed_error() {
    let (status, _, bytes) = send(&router(), SEQ, chunks(&pings(BATCH_MAX_ITEMS + 1), 4096)).await;
    assert_eq!(status, StatusCode::OK);
    let (frames, error) = read_seq(&bytes);
    assert_eq!(frames.len(), BATCH_MAX_ITEMS);
    let error = error.expect("terminal error");
    assert_eq!(error.code, "invalid_argument");
    assert!(
        error.message.contains("maximum of 1000"),
        "{}",
        error.message
    );
}

#[tokio::test]
async fn the_router_body_limit_cuts_a_streamed_batch_off() {
    let one = ping(0, "m0").len();
    let router = router_with(CountingAuth::default(), one * 10 + one / 2);
    let (status, _, bytes) = send(&router, SEQ, chunks(&pings(50), one)).await;
    assert_eq!(status, StatusCode::OK);
    let (frames, error) = read_seq(&bytes);
    assert_eq!(frames.len(), 10, "frames wholly inside the limit stand");
    let error = error.expect("terminal error");
    assert!(error.message.contains("size limit"), "{}", error.message);
}

#[tokio::test]
async fn truncated_malformed_and_trailing_garbage_bodies_are_refused_in_band() {
    let mut truncated = pings(2);
    let last = ping(9, "x");
    truncated.extend(&last[..last.len() - 2]);
    let garbage = |tail: &[u8]| {
        let mut body = pings(2);
        body.extend(tail);
        body
    };
    let cases = [
        (truncated, "ends inside an item"),
        (garbage(&[0xff]), "malformed cbor-seq batch body"),
        (garbage(&[0x1c]), "malformed cbor-seq batch body"),
        (garbage(&[0x01]), "batch item 3 is not an RpcRequest"),
    ];
    for (body, expected) in cases {
        for size in [1, body.len()] {
            let (status, _, bytes) = send(&router(), SEQ, chunks(&body, size)).await;
            assert_eq!(status, StatusCode::OK, "{expected}");
            let (frames, error) = read_seq(&bytes);
            assert_eq!(frames.len(), 2, "{expected}: the frames before it stand");
            let error = error.unwrap_or_else(|| panic!("{expected}: no terminal error"));
            assert!(
                error.message.contains(expected),
                "{expected}: {}",
                error.message
            );
        }
    }
}

#[tokio::test]
async fn a_router_with_no_cbor_codec_refuses_cbor_seq_up_front() {
    let router = cratestack_schema::axum::rpc_router(
        cratestack_schema::Cratestack::builder().build(),
        Procedures,
        (),
        JsonCodec,
        CountingAuth::default(),
        cratestack::DEFAULT_BODY_LIMIT_BYTES,
    );
    let (status, _, _) = send(&router, SEQ, Body::from(pings(1))).await;
    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
}

/// The array forms are unchanged: CBOR and JSON, results as one array.
#[tokio::test]
async fn cbor_and_json_array_batches_still_work() {
    let frames = vec![
        RpcRequest {
            id: 1,
            op: "procedure.ping".to_owned(),
            input: RpcFrameValue::from(json!({ "args": { "message": "a" } })),
            idem: None,
        },
        RpcRequest {
            id: 2,
            op: "procedure.ping".to_owned(),
            input: RpcFrameValue::from(json!({ "args": { "message": "b" } })),
            idem: None,
        },
    ];
    let cbor = CborCodec.encode(&frames).unwrap();
    let (status, content_type, bytes) = send(&router(), "application/cbor", Body::from(cbor)).await;
    assert_eq!(
        (status, content_type.as_str()),
        (StatusCode::OK, "application/cbor")
    );
    let answered: Vec<RpcResponseFrame> = CborCodec.decode(&bytes).unwrap();
    assert_eq!(answered.len(), 2);
    assert_eq!(output(&answered[1]), json!({ "message": "b" }));

    let json_body = json!([
        { "id": 1, "op": "procedure.ping", "input": { "args": { "message": "a" } } },
        { "id": 2, "op": "procedure.ping", "input": { "args": { "message": "b" } } },
    ]);
    let request = Request::post("/rpc/batch")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::ACCEPT, "application/json")
        .body(Body::from(serde_json::to_vec(&json_body).unwrap()))
        .unwrap();
    let response = router().oneshot(request).await.expect("dispatch");
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let answered: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(answered[1]["output"], json!({ "message": "b" }));
}

/// The array form is still bounded by the router's limit, as the `Bytes`
/// extractor it used before the streamed form existed bounded it.
#[tokio::test]
async fn an_oversized_array_body_is_still_413() {
    let router = router_with(CountingAuth::default(), 64);
    let body = CborCodec
        .encode(&vec![
            json!({ "id": 1, "op": "x", "input": "y".repeat(200) }),
        ])
        .unwrap();
    let (status, _, _) = send(&router, "application/cbor", Body::from(body)).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
}

/// A frame is dispatched through one function in both forms, so the same
/// frames (a repeated `idem`, an unknown op, an input that does not decode)
/// get the same answers, frame by frame.
#[tokio::test]
async fn the_same_frames_get_the_same_answers_in_both_forms() {
    let request = |id: u64, op: &str, input: serde_json::Value, idem: Option<&str>| RpcRequest {
        id,
        op: op.to_owned(),
        input: RpcFrameValue::from(input),
        idem: idem.map(str::to_owned),
    };
    let ok = json!({ "args": { "message": "same" } });
    let frames = vec![
        request(1, "procedure.ping", ok.clone(), Some("key-1")),
        request(2, "procedure.ping", ok.clone(), Some("key-1")),
        request(3, "procedure.nope", json!({}), None),
        request(
            4,
            "procedure.ping",
            json!({ "args": { "message": 1 } }),
            None,
        ),
    ];
    let (_, _, array) = send(
        &router(),
        "application/cbor",
        Body::from(CborCodec.encode(&frames).unwrap()),
    )
    .await;
    let array: Vec<RpcResponseFrame> = CborCodec.decode(&array).unwrap();
    let seq_body: Vec<u8> = frames
        .iter()
        .flat_map(|f| CborCodec.encode(f).unwrap())
        .collect();
    let (_, _, seq) = send(&router(), SEQ, Body::from(seq_body)).await;
    let (seq, error) = read_seq(&seq);
    assert!(error.is_none());
    let as_json = |frames: &[RpcResponseFrame]| {
        serde_json::to_value(
            frames
                .iter()
                .map(|f| {
                    (
                        f.id,
                        f.output.clone().map(Into::into),
                        f.error.as_ref().map(|e| e.code.clone()),
                    )
                })
                .collect::<Vec<(u64, Option<serde_json::Value>, Option<String>)>>(),
        )
        .unwrap()
    };
    assert_eq!(as_json(&array), as_json(&seq));
}
