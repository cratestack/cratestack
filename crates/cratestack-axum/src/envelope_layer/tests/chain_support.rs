//! Chain mode (cratestack#1008) from the client's side: routers that stream,
//! a signed request that asks for a signed stream, and a verifier written
//! here from ADR 0006 §6's formulas alone (the real one is cratestack#1009).
//! Everything in the verifier is independent of the server's own code except
//! the COSE open of one checkpoint, which is a plain Sign1.

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::response::Response;
use axum::routing::{get, post};
use bytes::Bytes;
use cratestack_codec_cbor::CborCodec;
use cratestack_core::{CratestackError, RequestDigest, StreamCadence};
use cratestack_cose::{CoseEnvelope, CoseMode, Ed25519Signer, StaticVerifierResolver};
use futures_util::stream;
use http::{Method, StatusCode, header};

use super::fixtures::REST_ROUTES;
use super::support::*;
use crate::envelope_layer::{EnvelopeLayer, EnvelopeMode};

pub const COSE_SEQ: &str = "application/vnd.cratestack.cose-seq+cbor-seq";

pub type Handler = Arc<dyn Fn() -> Response + Send + Sync>;

/// The two transports a `@stream` op is served on.
#[derive(Clone, Copy, Debug)]
pub enum Surface {
    Rest,
    Rpc,
}

impl Surface {
    /// The call as the client binds it; the response is a cbor-seq.
    pub fn call(self) -> Call {
        let call = match self {
            Surface::Rest => Call::new(Method::GET, "/stream", &[]),
            Surface::Rpc => Call::new(Method::POST, "procedure.x", &[]),
        };
        call.types("application/cbor", "application/cbor-seq")
    }

    pub fn layer(self, cadence: StreamCadence) -> EnvelopeLayer {
        let builder = EnvelopeLayer::builder(server_envelope(), AUDIENCE, CONTRACTS)
            .policy(EnvelopeMode::Required)
            .stream_checkpoint(cadence);
        match self {
            Surface::Rest => builder.rest("", &REST_ROUTES),
            Surface::Rpc => builder.rpc(""),
        }
        .build()
        .expect("layer")
    }

    pub fn router(self, layer: EnvelopeLayer, handler: Handler) -> Router {
        match self {
            Surface::Rest => Router::new().route("/stream", get(move || async move { handler() })),
            Surface::Rpc => {
                Router::new().route("/rpc/{op_id}", post(move || async move { handler() }))
            }
        }
        .layer(layer)
    }

    /// A signed request asking for a signed stream, and its digest.
    pub async fn request(self, accept: &str) -> (http::Request<Body>, RequestDigest) {
        let call = self.call();
        let sealed = call.seal(PAYLOAD).await;
        let (method, uri) = match self {
            Surface::Rest => (Method::GET, "/stream"),
            Surface::Rpc => (Method::POST, "/rpc/procedure.x"),
        };
        let request = http::Request::builder()
            .method(method)
            .uri(uri)
            .header(header::CONTENT_TYPE, SIGN1)
            .header(header::ACCEPT, accept)
            .body(Body::from(sealed.clone()))
            .expect("request");
        (request, cratestack_cose::request_digest(&sealed))
    }
}

/// A handler answering these items through the real transport encoder, so
/// the wire is what a generated `@stream` route writes (the 48900 sentinel
/// on a failure included).
pub fn items(
    make: impl Fn() -> Vec<Result<serde_json::Value, CratestackError>> + Send + Sync + 'static,
) -> Handler {
    Arc::new(move || {
        crate::transport::encode_cbor_sequence_stream_response(
            CborCodec,
            StatusCode::OK,
            stream::iter(make()),
        )
        .expect("a CBOR codec streams")
    })
}

/// A handler writing these chunks as they are, marked as a stream: for the
/// frames the transport encoder never writes.
pub fn raw(chunks: Vec<Vec<u8>>) -> Handler {
    Arc::new(move || {
        let chunks: Vec<Result<Bytes, std::convert::Infallible>> = chunks
            .iter()
            .map(|chunk| Ok(Bytes::from(chunk.clone())))
            .collect();
        let mut response = Response::new(Body::from_stream(stream::iter(chunks)));
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            http::HeaderValue::from_static("application/cbor-seq"),
        );
        response
            .extensions_mut()
            .insert(crate::transport::StreamedResponseMarker);
        response
    })
}

pub fn numbers(count: u64) -> Handler {
    items(move || (1..=count).map(|n| Ok(serde_json::json!(n))).collect())
}

/// A client that pins `signer`'s key as the server's.
pub fn client_pinning(signer: Ed25519Signer) -> CoseEnvelope {
    CoseEnvelope::client(
        CoseMode::Sign1,
        Arc::new(client_signer()),
        Arc::new(StaticVerifierResolver::new().with_key(signer.verify_key())),
    )
    .build()
    .expect("client")
}
