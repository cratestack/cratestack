# cratestack-core

Core types, traits, and error handling shared across the CrateStack workspace.

## Overview

`cratestack-core` provides the foundational types that the rest of the workspace depends on:

- **Error handling**: `CratestackError` with HTTP status mapping and operator vs. public message split
- **Auth context**: `CratestackContext`, `PrincipalContext`, `CratestackAuthIdentity`, `AuthProvider`
- **Schema AST**: `Schema`, `Model`, `Field`, `Procedure`, `MixinDecl`, `TypeDecl`, `EnumDecl`
- **Audit**: `AuditEvent`, `AuditOperation`, `AuditActor`, `AuditSink`, `NoopAuditSink`, `MulticastAuditSink`
- **Key and replay primitives** (back the COSE envelope in `cratestack-cose`; the HS256 envelope was removed in 0.20.0): `KeyProvider`, `StaticKeyProvider`, `NonceStore`, `InMemoryNonceStore`
- **Codec/envelope traits**: `CratestackCodec`; the async signing seam `CratestackEnvelope` with its `Binding` (the COSE external-AAD inputs), `BodyShape`, `PathParams`, the provisional `StreamSealer`/`StreamOpener`, and the zero-cost `NoEnvelope` (ADR 0006)
- **Event bus**: `CratestackEventBus`, `ModelEvent<T>`, `ModelEventKind`, `CratestackEventEnvelope`
- **Transaction isolation**: `TransactionIsolation`
- **Decimal scalar**: `Decimal` (compile-time backend)
- **BigInt scalar**: `BigInt`, a `Copy` newtype over `i64` that travels as a canonical decimal string on every codec (see below)
- **Validators**: `validate_length`, `validate_range_i64`, `validate_range_decimal`, `validate_email`, `validate_uri`, `validate_iso4217`

## Installation

```toml
[dependencies]
cratestack-core = "0.19"
```

Either or both of `decimal-rust-decimal` (`Copy`, fixed 96-bit precision) and `decimal-bigdecimal` (arbitrary precision, heap-allocated, not `Copy`) may be selected — as of cratestack#505 Direction 2, they are **not** mutually exclusive. Each exposes its concrete type under its own name, `RustDecimal`/`BigDecimal`, independently of the other. The legacy `Decimal` alias (still exported for hand-written code) only exists when *exactly one* is selected — same treatment as selecting neither (cratestack#521): rather than pick one silently, an ambiguous or absent name simply isn't exported, and code that tries to use it gets rustc's own "cannot find type `Decimal`" instead of a clearer message from this crate. Generated code (`cratestack-macros`) never uses the bare alias — a schema picks its concrete backend via the `decimal = RustDecimal | BigDecimal` argument on its `include_*_schema!` macro call, not a Cargo feature, so two schemas in the same build can each get the backend they asked for.

