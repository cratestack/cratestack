# How rate limiting works

`RateLimitLayer` in `cratestack-axum` is a token bucket over a pluggable store. This page covers how many buckets a caller can create, what happens when the store fails, how a schema opts a procedure out, and subscriptions. Setup: [the `cratestack-axum` README](../crates/cratestack-axum/README.md#rate-limiting).

## How many buckets a caller can create (#871)

This layer runs **before** authentication, so the `Authorization` header its default key function
hashes is unverified. Without a bound that is an amplification primitive: rotate the header and mint
one store key per request, each with a ≥60s TTL.

So the default derivation carries a cardinality budget, applied by the store *atomically* with the
token consumption:

| Request carries | Bucket key | Scope | Cap (default) | Charged past the cap |
|---|---|---|---|---|
| `VerifiedPrincipal` extension | `princ:<sha256>` | — | none | — |
| `Authorization` + `ConnectInfo` | `auth:<sha256>` | `peer:<addr>` | 128 | the peer's own `ip:<addr>` bucket |
| `Authorization`, no `ConnectInfo` | `auth:<sha256>` | `global` | 8192 | one `overflow` bucket |
| `ConnectInfo` only | `ip:<addr>` | — | none | — |
| neither | refused, `412` (#416) | | | |

`<addr>` is the peer address for IPv4 and its **/64 prefix** for IPv6 — in the scope *and* in every bucket key. A /64 is the smallest block routinely delegated to one subscriber, so without aggregation an attacker rotating the source address inside their own prefix evades the cap entirely (measured: 200 buckets with a token, 200 buckets all allowed without one). The accepted cost, stated rather than hidden: two distinct hosts inside one /64 share a throttling bucket. IPv4 is not aggregated — a /24 under CGNAT is thousands of unrelated subscribers.

The `window` (default **60s**) is a **floor** on how long an admitted credential holds its slot, not a fixed window that resets the scope: the store raises it to at least the bucket TTL, so a slot always outlives the bucket it admitted and no fresh generation can open beneath a live one. The window **slides per credential** — each slot expires that long after it was last used — so an actively-used caller never loses its slot while its bucket is alive, and a peer whose tokens rotate reclaims the slots of credentials it stopped using instead of being capped at its first 128 forever.

Past the cap a caller is **collapsed onto its own peer bucket, not refused** — refusing there would
hand an attacker a deterministic outage of every rate-limited route. Under the cap, distinct callers
still never share (#416). `InMemoryRateLimitStore` additionally sweeps buckets idle for a full TTL
and caps live buckets at `DEFAULT_MAX_BUCKETS` (100 000), failing closed with a logical-class error
past that; raise it with `with_max_buckets` or drop it with `without_max_buckets`.

```rust
use std::time::Duration;
use cratestack_axum::ratelimit::{RateLimitBucketBudget, UnverifiedAuthPolicy};

let layer = RateLimitLayer::new(store, RateLimitConfig::new(100, 10.0))
    // tune the caps / window
    .with_bucket_budget(RateLimitBucketBudget::default().max_distinct_per_peer(32))
    // or key unverified traffic on the peer only — strictly stronger, at the
    // cost of collapsing everyone behind one NAT egress into one bucket
    .with_unverified_auth_policy(UnverifiedAuthPolicy::Ignore);
```

**Not bounded**, stated plainly: distinct peers (a botnet), a third-party `RateLimitStore` that does
not implement `consume_bounded` (the layer logs a throttled `WARN` and behaves exactly as before),
Redis Cluster, and distinct hosts sharing one routable IPv6 /64. A `with_key_fn` override carries no budget —
bounding a key function the layer cannot see is the consumer's job. Full write-up:
`docs/design/ratelimit-bucket-cardinality.md`.

## When the store itself fails

A failure of the backing store is not treated like a caller who is over budget — but *which* failure
matters, and the split is deliberate:

- **Transport-class** (the socket broke, Redis is unreachable, the lookup timed out): the layer logs
  a `WARN` and lets the request through unthrottled. Nothing a caller sent caused it, nobody in the
  request path can fix it, and it self-heals — so the limiter degrades to unlimited rather than
  taking every rate-limited route down at once.
- **Everything else** (`OOM`, `NOPERM`, a poisoned mutex, a malformed reply): refused, under every
  policy. These are reachable-and-refusing, do not self-heal, and can be *caller-induced* — the
  default key function hashes an unvalidated `Authorization` header, so rotating it mints one Redis
  key per request until the instance reaches `maxmemory`. Serving through that would be a global
  limiter bypass available to anyone.

Key derivation itself stays fail-closed for the same reason: its inputs are caller-controlled.

One `consume` is also bounded in wall-clock — `with_store_timeout(Duration)`, default 500ms, covering
the first attempt and any backend-internal retry as a single budget. Without it, "degrade to
unlimited" means "wait out the driver's reconnect cycle first", which was measured at nineteen
seconds per request.

Deployments where the limiter is a security control (a paywall, a brute-force guard) want even
transport failures to refuse, and must say so:

```rust
use cratestack_axum::ratelimit::StoreErrorPolicy;

let app = router.layer(
    RateLimitLayer::new(store, RateLimitConfig::new(100, 10.0))
        .with_store_error_policy(StoreErrorPolicy::Deny),
);
```

Every response the layer emits itself — the `429`, an identity refusal, a `Deny`d store failure —
carries the framework error envelope, content-negotiated from `Accept` exactly like a handler
response, so generated clients decode a typed code. The same is true of `IdempotencyLayer`.

## Honoring `@no_rate_limit` (schemas declaring `extension rate_limit { }`)

The wiring above rate-limits every request equally — a procedure marked `@no_rate_limit` in your schema is **not** exempt unless you also tell the layer which op each request is — a `should_rate_limit_fn` filter or (since #877) an op resolver, both reading the generated descriptors. `RateLimitLayer` is never auto-wired by codegen (see `rate_limit_extension.rs`'s header comment: that machinery is assembled entirely imperatively by the consuming app), so this is opt-in:

```rust
use cratestack_axum::ratelimit::{
    InMemoryRateLimitStore, RateLimitConfig, RateLimitLayer,
    build_rpc_ops_filter, build_rest_ops_filter,
};

// `transport rpc` schemas: filter keys off the `/rpc/{op_id}` path against
// the generated `OPS` slice.
let app = router.layer(
    RateLimitLayer::new(store.clone(), RateLimitConfig::new(100, 10.0))
        .with_should_rate_limit_fn(build_rpc_ops_filter(cratestack_schema::axum::OPS)),
);

// REST-transport schemas: filter keys off `axum::extract::MatchedPath`
// against the generated `ROUTE_TRANSPORTS` slice. Either `.layer(..)` or
// `.route_layer(..)` populates `MatchedPath` correctly; the only
// difference is that `.layer(..)` also wraps 404s (so they count against
// the budget) while `.route_layer(..)` skips them — see the filter's
// rustdoc for the full tradeoff.
let app = router.route_layer(
    RateLimitLayer::new(store, RateLimitConfig::new(100, 10.0))
        .with_should_rate_limit_fn(build_rest_ops_filter(cratestack_schema::axum::ROUTE_TRANSPORTS)),
);
```

Both filters fail closed: a lookup miss (unknown op, unmatched route, non-RPC path) always rate-limits rather than exempts. `POST /rpc/batch` is a known exception — it is always rate-limited wholesale, because the filter runs before the batch body is decoded and can't see the individual ops inside it; see `build_rpc_ops_filter`'s rustdoc.

**Under `Router::nest`, use a resolver instead of a filter.** Both filters compare against the path the schema declares, so behind `.nest("/api", router)` every lookup misses and `@no_rate_limit` is silently inert (safe — a miss rate-limits — but inert). Since ADR 0015 slice 2 the layer accepts the same op resolvers `IdempotencyLayer` does, including the prefixed ones:

```rust
use cratestack_axum::idempotency::build_rpc_op_resolver_with_prefix;

let app = Router::new().nest("/api", router).layer(
    RateLimitLayer::new(store, RateLimitConfig::new(100, 10.0))
        .with_op_resolver(build_rpc_op_resolver_with_prefix("/api", cratestack_schema::axum::OPS)),
);
```

Call the same builder once per layer — `IdempotencyLayer::with_op_resolver` and `RateLimitLayer::with_op_resolver` each take their own instance (the builders return an opaque `impl Fn`, which is not `Clone`), and both run the same lookup code. `with_op_resolver` and `with_should_rate_limit_fn` replace each other; install one. The decision itself is made by `cratestack_exec::OpExecutor::admit_rate_limit`; this layer derives the bucket key, bounds the lookup, applies the store-error policy and renders the response.

## Subscriptions

SSE subscription opens (`/rpc/subscribe/{op}`, `GET /<plural>/$subscribe`, `GET /$procs/<name>`)
are ordinary requests, so the layer above already charges each open once. WebSocket and
WebTransport sessions never pass through it, so give their configs a limiter built on the same
store, bucket, `StoreErrorPolicy` and lookup timeout:

```rust
let layer = RateLimitLayer::new(store, RateLimitConfig::new(100, 10.0));
let ws = WebSocketConfig::new().rate_limit(layer.for_subscriptions());
// WebTransportConfig::new(..).rate_limit(layer.for_subscriptions()) likewise.
```

One token per `Request` (per WebTransport stream), keyed `princ:<sha256>` of the session's principal
key, else `ip:<peer>` (IPv6 /64); an anonymous WebSocket served without
`into_make_service_with_connect_info` is refused `failed_precondition`, the same rule as the 412
above. A refusal is an `err` frame, `resource_exhausted` with `details.retry_after_secs`, and the
session stays open. Subscription ops cannot be `@no_rate_limit`. A WebSocket router merged under
`.layer(RateLimitLayer)` also pays one token for its upgrade, and a browser upgrade without
`ConnectInfo` gets 412. `SubscriptionRateLimiter::new(store, config)` builds one without a layer.
Not breaking: without `.rate_limit(..)`, WebSocket and WebTransport opens are unlimited.

## Related

- [`cratestack-axum` README](../crates/cratestack-axum/README.md#rate-limiting)
- [How idempotency works](idempotency.md)
- [How the trusted proxy sets the audit client IP](trusted-proxy.md)
