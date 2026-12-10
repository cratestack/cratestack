//! Subscriptions (`docs/design/subscriptions-websocket.md` §8): one
//! contract whatever the binding — the call resolves once the server says
//! `Ready`, then the stream yields items and ends, or ends with an error.
//!
//! The binding is client configuration ([`SubscriptionTransport`]), never
//! part of a generated method's name. `Auto` tries WebTransport when the
//! `webtransport` feature is on and the config names the listener, then a
//! WebSocket when the `ws` feature is on, then SSE (native targets for the
//! first two). It moves on only when a binding cannot be opened; a refusal
//! is never a reason to fall back. `CborSeq` is chosen, never fallen back to.

mod cbor_seq;
#[cfg(feature = "cose")]
mod chain;
mod failure;
mod frames;
mod open;
#[cfg(feature = "cose")]
mod sealed;
mod sse;
#[cfg(all(feature = "ws", not(target_arch = "wasm32")))]
mod ws;
#[cfg(all(feature = "webtransport", not(target_arch = "wasm32")))]
mod wt;

pub use frames::rpc_error_to_client;

/// A live subscription: items until the server ends it, or a terminal `Err`.
/// `None` after an `Err`, or when the stream ends normally (a subscription
/// procedure whose source ran out). Dropping it cancels the subscription.
pub type ClientSubscription<T> = tokio::sync::mpsc::Receiver<Result<T, ClientError>>;

use crate::error::ClientError;
pub use cratestack_core::FramesMode;

/// Which binding a subscription uses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SubscriptionTransport {
    /// WebTransport, then a WebSocket, then SSE (`application/cbor-seq` for a
    /// `transport rpc cbor_only` schema, cratestack#1380): each binding this build
    /// has and the config allows, moving on only when one cannot be opened.
    #[default]
    Auto,
    /// One WebTransport session per subscription (`webtransport` feature,
    /// native targets, `ClientConfig::with_webtransport`).
    WebTransport,
    /// One WebSocket per subscription (`ws` feature, native targets).
    WebSocket,
    /// `text/event-stream` over HTTP.
    Sse,
    /// `application/cbor-seq` over HTTP: the route SSE uses, answered with a
    /// CBOR sequence of the frames the sockets carry, so items keep their
    /// CBOR shapes (a `Uuid` is a byte string). Never part of `Auto`'s
    /// chain: pin it with `ClientConfig::with_subscription_transport`.
    CborSeq,
}

/// Where a subscription is served. The generated client fills it in; the
/// binding decides which half it reads.
#[derive(Debug, Clone)]
pub struct SubscriptionTarget {
    /// `model.<Model>.subscribe` or `procedure.<name>`.
    pub op_id: String,
    /// The input a socket's `Request` carries: a model feed's
    /// `RpcSubscribeInput`, a subscription procedure's `Args`.
    pub input: serde_json::Value,
    /// The SSE route: `/rpc/subscribe/<op_id>` on `transport rpc`,
    /// `/<plural>/$subscribe` or `/$procs/<name>` on REST.
    pub sse_path: String,
    /// The input as that route's query string.
    pub sse_query: Option<String>,
    /// The socket path: `/rpc/ws`, or `/$ws` on REST.
    pub socket_path: &'static str,
    /// The schema is `transport rpc cbor_only` (cratestack#1380): this
    /// subscription is never opened over SSE. `Auto` ends its chain at
    /// `application/cbor-seq` instead of `text/event-stream`, and a client
    /// pinned to [`SubscriptionTransport::Sse`] is refused before anything
    /// is sent. Always `false` for the generated client of any other schema.
    pub cbor_only: bool,
    /// The `@frames` mode the schema declares. A client with an envelope
    /// reads a subscription marked `Some(FramesMode::Unsigned)` as unsigned
    /// frames (cratestack#1378), and any other as a signed chain
    /// (cratestack#1020) when its envelope can sign one, refusing it with
    /// [`EnvelopeError::StreamsUnsupported`](crate::EnvelopeError) otherwise,
    /// sending nothing. Ignored by a client with no envelope.
    pub frames: Option<FramesMode>,
    /// The route a signed open binds: `subscribe/<op_id>` on RPC, the route
    /// template (`/$procs/<name>`) on REST. Unused without an envelope.
    pub seal_route: String,
}

impl SubscriptionTarget {
    /// A subscription procedure's `Args` as its SSE query string: each
    /// argument a parameter whose value is that argument's JSON.
    pub fn procedure_query(args: &serde_json::Value) -> Option<String> {
        let object = args.as_object().filter(|object| !object.is_empty())?;
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        for (name, value) in object {
            query.append_pair(name, &value.to_string());
        }
        Some(query.finish())
    }
}
