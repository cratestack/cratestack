# How the trusted proxy sets the audit client IP

`cratestack-axum` reads `Forwarded` and `X-Forwarded-For` only from a proxy you trust. This page explains the allowlist, and how the idempotency and rate-limit layers pick a caller's fingerprint. Setup of the rest of the crate: [the `cratestack-axum` README](../crates/cratestack-axum/README.md).

## Trusted Proxy / Audit `client_ip`

`Forwarded`/`X-Forwarded-For` are client-suppliable headers. Without a trusted-proxy
allowlist, a direct client can forge the value recorded as the audit `client_ip` (#415).
`enrich_context_from_headers` — called from every generated dispatch function — now
takes the trusted-proxy configuration and the verified socket peer explicitly:

```rust
pub fn enrich_context_from_headers(
    ctx: cratestack_core::CratestackContext,
    headers: &axum::http::HeaderMap,
    trusted_proxy: Option<&cratestack_axum::TrustedProxyConfig>,
    peer: Option<std::net::SocketAddr>,
) -> cratestack_core::CratestackContext;
```

Generated routers resolve both arguments per-request from an `Option<axum::Extension<TrustedProxyConfig>>`
and an `Option<axum::extract::ConnectInfo<SocketAddr>>` — nothing to call yourself. Two things
the consumer supplies at bootstrap:

```rust
use std::net::SocketAddr;
use cratestack_axum::TrustedProxyConfig;

// Trust a single reverse proxy (or CIDR range) and honor one hop of
// Forwarded/X-Forwarded-For from it. Omit the `.layer(...)` entirely (or
// use `TrustedProxyConfig::none()`) to never trust these headers at all.
let app = router
    .layer(axum::Extension(
        TrustedProxyConfig::trusting(["10.0.0.5".parse::<std::net::IpAddr>()?.into()])
            .max_hops(1),
    ));

// Required for `ConnectInfo<SocketAddr>` — and therefore the trusted-proxy
// peer check, plus the idempotency/rate-limit `ConnectInfo` fallback below
// — to be populated at all:
let listener = tokio::net::TcpListener::bind(addr).await?;
axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await?;
```

**Safe default:** with no `Extension<TrustedProxyConfig>` applied, headers are never
consulted; `client_ip` is the verified socket peer address if `ConnectInfo` is available,
or omitted entirely if it isn't. This is a deliberate migration note, not just a technical
default — **deployments that rely on `Forwarded`/`X-Forwarded-For` being recorded as audit
`client_ip` must add both of the above after upgrading**, or `client_ip` silently becomes
`None`/the proxy's own address instead of the client's.

**Hop count is right-to-left.** `max_hops` walks in from the *right* end of the chain (the
end nearest the trusted proxy), not the left — the left end is exactly the part an
untrusted client controls. `max_hops(2)` trusts a two-hop chain (e.g. CDN + load balancer,
both in the allowlist); `max_hops(0)` (or an absent `Extension`) never trusts headers at all.

**Only one header is ever honored — `X-Forwarded-For` by default.** RFC 7239 `Forwarded` and
the legacy `X-Forwarded-For` are alternatives, not complements: a real reverse proxy (nginx,
an AWS ALB, HAProxy's defaults) emits one or the other, never both meaningfully. Trusting
whichever one happens to be present would let an attacker who knows a deployment trusts XFF
bypass the entire check just by sending `Forwarded` instead — so exactly one is ever
inspected. Call `.forwarded_header(cratestack_axum::ForwardedHeader::Forwarded)` on the config
only if the deployment's own proxy is actually configured to emit RFC 7239 `Forwarded`
instead of `X-Forwarded-For`.

**The selected hop is validated as a real IP address before being recorded** — a port suffix
(`1.2.3.4:5678`) or bracketed-IPv6-with-port (`[::1]:8080`) is normalized; a malformed or
spoofed string is never recorded, falling back to the verified peer address instead.

**A `TrustedProxyConfig` with no peer is flagged.** If the config is applied but
`ConnectInfo<SocketAddr>` never arrives (the `into_make_service_with_connect_info` wiring
above is missing, or was applied to a different router than the one handling this request), a
`tracing::warn!` fires once per process — that combination always means `client_ip` is
silently `None` on every request.

See [`docs/design/trusted-proxy-client-ip.md`](design/README.md)
for the full design and decision record.

### Idempotency/rate-limit fingerprint fallback (#416)

`IdempotencyLayer`/`RateLimitLayer`'s default principal fingerprint already falls back to
`ConnectInfo<SocketAddr>` when `Authorization` is absent (rather than a shared `"anonymous"`
bucket) — but that fallback only ever engages when the server is actually served through
`into_make_service_with_connect_info::<SocketAddr>()`, per the snippet above. Without it,
every caller without an `Authorization` header still collapses onto one shared bucket.

Both defaults check a `VerifiedPrincipal` request extension first (a `princ:` key; the
idempotency layer since cratestack#1006), which the envelope layer above inserts for every
verified request, so signed traffic needs neither fallback.

## Related

- [`cratestack-axum` README](../crates/cratestack-axum/README.md#trusted-proxy-and-the-audit-client_ip)
- [How rate limiting works](rate-limiting.md)
- [How idempotency works](idempotency.md)
