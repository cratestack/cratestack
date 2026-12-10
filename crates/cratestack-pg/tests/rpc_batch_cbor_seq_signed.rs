//! cratestack#1000: a streamed batch is authenticated before its body
//! arrives, against an empty body. A provider that binds the body must
//! therefore refuse it, which holds only if the client signs the body it
//! sends: a client that signed an empty body would hand the server a
//! signature that covers none of the frames, and the server would run them.

use std::net::SocketAddr;
use std::sync::Arc;

use cratestack::include_server_schema;
use cratestack::rpc::{RpcFrameValue, RpcRequest};
use cratestack::serde_json::json;
use cratestack::{AuthProvider, CodecSet, CratestackContext, CratestackError};
use cratestack::{RequestContext, Value};
use cratestack_client_rust::{
    AuthorizationRequest, ClientConfig, ClientError, CratestackClient, RequestAuthorizer,
    RpcClient, RpcClientError,
};
use cratestack_codec_cbor::CborCodec;
use cratestack_codec_json::JsonCodec;

include_server_schema!("tests/fixtures/rpc_batch_cbor_seq.cstack", db = None);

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

/// Stands in for a request signature: the client states the length of the
/// body it signed, and the provider checks it against the body it was given.
const SIGNED_LEN: &str = "x-signed-body-len";

struct LengthSigner;

#[async_trait::async_trait]
impl RequestAuthorizer for LengthSigner {
    async fn authorize(
        &self,
        request: &AuthorizationRequest,
    ) -> Result<Vec<(String, String)>, ClientError> {
        Ok(vec![(
            SIGNED_LEN.to_owned(),
            request.body.len().to_string(),
        )])
    }
}

#[derive(Clone)]
struct BodyBound;

impl AuthProvider for BodyBound {
    type Error = CratestackError;

    fn authenticate(
        &self,
        request: &RequestContext<'_>,
    ) -> impl core::future::Future<Output = Result<CratestackContext, Self::Error>> + Send {
        let signed = request
            .headers
            .get(SIGNED_LEN)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<usize>().ok());
        core::future::ready(match signed {
            Some(len) if len == request.body.len() => Ok(CratestackContext::authenticated([(
                "id".to_owned(),
                Value::Int(1),
            )])),
            _ => Err(CratestackError::Unauthorized(
                "signature does not cover the body".to_owned(),
            )),
        })
    }
}

#[tokio::test]
async fn a_body_bound_provider_refuses_a_streamed_batch() {
    let router = cratestack_schema::axum::rpc_router(
        cratestack_schema::Cratestack::builder().build(),
        Procedures,
        (),
        CodecSet::new(CborCodec, JsonCodec),
        BodyBound,
        cratestack::DEFAULT_BODY_LIMIT_BYTES,
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        axum::serve(listener, router).await.expect("serve");
    });
    let base = url::Url::parse(&format!("http://{addr}")).expect("url");
    let client = RpcClient::new(
        CratestackClient::cbor(ClientConfig::new(base))
            .with_request_authorizer(Arc::new(LengthSigner)),
    );
    let ping = RpcRequest {
        id: 1,
        op: "procedure.ping".to_owned(),
        input: RpcFrameValue::from(json!({ "args": { "message": "a" } })),
        idem: None,
    };

    // The array form carries its body to the provider, so it verifies.
    let frames = client
        .batch(std::slice::from_ref(&ping))
        .await
        .expect("array batch");
    assert!(frames[0].error.is_none(), "{frames:?}");

    // The streamed form is refused before any frame runs.
    let error = client
        .batch_cbor_seq(&[ping])
        .await
        .expect_err("a signature over the body cannot verify against an empty one");
    let RpcClientError::Remote(remote) = error else {
        panic!("expected the server's refusal, got {error:?}");
    };
    assert_eq!(remote.status.as_u16(), 401, "{remote:?}");
    // The refusal is a readable error body, not a 406 for the
    // `Accept: application/cbor-seq` the client sent.
    assert_eq!(remote.body.message, "signature does not cover the body");
}
