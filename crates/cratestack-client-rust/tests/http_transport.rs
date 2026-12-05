//! The `HttpTransport` seam (ADR 0025): a client built over a host
//! transport sends every call through it, sees every status as an answer,
//! reads a streamed body as it arrives, and keeps a transport failure apart
//! from a remote error. The transports here answer from memory.

use std::sync::Arc;

use bytes::Bytes;
use cratestack_client_rust::{
    CborCodec, ClientConfig, CratestackClient, HttpTransport, HttpTransportError, RequestBody,
    RequestIdempotency, RpcClient, RpcClientError, TransportRequest, TransportResponse,
};
use cratestack_core::CratestackCodec;
use cratestack_core::rpc::RpcErrorBody;
use http::header::CONTENT_TYPE;
use http::{HeaderMap, HeaderValue, StatusCode};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use url::Url;

#[derive(Debug, Serialize, Deserialize, PartialEq)]
struct Echo {
    text: String,
}

type Answer =
    Box<dyn Fn(&TransportRequest) -> Result<TransportResponse, HttpTransportError> + Send + Sync>;

/// Records every request and answers with `answer`.
struct Recording {
    seen: Mutex<Vec<TransportRequest>>,
    answer: Answer,
}

impl Recording {
    fn new(answer: Answer) -> Arc<Self> {
        Arc::new(Self {
            seen: Mutex::new(Vec::new()),
            answer,
        })
    }
}

#[async_trait::async_trait]
impl HttpTransport for Recording {
    async fn send(
        &self,
        request: TransportRequest,
    ) -> Result<TransportResponse, HttpTransportError> {
        let answer = (self.answer)(&request);
        self.seen.lock().await.push(request);
        answer
    }
}

/// Wraps every body in a format of its own before an inner transport sends
/// it: what a host's signing transport does.
struct Wrapping {
    inner: Arc<Recording>,
}

#[async_trait::async_trait]
impl HttpTransport for Wrapping {
    async fn send(
        &self,
        mut request: TransportRequest,
    ) -> Result<TransportResponse, HttpTransportError> {
        let mut wrapped = b"WRAP".to_vec();
        wrapped.extend_from_slice(request.body.as_full().expect("in memory"));
        request.body = RequestBody::Full(Bytes::from(wrapped));
        request.headers.insert(
            CONTENT_TYPE,
            HeaderValue::from_static("application/x-wrapped"),
        );
        self.inner.send(request).await
    }
}

fn typed(content_type: &'static str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers
}

fn cbor<T: Serialize>(value: &T) -> Vec<u8> {
    CborCodec.encode(value).expect("encode")
}

fn rpc(transport: Arc<dyn HttpTransport>) -> RpcClient<CborCodec> {
    let config = ClientConfig::new(Url::parse("https://api.example.test/base/").expect("url"));
    RpcClient::new(CratestackClient::from_transport(
        config, CborCodec, transport,
    ))
}

fn echo_answer() -> Answer {
    Box::new(|request| {
        let echo: Echo = CborCodec
            .decode(request.body.as_full().expect("in memory"))
            .expect("a CBOR body");
        Ok(TransportResponse::buffered(
            StatusCode::OK,
            typed("application/cbor"),
            cbor(&echo),
        ))
    })
}

#[tokio::test]
async fn a_unary_call_goes_through_the_transport_whole() {
    let transport = Recording::new(echo_answer());
    let client = rpc(transport.clone());
    let echo = Echo {
        text: "hi".to_owned(),
    };

    let answer: Echo = client.call("procedure.echo", &echo).await.expect("answer");

    assert_eq!(answer, echo);
    let seen = transport.seen.lock().await;
    assert_eq!(seen.len(), 1);
    let request = &seen[0];
    assert_eq!(request.method, http::Method::POST);
    assert_eq!(
        request.url.as_str(),
        "https://api.example.test/base/rpc/procedure.echo"
    );
    assert_eq!(
        request.headers.get(CONTENT_TYPE).expect("content-type"),
        "application/cbor"
    );
    assert_eq!(
        request.body.as_full().expect("in memory").as_ref(),
        cbor(&echo).as_slice()
    );
    assert_eq!(
        request.idempotency,
        RequestIdempotency::new(false),
        "POST defaults to not idempotent"
    );
}

#[tokio::test]
async fn the_idempotency_override_reaches_the_transport() {
    let transport = Recording::new(echo_answer());
    let client = rpc(transport.clone()).with_idempotency(RequestIdempotency::new(true));

    let _: Echo = client
        .call(
            "procedure.echo",
            &Echo {
                text: "x".to_owned(),
            },
        )
        .await
        .expect("answer");

    assert!(transport.seen.lock().await[0].idempotency.is_idempotent());
}

