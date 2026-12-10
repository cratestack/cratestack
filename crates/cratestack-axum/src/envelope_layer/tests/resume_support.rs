//! `Cratestack-Resume` (cratestack#1019) from the client's side: a
//! resumable `@stream` on both transports, two principals, and a verifier
//! written from ADR 0006 §6 alone that can continue a chain it has already
//! verified.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Router;
use axum::body::Body;
use axum::extract::Request;
use axum::routing::{get, post};
use bytes::Bytes;
use cratestack_codec_cbor::CborCodec;
use cratestack_core::{InMemoryNonceStore, RequestDigest, ResumeCursors, ResumeFrom};
use cratestack_core::{StreamCadence, schema::RESUME_HEADER};
use cratestack_cose::{CoseEnvelope, CoseMode, Ed25519Signer, StaticVerifierResolver};
use futures_util::stream;
use http::{Method, StatusCode, header};
use minicbor::Decoder;

use super::chain_support::{COSE_SEQ, Surface};
use super::fixtures::REST_ROUTES;
use super::support::*;
use crate::envelope_layer::{EnvelopeLayer, EnvelopeMode};

/// Items the producer has; a checkpoint every `EVERY`.
pub const TOTAL: u64 = 100;
pub const EVERY: u32 = 10;
pub static RESUMABLE: &[&str] = &["GET /stream", "procedure.x"];

#[derive(Clone, Copy, PartialEq)]
pub enum Who {
    Alice,
    Bob,
}

fn signer(who: Who) -> Ed25519Signer {
    Ed25519Signer::from_seed(&std::array::from_fn(|i| match who {
        Who::Alice => i as u8,
        Who::Bob => 0x40 + i as u8,
    }))
}

pub fn client(who: Who) -> CoseEnvelope {
    let server = StaticVerifierResolver::new().with_key(server_signer().verify_key());
    CoseEnvelope::client(CoseMode::Sign1, Arc::new(signer(who)), Arc::new(server))
        .build()
        .expect("client")
}

fn server() -> CoseEnvelope {
    let clients = StaticVerifierResolver::new()
        .with_key(signer(Who::Alice).verify_key())
        .with_key(signer(Who::Bob).verify_key());
    CoseEnvelope::server(
        CoseMode::Sign1,
        Arc::new(server_signer()),
        Arc::new(clients),
        Arc::new(InMemoryNonceStore::new()),
    )
    .build()
    .expect("server")
}

/// The producer: items `from + 1 ..= TOTAL`, `from` read off the resume
/// cursor when the request resumed. Counts how often it ran.
pub struct Producer {
    pub hits: Arc<AtomicUsize>,
    pub cursors: bool,
}

pub fn router(surface: Surface, table: &'static [&'static str], producer: Producer) -> Router {
    router_in(surface, table, producer, EnvelopeMode::Required)
}

pub fn router_in(
    surface: Surface,
    table: &'static [&'static str],
    producer: Producer,
    mode: EnvelopeMode,
) -> Router {
    let cadence = StreamCadence {
        items: EVERY,
        bytes: usize::MAX,
        interval: std::time::Duration::from_secs(3600),
    };
    let builder = EnvelopeLayer::builder(server(), AUDIENCE, CONTRACTS)
        .policy(mode)
        .stream_checkpoint(cadence)
        .resumable_streams(table);
    let layer = match surface {
        Surface::Rest => builder.rest("", &REST_ROUTES),
        Surface::Rpc => builder.rpc(""),
    }
    .build()
    .expect("layer");
    let (hits, cursors) = (producer.hits, producer.cursors);
    let handler = move |request: Request| {
        let hits = hits.clone();
        async move {
            hits.fetch_add(1, Ordering::SeqCst);
            let from = request.extensions().get::<ResumeFrom>().map_or(0, |from| {
                Decoder::new(&from.cursor).u64().expect("a uint cursor")
            });
            let items = (from + 1..=TOTAL).map(|n| Ok(serde_json::json!(n)));
            let mut response = crate::transport::encode_cbor_sequence_stream_response(
                CborCodec,
                StatusCode::OK,
                stream::iter(items),
            )
            .expect("a CBOR codec streams");
            if cursors {
                // The cursor of an item is the item itself: a keyset on `n`.
                response.extensions_mut().insert(ResumeCursors::new(|item| {
                    Some(Bytes::copy_from_slice(item))
                }));
            }
            response
        }
    };
    match surface {
        Surface::Rest => Router::new().route("/stream", get(handler)),
        Surface::Rpc => Router::new().route("/rpc/{op_id}", post(handler)),
    }
    .layer(layer)
}

pub struct Ask<'a> {
    pub who: Who,
    pub accept: &'a str,
    pub resume: Vec<String>,
    pub query: Option<&'static str>,
}

impl Ask<'_> {
    pub fn call(&self, surface: Surface) -> super::support::Call {
        let mut call = surface.call();
        call.query = self.query;
        call
    }

    pub async fn request(&self, surface: Surface) -> (Request, RequestDigest) {
        let call = self.call(surface);
        let sealed = client(self.who)
            .seal_request(PAYLOAD, &call.binding(None))
            .await
            .expect("seal");
        let (method, mut uri) = match surface {
            Surface::Rest => (Method::GET, "/stream".to_owned()),
            Surface::Rpc => (Method::POST, "/rpc/procedure.x".to_owned()),
        };
        if let Some(query) = self.query {
            uri = format!("{uri}?{query}");
        }
        let mut request = http::Request::builder()
            .method(method)
            .uri(uri)
            .header(header::CONTENT_TYPE, SIGN1)
            .header(header::ACCEPT, self.accept);
        for value in &self.resume {
            request = request.header(RESUME_HEADER, value);
        }
        let digest = cratestack_cose::request_digest(&sealed);
        (request.body(Body::from(sealed)).expect("request"), digest)
    }
}

pub fn ask(who: Who) -> Ask<'static> {
    Ask {
        who,
        accept: COSE_SEQ,
        resume: Vec::new(),
        query: None,
    }
}

pub use super::resume_verify::*;
