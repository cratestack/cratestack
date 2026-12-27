# cratestack-client-rust

Rust HTTP client runtime for CrateStack services.

## Overview

`cratestack-client-rust` provides the typed client runtime that `include_client_schema!` builds its generated `client::Client` surface on top of. It owns the HTTP transport, codec negotiation, request authorization hook, and optional offline state journaling.

The CBOR and JSON codecs are re-exported as `CborCodec` and `JsonCodec`.

## Installation

```toml
[dependencies]
cratestack-client-rust = "0.19"
tokio = { version = "1", features = ["rt-multi-thread"] }
url = "2"
```

## Usage

```rust
use cratestack::include_client_schema;
use cratestack_client_rust::{CborCodec, ClientConfig, CratestackClient};

include_client_schema!("../schemas/api.cstack");

let base_url = url::Url::parse("https://api.example.com")?;
let runtime = CratestackClient::new(ClientConfig::new(base_url), CborCodec);
let client = cratestack_schema::client::Client::new(runtime);
```

This is the REST transport. For a schema declaring `transport rpc`, the generated
`cratestack_schema::client::Client` is constructed the same way, from a `CratestackClient`,
but wraps it in an `RpcClient` internally — see [RPC Transport](#rpc-transport) below.

## RPC Transport

For schemas declaring `transport rpc`, `include_client_schema!` generates an RPC client
built on `RpcClient` rather than `CratestackClient`. `RpcClient` shares its transport,
codec, and state store with the REST client (both can be used side-by-side against the
same server) but dispatches unary calls to `POST /rpc/{op_id}` and supports request
batching via `BatchBuilder`/`BatchHandle`/`BatchableCall`, plus streamed responses via
`RpcStream`. See `docs/design/rpc-transport.md` in the repo for the wire-format spec.

## Codecs

```rust
use cratestack_client_rust::{CborCodec, JsonCodec};

let cbor_client = CratestackClient::new(config.clone(), CborCodec);
let json_client = CratestackClient::new(config, JsonCodec);
```

For a schema with `transport rpc packed` or `transport rest packed`, `Client::with_packed(runtime,
CompactStart::Always)` sends and reads packed bodies (`docs/generated-surface.md`). A server without packed
answers such a request with `415`.

## Request Authorization

`with_request_authorizer` attaches an implementation of `RequestAuthorizer` that returns extra headers per call. The trait gets a canonical-request string the implementer can sign. `authorize` is `async` (issue #453), so credential providers that need to make a network call — refreshing a cached OAuth2 token, for instance — can do so directly instead of pre-fetching or blocking on the runtime:

```rust
use std::sync::Arc;
use cratestack_client_rust::{AuthorizationRequest, ClientError, RequestAuthorizer};

struct HmacAuthorizer { key: Vec<u8> }

#[async_trait::async_trait]
impl RequestAuthorizer for HmacAuthorizer {
    async fn authorize(
        &self,
        request: &AuthorizationRequest,
    ) -> Result<Vec<(String, String)>, ClientError> {
        let sig = sign(&self.key, &request.canonical_request_string());
        Ok(vec![(
            "authorization".to_owned(),
            format!("Signature {}", hex::encode(sig)),
        )])
    }
}

let client = runtime.with_request_authorizer(Arc::new(HmacAuthorizer { key }));
```

## HTTP Transport

`HttpTransport` is the seam under every call (ADR 0025, the counterpart of the Dart
client's `CratestackHttpTransport`). Give the client one and it sends through it
instead of `reqwest`: your own HTTP stack, HTTP/3, a WebSocket, a signer that wraps
the final bytes in a format of its own, or a fake that answers from memory. The client
still encodes, authorizes, seals and builds the URL; the transport gets the finished
request.

```rust
use std::sync::Arc;
use cratestack_client_rust::{
    CborCodec, ClientConfig, CratestackClient, HttpTransport, HttpTransportError,
    TransportRequest, TransportResponse,
};

struct MyStack;

#[async_trait::async_trait]
impl HttpTransport for MyStack {
    async fn send(&self, request: TransportRequest) -> Result<TransportResponse, HttpTransportError> {
        // send `request.method`, `request.url`, `request.headers` and `request.body`,
        // and return the answer's status, headers and body stream for every status
        todo!()
    }
}

let client = CratestackClient::from_transport(config, CborCodec, Arc::new(MyStack));
```

The contract:

- Return the response for **every** status; the client maps a 4xx or 5xx itself.
- Return `HttpTransportError` only when no answer came, with `unsent` (the request
  never left) or `broken` (it may have run). The client surfaces it as
  `ClientError::HttpTransport` or `RpcClientError::HttpTransport`.
- You may rewrite the body and the headers, and choose a wrapper per message. A
  server, or a gateway in front of it, removes the wrapper again.
- Follow no redirect, and retry only when `request.idempotency` says it is safe.
  `TransportRequest::try_clone` gives a copy for another attempt.
- The response body is a stream: hand chunks over as they arrive and `@stream`
  items reach the caller as soon as each one is whole. A request body is a
  `RequestBody`: `Full` bytes today, or a `Stream` read once.

Buffered calls, streams, RPC unary and batch calls, sealed calls and SSE
subscriptions go through the transport. WebSocket and WebTransport subscriptions
keep their own connections.

## HTTP Middleware

`middleware` feature (off by default; adds nothing to a default build's dependency
graph). It lets you hand the client a `reqwest_middleware::ClientWithMiddleware`
instead of a bare `reqwest::Client`, so retries, tracing spans, caching, or any other
`reqwest_middleware::Middleware` run under every request the generated client makes.

> **With the `cose` feature, do not put a stock retry layer in front of a sealed client.**
> `RetryTransientMiddleware` ignores `RequestIdempotency` and replays the request's bytes;
> a sealed request carries a fresh `cti`, so the replay is refused with an unsigned `401`.
> Sealed calls are marked
> non-idempotent, so a retry layer that honours the marker leaves them alone; retry by
> calling the client again, which seals afresh. The middleware chain must not follow
> redirects either.

```toml
[dependencies]
cratestack-client-rust = { version = "0.19", features = ["middleware"] }
# The 0.13-era middleware crates — earlier lines require reqwest ^0.12 and
# would fork the dependency graph in two.
reqwest-middleware = "0.5"
reqwest-retry = "0.9"
reqwest-tracing = "0.7"
```

```rust
use std::time::Duration;

use cratestack_client_rust::{
    CborCodec, ClientConfig, CratestackClient, ensure_crypto_provider,
};
use reqwest_middleware::ClientBuilder;
use reqwest_retry::RetryTransientMiddleware;
use reqwest_retry::policies::ExponentialBackoff;
use reqwest_tracing::TracingMiddleware;

// Install a rustls crypto provider BEFORE building the inner
// `reqwest::Client` — see "Crypto provider" below.
ensure_crypto_provider();

let retry_policy = ExponentialBackoff::builder()
    .retry_bounds(Duration::from_millis(200), Duration::from_secs(8))
    .build_with_max_retries(4);

let http = ClientBuilder::new(reqwest::Client::new())
    .with(TracingMiddleware::default())
    .with(RetryTransientMiddleware::new_with_policy(retry_policy))
    .build();

let client = CratestackClient::with_middleware_client(
    ClientConfig::new(base_url),
    CborCodec,
    http,
);
```

### Crypto provider

`new` installs a `ring` fallback provider for you (issue #440). `with_http_client` and
`with_middleware_client` cannot: you build the inner `reqwest::Client` yourself, and
under reqwest's `rustls-no-provider` feature *that* is the call which panics when no
provider is installed. Call `ensure_crypto_provider()` (or install your own) first.

### Per-request idempotency

Retrying blindly is how a mobile client double-charges someone. Every request the
client sends carries a `RequestIdempotency` extension a middleware reads to decide
whether replaying is safe:

```rust
use cratestack_client_rust::RequestIdempotency;
use http::Extensions;
use reqwest::{Request, Response};
use reqwest_middleware::{Middleware, Next};

struct RetryIfReplayable;

#[async_trait::async_trait]
impl Middleware for RetryIfReplayable {
    async fn handle(
        &self,
        request: Request,
        extensions: &mut Extensions,
        next: Next<'_>,
    ) -> reqwest_middleware::Result<Response> {
        // Absent extension → fail closed: do not retry.
        let replayable = extensions
            .get::<RequestIdempotency>()
            .copied()
            .unwrap_or(RequestIdempotency::NOT_IDEMPOTENT)
            .is_idempotent();
        // ... retry only when `replayable` ...
        next.run(request, extensions).await
    }
}
```

The value defaults to the RFC 9110 answer for the HTTP method — `GET`/`DELETE`
idempotent, `POST`/`PATCH` not — which is exactly right for the generated REST CRUD
routes and wrong for the two cases a method cannot express:

- **RPC.** Every RPC call is `POST /rpc/{op_id}`, so the method says nothing. The real
  answer is `idempotent_by_default` on the `OpDescriptor` the schema macro emits.
- **REST `@query` procedures.** `POST /$procs/<name>` is a `POST` whatever the
  procedure does.

Override per call with a cheap clone — `CratestackClient::with_idempotency` for REST,
`RpcClient::with_idempotency` for RPC:

```rust
let response = rpc
    .clone()
    .with_idempotency(RequestIdempotency::new(OP.idempotent_by_default))
    .call::<_, Output>(OP.op_id, &input)
    .await?;
```

The extension is only observable under the `middleware` feature: reqwest 0.13 keeps
`Request::extensions_mut()` `pub(crate)`, so a bare `reqwest::Client` has no extension
map a caller can write to or read from.

## Signed transport (`cose` feature)

With the off-by-default `cose` feature, `CratestackClient::with_envelope` seals every request
and opens every response as COSE_Sign1 or COSE_Mac0 (ADR 0006), over REST and RPC alike:

```text
let runtime = CratestackClient::new(config, CborCodec)
    .with_envelope(ClientEnvelope::new(envelope, "payments")?)?;
let client = cratestack_schema::client::Client::new(runtime); // generated code adds the route and the op's contract digest
```

The client is then a `Required` one: a response that is not the sealed answer to *this* request
(another request's, a rewritten status) is `EnvelopeError::Unverified`, and one that is not sealed
at all is `EnvelopeError::Unsigned { status }` with its body unread, so nothing downgrades to
plain. Each call binds the digest of *its own op* (binding version 2): the generated `Client::new`
hands over the schema's `OP_CONTRACTS` through `with_contracts` (`with_contract_sha` pins one digest
for a hand-built client), a call to an op the table lacks fails with `BadInput` and is never sent,
and the first 8 bytes of the digest travel in the unbound `Cratestack-Contract` header. When the
server no longer accepts this client's shape for the op it answers the **unsigned** `426`, surfaced
as `EnvelopeError::ContractUnsupported { op }` (recognised by the body's `contract_unsupported` /
`CONTRACT_UNSUPPORTED` code, so a proxy's own `426` stays `Unsigned`; it carries no `Upgrade`
header, which HTTP/2 forbids): a hint to offer "update the app" for that feature, never proof of
anything, and other ops are unaffected. A `@stream` list or RPC
call is a signed chain with a Sign1 envelope (`with_stream_consumption`:
`Verified`, the default, or `Optimistic`); a Mac0 envelope, which cannot sign a
chain, refuses it with `EnvelopeError::StreamsUnsupported`. A key in a platform keystore
signs through `ExternalSigner::esp256`, which takes a DER answer; an Ed25519 key behind a
callback (a Node `KeyObject`, a KMS) through `ExternalSigner::ed25519`.

**Payload types.** The codec's `CONTENT_TYPE` is the type of every sealed request and its
`HttpClientCodec::payload_accept` (default: the same type) the types it reads back, so a
`JsonCodec` client can take an envelope, and so can a hand-written form-in/JSON-out codec that
overrides `payload_accept`. CBOR sends nothing extra, so its wire is unchanged; any other type
travels in the unbound `Cratestack-Payload-Type` / `Cratestack-Payload-Accept` headers and is bound
in the seal, which needs a server layer that opted in (`payload_media_types`). A response sealed
under a type the call did not ask for is `EnvelopeError::UnexpectedPayloadType { got }` and is never
opened, let alone decoded. A sealed `/rpc/batch` is CBOR both ways (`BadInput` otherwise).

**Doing your own HTTP.** `ClientEnvelope::seal_call(SealCall::new(method, route, contract_sha)
.payload(bytes, type).accept(..))` returns the sealed body, every header the seal depends on, and
a `PendingResponse`; send them with any HTTP client and hand the answer (status, headers, body) to
`PendingResponse::open`, which returns the verified payload and its type. The generated clients
run on the same pair. Sealed requests are marked
non-idempotent for `reqwest-middleware`, because a replay carries the same `cti`. Redirects are never followed (a supplied `reqwest::Client` must not follow them either), and a router mounted under a path with parameters needs `ClientEnvelope::with_mount_params`. On
`wasm32-unknown-unknown` the signer need not be `Send`. See the
[signed transport guide](https://cratestack.dev/guides/signed-transport#the-rust-client).

## State Persistence

Journal requests for replay or offline recovery. The bundled implementations are `InMemoryStateStore` and `JsonFileStateStore`; the trait is `ClientStateStore`.

```rust
use std::sync::Arc;
use cratestack_client_rust::{ClientStateStore, JsonFileStateStore};

let store: Arc<dyn ClientStateStore> = Arc::new(JsonFileStateStore::new("./client_state.json"));
let runtime = runtime.with_state_store(store);
```

`with_optional_state_store(None)` is a no-op convenience for configuration-driven setup.

For a Redis-backed store, see `cratestack-client-store-redis`. For a SQLite-backed store, see `cratestack-client-store-sqlite`.

## WebAssembly (`wasm32-unknown-unknown`)

The runtime also builds for the browser target (issue #1104), and so does
`include_client_schema!` through the `cratestack-sqlite` and `cratestack-client`
facades. There reqwest goes through the browser's `fetch`, so:

- TLS is the browser's. `rustls` is not in the wasm32 graph, and
  `ensure_crypto_provider()` is a no-op there (it still exists, so shared code
  compiles for both targets).
- Streamed responses (`post_list_streamed`, `RpcClient::call_streaming`) run their
  pump on the browser event loop via `wasm-bindgen-futures`, and a queued RPC call
  awaited directly (`BatchableCall`'s `IntoFuture`) is not `Send`. On native targets
  both are exactly what they were: a `tokio::spawn`ed pump and a `Send` future.
- `RuntimeHandle`, the blocking FFI surface, is native-only: it `block_on`s each
  request, and a browser `fetch` cannot resolve while the thread is blocked. Use the
  async `CratestackClient` or the generated client instead.
- `middleware` compiles for wasm32 as well; `reqwest_middleware::Middleware` is
  `?Send` on that target.
- `RequestAuthorizer` is not `Send + Sync` there, and `authorize` returns a future
  that need not be `Send`, so an authorizer can make a `fetch` of its own (a token
  refresh). An implementation that builds for both targets splits the attribute:
  `#[cfg_attr(not(target_arch = "wasm32"), async_trait::async_trait)]` and
  `#[cfg_attr(target_arch = "wasm32", async_trait::async_trait(?Send))]`. Native
  implementations are unchanged.
- `JsonFileStateStore` compiles but has no filesystem to write to; use
  `InMemoryStateStore` or your own `ClientStateStore`.
- A `reqwest::Client` you build for `with_http_client` comes from reqwest's wasm32
  builder, which offers only `user_agent` and `default_headers` — no timeouts,
  proxy or TLS identity.

## See Also

- [Client Runtime](https://cratestack.dev/architecture/client-runtime)
- [Transport Architecture](https://cratestack.dev/architecture/transport-architecture)
- `docs/design/rpc-transport.md` — RPC wire-format spec
- `cratestack-codec-cbor` — CBOR codec
- `cratestack-codec-json` — JSON codec
- `cratestack-client-store-redis` — Redis-backed `ClientStateStore`
- `cratestack-client-store-sqlite` — SQLite-backed `ClientStateStore`

## License

MIT