#[tokio::test]
async fn a_transport_may_rewrite_the_body_and_its_type() {
    let inner = Recording::new(Box::new(|request| {
        let body = request.body.as_full().expect("in memory");
        assert!(body.starts_with(b"WRAP"));
        assert_eq!(
            request.headers.get(CONTENT_TYPE).expect("type"),
            "application/x-wrapped"
        );
        let echo: Echo = CborCodec.decode(&body[4..]).expect("the inner body");
        Ok(TransportResponse::buffered(
            StatusCode::OK,
            typed("application/cbor"),
            cbor(&echo),
        ))
    }));
    let client = rpc(Arc::new(Wrapping {
        inner: inner.clone(),
    }));

    let answer: Echo = client
        .call(
            "procedure.echo",
            &Echo {
                text: "sealed".to_owned(),
            },
        )
        .await
        .expect("answer");

    assert_eq!(answer.text, "sealed");
    assert_eq!(inner.seen.lock().await.len(), 1);
}

#[tokio::test]
async fn an_error_status_is_an_answer_the_client_maps() {
    let transport = Recording::new(Box::new(|_| {
        let body = RpcErrorBody {
            code: "not_found".to_owned(),
            message: "no such thing".to_owned(),
            ..RpcErrorBody::default()
        };
        Ok(TransportResponse::buffered(
            StatusCode::NOT_FOUND,
            typed("application/cbor"),
            cbor(&body),
        ))
    }));

    let error = rpc(transport)
        .call::<_, Echo>(
            "procedure.echo",
            &Echo {
                text: "x".to_owned(),
            },
        )
        .await;

    match error {
        Err(RpcClientError::Remote(remote)) => assert_eq!(remote.body.code, "not_found"),
        other => panic!("expected a remote error, got {other:?}"),
    }
}

#[tokio::test]
async fn no_answer_is_a_transport_error_that_says_whether_it_ran() {
    let transport = Recording::new(Box::new(|_| Err(HttpTransportError::unsent("refused"))));

    let error = rpc(transport)
        .call::<_, Echo>(
            "procedure.echo",
            &Echo {
                text: "x".to_owned(),
            },
        )
        .await;

    match error {
        Err(RpcClientError::HttpTransport(error)) => {
            assert!(!error.may_have_run());
            assert_eq!(error.message(), "refused");
        }
        other => panic!("expected a transport error, got {other:?}"),
    }
}

/// A cbor-seq body cut into one-byte chunks: items still come out whole, in
/// order, and a body that breaks ends the stream with the transport error.
#[tokio::test]
async fn a_streamed_body_is_read_as_it_arrives() {
    let mut seq = Vec::new();
    for text in ["a", "bb", "ccc"] {
        seq.extend(cbor(&Echo {
            text: text.to_owned(),
        }));
    }
    let transport = Recording::new(Box::new(move |_| {
        let mut chunks: Vec<Result<Bytes, HttpTransportError>> = seq
            .iter()
            .map(|byte| Ok(Bytes::copy_from_slice(&[*byte])))
            .collect();
        chunks.push(Err(HttpTransportError::broken("cut")));
        Ok(TransportResponse::new(
            StatusCode::OK,
            typed("application/cbor-seq"),
            Box::pin(futures_util::stream::iter(chunks)),
        ))
    }));

    let mut items = rpc(transport)
        .call_streaming::<_, Echo>(
            "procedure.list",
            &Echo {
                text: String::new(),
            },
        )
        .await
        .expect("the stream opens");

    let mut texts = Vec::new();
    let mut end = None;
    while let Some(item) = items.recv().await {
        match item {
            Ok(echo) => texts.push(echo.text),
            Err(error) => end = Some(error),
        }
    }
    assert_eq!(texts, ["a", "bb", "ccc"]);
    match end {
        Some(RpcClientError::HttpTransport(error)) => assert!(error.may_have_run()),
        other => panic!("expected the stream to end with the transport error, got {other:?}"),
    }
}

#[test]
fn the_transport_can_be_shared_as_a_trait_object() {
    let transport: Arc<dyn HttpTransport> = Recording::new(echo_answer());
    let _client = rpc(transport.clone());
    let _again = rpc(transport);
}

#[tokio::test]
async fn a_body_in_memory_can_be_sent_again_and_a_stream_cannot() {
    use futures_util::StreamExt;

    let url = Url::parse("https://api.example.test/").expect("url");
    let mut request = TransportRequest::new(http::Method::POST, url.clone());
    request.body = RequestBody::Full(Bytes::from_static(b"abc"));
    let again = request.try_clone().expect("a body in memory clones");
    assert_eq!(again.body.as_full().expect("in memory").as_ref(), b"abc");

    let chunks = vec![Ok(Bytes::from_static(b"a")), Ok(Bytes::from_static(b"bc"))];
    let mut streamed = TransportRequest::new(http::Method::POST, url);
    streamed.body = RequestBody::Stream(Box::pin(futures_util::stream::iter(chunks)));
    assert!(streamed.try_clone().is_none(), "a stream is read once");
    assert!(!streamed.body.is_empty(), "a stream is never known empty");
    let read: Vec<Bytes> = streamed
        .body
        .into_stream()
        .map(|chunk| chunk.expect("chunk"))
        .collect()
        .await;
    assert_eq!(read.concat(), b"abc");
}
