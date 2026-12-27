# 5. Building block view

CrateStack is a Cargo workspace of crates, plus npm and Dart packages and a VS Code extension.
The crates fall into layers: the parser reads a schema, the macros generate code, and the
runtimes and clients run it. The four facades a consumer depends on are in
[how the facades work](../facades.md).

```mermaid
flowchart LR
  parser["cratestack-parser<br/>[Crate]<br/>Parses and checks .cstack"]
  shared["cratestack-core, -policy, -sql<br/>[Crates]<br/>Shared metadata, policies, SQL primitives"]
  macros["cratestack-macros<br/>[Crate]<br/>All compile-time generation"]
  runtimes["Backend runtimes<br/>[Crates: -sqlx, -rusqlite, -axum, -redis]<br/>Run the generated code"]
  clients["Clients<br/>[Crates: -client-rust, -dart, -typescript, -flutter]<br/>Call a service"]
  facades["Facades<br/>[Crates: -pg, -api, -sqlite, -client]<br/>What a consumer depends on"]
  parser --> shared --> macros
  macros --> runtimes
  macros --> clients
  facades -->|re-export| macros
```

The layers and their direction are a decision (ADRs 0011 and 0014, in
[section 9](09-architecture-decisions.md)); `.ci/layer-direction-check.sh` checks the direction
against `docs/adr/layers.toml`.

## Crate layering

The dependency flow is roughly: **parser → core/policy/sql → macros → backend runtimes / clients**.

- `cratestack-parser` — `.cstack` parser + semantic checker (chumsky-based).
- `cratestack-core` — shared metadata, auth context, codec, error/envelope types, transport descriptors.
- `cratestack-policy` — canonical policy literals, predicates, procedure-policy evaluation.
- `cratestack-sql` — dialect-agnostic SQL primitives shared by both backends.
- `cratestack-macros` — **the codegen heart.** All compile-time generation lives here, organized by
  concern: `include/` (the three entry macros + server collectors), `model/`, `procedure/`, `view/`,
  `relation/`, `policy/`, `transport/` (REST vs RPC dispatch), `axum/`, `client/` (rust/dart/ts, rest/rpc).
- Backend runtimes: `cratestack-sqlx` (Postgres), `cratestack-rusqlite` (embedded), `cratestack-axum`
  (route integration), `cratestack-redis` (server idempotency/rate-limit stores), and the
  subscription bindings `cratestack-webtransport` (HTTP/3) and `cratestack-websocket` (axum `ws`),
  which share `cratestack_core::subscription_wire`.
- Clients: `cratestack-client-rust`, `-dart`, `-typescript`, `-flutter`, plus client state stores
  (`-store-sqlite`, `-store-redis`).
- Codecs: `cratestack-codec-cbor` (default wire format), `cratestack-codec-json`, and
  `cratestack-codec-packed` (values by position, behind `transport rpc packed`).
- Native bindings: `cratestack-cbor-napi` — napi-rs Node addon wrapping `cratestack-codec-cbor` for
  `@cratestack/cbor-node` (`packages/cratestack-cbor-node`, issue #286). `publish = false` (ships
  only as a compiled `.node` addon inside the npm package, never as a Cargo dependency).
  `cratestack-cbor-wasm` — wasm-bindgen bindings for browser JavaScript, compiled to `@cratestack/cbor-web`
  (`packages/cratestack-cbor-web`). `publish = false` (cdylib-only with no rlib; nothing could `cargo add`
  it usefully). `cratestack-studio-ui` — Leptos+Trunk web UI, excluded from the workspace to avoid forcing
  developers onto the wasm32 toolchain. `publish = false` (not a dependency, just a bundled web asset).
- Execution, auth and service batteries: `cratestack-exec` (L3 `OpExecutor`, the transport-neutral middle of
  an operation), `cratestack-auth` (SigV4-style Ed25519 request signing, SD-JWT id tokens, JWKS resolution),
  `cratestack-auth-conformance` (the `AuthProvider` conformance kit, a dev-dependency of provider tests),
  `cratestack-cose` (COSE_Mac0 / COSE_Sign1 envelope over the CBOR codec's bytes, ADR 0006),
  `cratestack-service` (service-bootstrap batteries: env-driven `ServiceConfig`, `/healthz`, tracing init),
  `cratestack-catalog` (RFC 9727 `/.well-known/api-catalog`: a checked config section, the linkset built once with
  its ETag; axum route behind its default-on `axum` feature, reached through the facades' `catalog` feature),
  `cratestack-outbox` (transactional outbox over the caller's own Postgres transaction, no schema macro), and
  `cratestack-sync` (experimental offline sync engine, ADR 0020 — `publish = false` prototype).
- Agent binding: `cratestack-mcp` — serves `@mcp(tool)` procedures and `@@mcp(resource)` models to agents
  over MCP; reached through the `mcp` feature of `cratestack-pg`/`cratestack-api`, never depended on directly.
- Tooling: `cratestack-mock-wiremock` (WireMock stubs derived from a schema's procedures/models),
  `cratestack-cli`, `cratestack-lsp` (tower-lsp-server LSP for `.cstack`), `cratestack-migrate`,
  `cratestack-studio` (+ `-studio-ui` wasm app — see below).

## Workspace Structure

- `crates/cratestack-*` — framework libraries
- `examples/*` — runnable examples (see `examples/README.md`)
- `packages/cratestack-vscode` — VS Code extension (pnpm)
- `crates/cratestack-studio-ui` — **excluded** from workspace to avoid forcing wasm32 toolchain on all devs
