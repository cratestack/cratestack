# How signed transport works on the server

`cratestack-axum`'s envelope layer opens signed requests and seals responses for a generated router. This page covers the server side. The Dart client side is in [signed transport in Dart](signed-transport-dart.md).

## Signed Transport (envelope layer, features `envelope` / `cose`)

`envelope_layer::EnvelopeLayer` opens signed requests and seals responses for a generated
REST or RPC router (ADR 0006, cratestack#1006). Feature `envelope` is the layer and its
traits with no crypto crate (bring your own `ServerEnvelope`); `cose` adds the COSE envelope
and re-exports `cratestack-cose` as `cratestack_axum::cose`. `cratestack-pg` /
`cratestack-api` forward both, and generate `cratestack_schema::axum::envelope_layer`, which
picks the schema's transport, route descriptors and accepted op-contract digests.

```rust
use cratestack_axum::cose::{CoseEnvelope, CoseMode};
use cratestack_axum::envelope_layer::EnvelopeMode;

let envelope = CoseEnvelope::server(CoseMode::Sign1, signer, device_keys, nonce_store).build()?;
let envelope_layer = cratestack_schema::axum::envelope_layer(envelope, EnvelopeMode::Required, "payments")
    .mount_prefix("/api")
    .build()?;

let router = generated_router
    .layer(idempotency_layer)
    .layer(rate_limit_layer)
    .layer(envelope_layer); // last, so it runs first
let app = axum::Router::new().nest("/api", router);
```

- **Order matters.** The envelope must be the last `.layer(..)` on the generated router,
  applied before `nest`/`merge`. It inserts `VerifiedPrincipal("cose:<hex thumbprint>")`,
  which the rate limiter and the idempotency layer key on (`princ:`), so a signed client
  needs neither an `Authorization` header nor `ConnectInfo`. It also means signature
  verification (and, under `Optional`, signing responses) runs before rate limiting: keep
  an IP-level limiter outside it.
- **Modes, per op** (`EnvelopePolicy`, no default; it sees a `PolicyRequest`, never a
  header): `Required` (everything signed, `GET` included, every response sealed),
  `Optional` (a signed request is opened and always answered sealed; an unsigned one is
  sealed only with a valid `Cratestack-Nonce` and `Accept: application/cose`, otherwise it
  runs and is answered plain), `UnsignedRequestSealedReply` (as `Optional`, but an unsigned
  request whose reply cannot be sealed is refused with a `406` before the handler runs),
  `Off`. An
  `application/cose` body is opened or refused in every mode, never forwarded. A
  `/rpc/batch` call runs under the strictest mode of `batch` and every frame's op.
- **Fail closed.** Under `Required`, a route the router matched but the layer cannot bind
  (a wrong or missing mount prefix) is a `500`, logged; list hand-written routes with
  `allow_unresolved([..])`. A bodiless `OPTIONS` (CORS preflight) always passes.
- **Bound.** Audience, method, route, path parameters, canonical query, the called op's
  contract digest (binding version 2), and the `Idempotency-Key` / `If-Match` headers
  exactly as sent. Response headers are not.
- **Payload types.** A payload is CBOR unless the client names another type in the unbound
  `Cratestack-Payload-Type` (the sealed request's type) and `Cratestack-Payload-Accept` (the
  response types it reads, in order) headers, both defaulting to `application/cbor`; a message
  that carries neither is bound and opened with 0.15.3's bytes (AAD and body; a response also
  gains the `Cratestack-Payload-Type` header, which a 0.15.3 client ignores). The binding stays version 2: a request
  binding names the request payload's type, a response binding names the **response's own** type
  (form in, JSON out is fine), and the response repeats it in `Cratestack-Payload-Type`. A layer
  opts in with `.payload_media_types(request, response)` (CBOR alone by default), and an op
  allows that set intersected with the types its route declares (`capabilities.request_types` /
  `response_types`, which both resolvers read; `ResolvedRoute::with_payload_types` for a custom
  one; an empty list, as on the generated reads and deletes, constrains nothing, and a `GET`,
  `HEAD` or `DELETE` is checked for its payload's type only when that payload is not empty, as
  a sealed `415`). Fail closed, all unsigned and before any key lookup or nonce: a repeated or malformed
  selector is a `400`, a request type the op does not accept a `415` (`payload_type_unsupported`),
  no acceptable response type a `406` (`payload_type_not_acceptable`); a header that lies about
  the request fails the signature (the coarse `401`); a handler's success in a type the request
  did not negotiate is a sealed `500`, and its error in one is re-encoded in the transport's
  error shape (CBOR or JSON, the client's first choice) and sealed. `/rpc/batch` stays CBOR, and
  `build()` refuses `application/cose*`, `application/cbor-seq`, `text/event-stream` and
  `multipart/*`.
- **Contract digests.** The digest is per op (`cratestack_core::op_contract_digest`), so a
  server-only schema edit, or an edit to another op, leaves an older client working. The
  client names the digest it used in the unbound `Cratestack-Contract` header (8 bytes of it);
  the layer verifies under the accepted digest that header selects, answers an unknown one
  with the unsigned `426 contract_unsupported` before any key lookup, and without the header
  tries the op's accepted digests newest first, at most `max_contract_trials` (default 4):
  the COSE envelope parses the message and resolves its key **once** (`open_request_any`) and
  repeats only the signature verification, so a forged header-less request costs one parse, one
  key resolution and at most that many verifications. The accepted digests are the current one
  plus, with `include_server_schema!(.., contracts = "<schema>.contracts.lock")`, the older ones
  a committed lock keeps and the compile-time classifier judged wire-compatible (see
  `cratestack contract lock|check|prune`). The response is sealed under the digest the request
  used. A binding version 1 message is
  refused. A signed `/rpc/batch` binds the whole-contract digest until batch frames carry
  their own.
- **Errors.** Every response of a generated op is sealed, including handler errors and this
  crate's own `429`/`412`/`422`. The layer's own refusals (`401`, `415`, `400`, `413`) are
  not.
- **Extension points**, each with a default: `ServerEnvelope` (any verifier/signer, e.g. an
  HSM-backed one; per-request `SealContext`, per-response media type),
  `EnvelopePolicy`, `BindingResolver`, `PrincipalMapper` (async, may refuse),
  `ResponseSealPolicy`. The security invariants are enforced by the layer, not the
  plug-ins; see the module docs.
- **Idempotency migration.** The idempotency layer's default fingerprint now prefers a
  `VerifiedPrincipal`; `IdempotencyLayer::with_legacy_principal_fingerprint()` keeps the old
  namespace across the deploy.

## Related

- [How signed transport works in Dart](signed-transport-dart.md)
- [`cratestack-axum` README](../crates/cratestack-axum/README.md#signed-transport)
- [`cratestack-cose` README](../crates/cratestack-cose/README.md)
