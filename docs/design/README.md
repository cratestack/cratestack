# Design notes

The design notes of this folder moved to the maintainers' private context repository on
2026-12-03. They keep their file names there, under `projects/cratestack/design/`. A code comment
that cites `docs/design/<name>.md` means the note of that name in the table below.

What the design notes decided is summarised in public in [the architecture](../architecture/README.md),
and the decisions are listed in [arc42 section 9](../architecture/09-architecture-decisions.md).

| Note | Subject |
|---|---|
| `boot-surface.md` | A Spring-Boot-shaped application surface — spike |
| `compact-wire-keys.md` | Compact wire keys: integer field keys selected by the op contract |
| `composite-primary-keys.md` | Composite primary keys (`@@id([...])`) — design + phased plan |
| `computed-fields.md` | Computed fields (`@computed`) — resolver-backed response-time fields |
| `cursor-pagination.md` | Cursor (keyset) pagination (cratestack#1304) |
| `decimal-backend-additivity.md` | Decimal-backend feature additivity (cratestack#505) |
| `declarative-custom-query.md` | Declarative, parameterized custom query in `.cstack` — spike |
| `default-functions.md` | Function-shaped `@default(...)` values |
| `enum-ordinals.md` | Explicit enum ordinals: a compact, append-only enum encoding |
| `extensions.md` | Extensions — a declarative surface for opt-in framework capabilities |
| `idempotency-rate-limit-declarative-surface.md` | Idempotency & rate limiting on the declarative surface — decision |
| `int-and-bigint.md` | `Int` and `BigInt`: 32-bit and 64-bit integers on every surface |
| `layering.md` | Layering — names for the strata CrateStack already has |
| `mcp-security-test-plan.md` | MCP operator: security test plan |
| `migrate-baseline.md` | Migration baselining against an existing live schema — design spike |
| `msrv-declaration.md` | Msrv declaration |
| `multi-file-schemas.md` | Multi-file schemas: `part` / `part of` to split, `import` to share |
| `no-database-mode.md` | `datasource none` — a procedures-only server mode with no database |
| `prepared-idempotent-calls.md` | Prepared idempotent calls |
| `procedure-isolation.md` | Enforcing `@isolation` on procedures |
| `ratelimit-bucket-cardinality.md` | Design: bounding the rate-limit bucket keyspace (cratestack#871) |
| `redis-store-connection-reuse.md` | Redis store connection reuse — decision |
| `request-response-size-bounds.md` | Design proposal for #413 — request/response size bounds (revised) |
| `route-suppression.md` | Route suppression across REST, RPC and generated clients — spike |
| `rpc-batching-coalescing-model.md` | RPC request batching/coalescing — transport-agnostic model |
| `rpc-transport.md` | RPC transport — v1 design |
| `semantic-bulk-operations.md` | Semantic bulk model operations — should `*_many` reach the wire? |
| `sqlx-0.9-upgrade.md` | Upgrading sqlx 0.8.6 → 0.9 — investigation |
| `storage-name-mapping.md` | `@@map` / `@map`: storage-only table and column names (cratestack#1375) |
| `streaming-rpc-links.md` | Streaming RPC links — spike |
| `subscriptions-websocket.md` | Subscriptions: a WebSocket binding, subscription procedures, and multi-replica delivery |
| `sync-engine.md` | Offline sync engine |
| `trusted-proxy-client-ip.md` | Trusted proxy client ip |
| `ts-cose-signed-mode.md` | COSE signed mode for the TypeScript clients |
| `wiremock-stubs.md` | WireMock stub generation from `.cstack` schemas |