**This closes what used to be a graph-wide invariant (cratestack#505):** previously, "selecting both is a compile error" wasn't something *your* `Cargo.toml` alone controlled — Cargo features are additive and unify across a whole dependency graph, so two independent dependents that each picked a different backend, both individually well-formed, could force that error into a combined build that neither one could fix on its own. See `crates/cratestack-core/src/decimal.rs`'s module doc and `docs/design/decimal-backend-additivity.md` for the full detail, including why `SqlValue::Decimal` (`cratestack-sql`) needed to stop naming one fixed concrete type too.

## `BigInt`

`cratestack::BigInt` is the schema's 64-bit integer scalar (`totalE8 BigInt`). It is a `Copy` newtype over `i64`, not an arbitrary-precision integer.

```rust
use cratestack_core::BigInt;

let amount = BigInt::new(9_007_199_254_740_993);
assert_eq!(amount.get(), 9_007_199_254_740_993);
assert_eq!(amount.to_string(), "9007199254740993");
assert_eq!("-1".parse::<BigInt>(), Ok(BigInt::new(-1)));
assert_eq!(BigInt::MAX.checked_add(BigInt::new(1)), None);
assert_eq!(serde_json::to_string(&amount).unwrap(), "\"9007199254740993\"");
```

- **Wire form.** A canonical decimal string on every codec: `0`, or an optional `-`, a non-zero digit and up to 18 more digits, inside `i64`. JSON writes a JSON string; CBOR writes a text string (major type 3), never an integer or a bignum tag. Nothing else is accepted back: a JSON number, a CBOR integer, CBOR tags 2 and 3, `+5`, `007`, `-0`, `" 1"` and anything outside `i64` are refused. A decode error names the field in its operator-only `detail()` (`amountE8: invalid type ...`), while the public message stays `invalid request payload`.
- **Arithmetic.** `checked_add`, `checked_sub` and `checked_mul` only, each returning `Option<BigInt>`. No operator impls and no `Deref`, so a call site that still expects `i64` is a compile error.
- **Optional driver impls.** The `sqlx-postgres` feature adds sqlx `Type`, `Encode`, `Decode` and `PgHasArrayType` (as `INT8`), and the `rusqlite` feature adds `ToSql` and `FromSql`. Both are off by default and are enabled by the backend runtime that needs them (`cratestack-sqlx`, `cratestack-rusqlite`), so `cratestack-api` and `cratestack-client` stay free of sqlx and `cratestack-pg` stays free of `libsqlite3-sys`. A `BigInt @id` or foreign key needs them: the orphan rule lets only this crate or the driver implement them.

See [ADR 0019](../../docs/architecture/09-architecture-decisions.md) for the decision.

## Error Handling

`CratestackError` returns a safe public message to clients while keeping operator-only detail for tracing.

```rust
use cratestack_core::CratestackError;
use http::StatusCode;

let err = CratestackError::BadRequest("missing query parameter".to_owned());
assert_eq!(err.status_code(), StatusCode::BAD_REQUEST);
assert_eq!(err.public_message(), "missing query parameter");

// 5xx variants return a fixed canned public message; the inner string flows to `detail` only.
let err = CratestackError::Database("connection refused".to_owned());
assert_eq!(err.public_message(), "internal error");
assert_eq!(err.detail(), Some("connection refused"));
```

Variants: `BadRequest`, `NotAcceptable`, `Unauthorized`, `UnsupportedMediaType`, `Forbidden`, `NotFound`, `Conflict`, `ConflictTyped`, `Validation`, `PreconditionFailed`, `Codec`, `Database`, `DatabaseTyped`, `Internal`, `Unavailable`. The codec/database/internal variants are 5xx-mapped; `Unavailable` is 503. `CratestackError` is `#[non_exhaustive]`, so downstream matches must include a wildcard arm.

`DatabaseTyped` carries a `DbErrorInfo { detail, sqlstate, constraint }` and is produced by `cratestack_sqlx::cratestack_error_from_sqlx` at sqlx call sites. Use `err.db_sqlstate()`, `err.db_constraint()`, `err.db_table()`, `err.db_column()` and `err.db_schema()` to inspect the typed fields instead of substring-matching the stringified detail. `Display` and `Debug` are redacted (SQLSTATE, constraint and table only): the driver's message, which can quote row values, is reachable only through `err.db_message()` / `err.detail()`.

## Auth Context

`CratestackContext` carries the authenticated principal and arbitrary host-provided extensions.

```rust
use cratestack_core::{CratestackContext, Value};

let ctx = CratestackContext::anonymous();

let ctx = CratestackContext::from_principal(Some(serde_json::json!({
    "id": "usr_123",
    "role": "admin",
    "tenant": { "id": "org_456" }
})))?;

assert_eq!(ctx.auth_field("id"), Some(&Value::String("usr_123".to_owned())));
assert_eq!(ctx.tenant_id(), Some("org_456"));
```

### AuthProvider

Host applications implement `AuthProvider` to resolve auth from HTTP requests:

```rust
use cratestack_core::{AuthProvider, CratestackContext, CratestackError, RequestContext};

#[derive(Clone)]
struct MyAuthProvider;

impl AuthProvider for MyAuthProvider {
    type Error = CratestackError;

    async fn authenticate(&self, request: &RequestContext<'_>) -> Result<CratestackContext, Self::Error> {
        let token = request.headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| CratestackError::Unauthorized("missing token".to_owned()))?;
        // Validate and project into CratestackContext...
        Ok(CratestackContext::anonymous())
    }
}
```

`AuthProvider` is also implemented blanket for any `Fn(&HeaderMap) -> Result<CratestackContext, E>` closure.

## Audit Events

```rust
use cratestack_core::{AuditEvent, AuditOperation, AuditActor};
use cratestack_core::DateTime;

let event = AuditEvent {
    event_id: uuid::Uuid::new_v4(),
    schema_name: "banking".to_owned(),
    model: "Account".to_owned(),
    operation: AuditOperation::Update,
    primary_key: serde_json::json!({"id": "acc_123"}),
    actor: AuditActor {
        id: Some("usr_456".to_owned()),
        claims: Default::default(),
        ip: Some("192.168.1.1".to_owned()),
    },
    tenant: None,
    before: Some(serde_json::json!({"balance": 1000})),
    after: Some(serde_json::json!({"balance": 900})),
    request_id: Some("trace-abc".to_owned()),
    occurred_at: DateTime::now(),
};
```

`AuditSink` is an async trait. The bundled implementations are `NoopAuditSink` and `MulticastAuditSink`. The in-database table written by `cratestack-sqlx` is treated as the canonical record; sinks are best-effort projections.

## Decimal Backend

```toml
[dependencies]
cratestack-core = { version = "0.19", default-features = false, features = ["decimal-rust-decimal"] }
# or: features = ["decimal-bigdecimal"]
```

```rust
use cratestack_core::Decimal;

let amount: Decimal = "123.45".parse()?;
```

Both backends implement `Clone`, `Debug`, `Display`, `FromStr`, `PartialEq`, `PartialOrd`, `Ord`, `Eq`, `Hash`, and `Default`, so generated code and downstream crates never branch on which one is active. The one difference that *does* leak through: `rust_decimal::Decimal` is `Copy`, `bigdecimal::BigDecimal` is not (it heap-allocates) — code holding a `Decimal` by value needs `.clone()` where it used to rely on an implicit copy.

### ⚠️ Cross-backend wire compatibility — a real deployment constraint, not a footnote

For **ordinary** values (anything within `rust_decimal`'s ~28-29 significant-digit capacity), the CBOR and JSON wire bytes produced by the two backends are **byte-identical** — a `decimal-bigdecimal` server and a `decimal-rust-decimal` peer interoperate transparently as long as every value stays in range. Verified: `serde_json::to_string` of `BigDecimal::from_str("123.45")` and `rust_decimal::Decimal::from_str("123.45")` both produce `"123.45"`.

**Past that range, they do not.** `bigdecimal::BigDecimal`'s `Display`/serde output switches to scientific notation once the value's scale exceeds a threshold — e.g. `BigDecimal::from_str("0.00000000000000000000000000001")` (1e-29, one order of magnitude past what `rust_decimal` can represent) serializes as the string `"1E-29"`. `rust_decimal::Decimal::from_str("1E-29")` on the receiving end returns `Err(ScaleExceedsMaximumPrecision(29))` — it does not silently round or truncate, it hard-fails to decode.

**Still a hard failure between two `decimal-rust-decimal` peers** — that backend's own `Decimal::from_str` never accepts scientific notation, so a `decimal-rust-decimal` server that (mistakenly, or via a hand-rolled client) receives `"1E-29"` fails to decode it, and a `decimal-rust-decimal` *client* talking to a `decimal-bigdecimal` server hits the same wall on the way in. Nothing in this crate changes that; it is a real constraint on the Rust-to-Rust wire format, not a client-generation gap.

**cratestack#498/#499 (generated clients):** the shipped Dart and TypeScript client SDKs (`cratestack-client-dart`, `cratestack-client-typescript`) used to only ever treat `Decimal` as an opaque wire-format string, which made the scientific-vs-positional-notation split above a real, silent correctness hazard for any non-Rust client — the string form of the *same value* changed depending on which backend built the server, and neither SDK could parse, compare, or do arithmetic on it. As of the `Decimal`-type generator work (cratestack#498/#499, **breaking** — see each package's own migration note), both SDKs generate a real arbitrary-precision decimal type (`package:decimal` for Dart, `decimal.js` for TypeScript) that parses both notations into the identical value and always *re*-encodes in plain positional notation, so a `decimal-bigdecimal` server is now safe to pair with either generated client regardless of a value's magnitude — including a relation-embedded `Decimal` field, a procedure's own `Decimal`-bearing return type, and the TypeScript `swr` preset's decode path (Dart via the shared `fromWire`/`toWire` chokepoint every transport already used), all of which are real, executed round-trip test coverage now rather than declared-but-unrevived types. (gRPC/protobuf client generation described in this paragraph's original text was removed in 0.8.5 — see `docs/adr/0017-remove-grpc-protobuf.md`; cratestack#171/#173 were the tickets that *added* gRPC support, not the removal.)

## Transaction Isolation

```rust
use cratestack_core::TransactionIsolation;

let isolation = TransactionIsolation::parse("serializable")?;
assert_eq!(isolation.as_sql(), "SERIALIZABLE");
```

Accepts `read_committed` / `read committed`, `repeatable_read` / `repeatable read`, and `serializable`.

## Key and replay primitives

`KeyProvider` resolves signing keys by `kid`, and `NonceStore` records already-seen request nonces so replays are rejected. Production multi-replica deployments back the `NonceStore` with Redis so replay rejection holds cluster-wide. The HS256 envelope that used these was deprecated in 0.19.6 (cratestack#1018) and removed in 0.20.0 (cratestack#1357). COSE_Mac0 (`cratestack_cose::CoseEnvelope` in `CoseMode::Mac0`, ADR 0006) replaces it, loading keys from a `KeyProvider` through `cratestack_cose::KeyProviderMacKeys`.

## Envelope seam (ADR 0006)

`CratestackEnvelope` sits between the codec and the HTTP body (`HTTP body → envelope.open → codec.decode`). `seal`/`open` are async and take a `Binding`, the method, route (the `op_id` for RPC, the route template for REST), the matched REST path parameter values (`PathParams`, empty for RPC), query, schema SHA, payload media type and, for responses, the request digest and status. That binding becomes the COSE external AAD and is never sent. `open` records the key it verified with `CratestackContext::record_verified_signer`. `NoEnvelope` is the unsigned pass-through. It hands back the same `Bytes` without allocating and records nothing. No router calls the seam yet; the COSE implementation (`cratestack-cose`, cratestack#1005) and the router wiring (cratestack#1006) come next.

## See Also

- [Auth Provider guide](https://cratestack.dev/guides/auth-provider)
- [Audit Log guide](https://cratestack.dev/guides/audit-log)
- [Transaction Isolation guide](https://cratestack.dev/guides/transaction-isolation)
- [Validators guide](https://cratestack.dev/guides/validators)

## License

MIT
