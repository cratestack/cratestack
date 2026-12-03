# How the facades work

A crate picks one facade crate and one entry macro, by what the crate is. The facades are disjoint, so a build links only what its shape needs. The building blocks behind them: [arc42 section 5](architecture/05-building-block-view.md).

## Pick your facade

All four expose their library as `cratestack`, so you select one with Cargo's
`package =` rename and your code reads the same either way.

| You're building | Dependency | Entry macro |
| --- | --- | --- |
| An HTTP service that owns a Postgres database | `cratestack = { package = "cratestack-pg", version = "0.19" }` | `include_server_schema!("schema.cstack", db = Postgres)` |
| A procedures-only service with no database at all | `cratestack = { package = "cratestack-api", version = "0.19" }` | `include_server_schema!("schema.cstack", db = None)` |
| A mobile / desktop / browser app with a local SQLite | `cratestack = { package = "cratestack-sqlite", version = "0.19" }` | `include_embedded_schema!("schema.cstack")` |
| A crate that only *calls* a CrateStack service | `cratestack = { package = "cratestack-client", version = "0.19" }` | `include_client_schema!("../schemas/billing.cstack")` |

**Pick exactly one per crate.** The macros are strictly disjoint by design and
the split is enforced by CI, not just documented:

- `cratestack-pg` does not pull `libsqlite3-sys`, so it coexists with the
  official `sqlx` umbrella without `links = "sqlite3"` collisions.
- `cratestack-api` has no `cratestack-sqlx` dependency under any feature gate.
- `cratestack-client` has no `cratestack-axum` — and therefore no `axum` —
  in its graph under default features. (`tower`/`hyper`/`tower-http` are
  there, through `reqwest`, the HTTP client the runtime builds on.)

The `facade-disjointness` CI job proves the last two with a real `cargo tree` over
[`examples/client-only-verification`](../examples/client-only-verification) and
[`examples/no-database-verification`](../examples/no-database-verification).

## The three-macro / role model (the central idea)

One `.cstack` schema, three mutually-exclusive entry macros — **pick one per consuming crate** based on
what that crate *is*:

- `include_server_schema!("schema.cstack", db = Postgres)` — sqlx + axum + procedures + events; owns a
  Postgres DB. (`db = Postgres` is currently the only value; the parser is wired so future backends are
  non-breaking at existing call sites.)
- `include_embedded_schema!("schema.cstack")` — rusqlite only, sync, **no policy enforcement**. Compiles
  to native *and* `wasm32-unknown-unknown` (browser/OPFS via `sqlite-wasm-rs`) from the same source.
- `include_client_schema!("schema.cstack")` — HTTP client stubs only; treats another service's schema as
  a contract, owns no DB.

## Four disjoint facades

As of 0.4.2 the umbrella crate is split into facades consumers select via Cargo's `package =` rename —
a fourth (`cratestack-client`) was added by cratestack#490:

- `cratestack = { package = "cratestack-pg" }` — Postgres + Axum + Rust client runtime; for
  `include_server_schema!("...", db = Postgres)` schemas. Does **not** pull `libsqlite3-sys`, so it
  coexists with the official `sqlx` umbrella without `links = "sqlite3"` clashes.
- `cratestack = { package = "cratestack-api" }` — Axum HTTP bindings + Rust client runtime, with no
  database backend at all; for `include_server_schema!("...", db = None)` procedures-only services. No
  `cratestack-sqlx` dependency under any feature gate. Switch to `cratestack-pg` the moment the schema
  needs even one `model` (forbidden in `db = None` schemas at parse time).
- `cratestack = { package = "cratestack-sqlite" }` — rusqlite (native + wasm) + shared surface; for
  `include_embedded_schema!` on both native and `wasm32-unknown-unknown` targets.
- `cratestack = { package = "cratestack-client" }` — pure HTTP-client SDK facade; re-exports **only**
  `include_client_schema!` (not the other two entry macros) plus the generated Rust client runtime and
  the handful of type re-exports client codegen references. `cratestack-axum` — and therefore
  `axum` — is structurally absent from its dependency graph under its default features (proved by
  `examples/client-only-verification`'s `cargo tree`, re-run by CI's `facade-disjointness` job).
  `tower`/`hyper`/`tower-http` *are* in that graph, through `reqwest`, the HTTP client the runtime
  builds on; the CI job deliberately asserts only `axum` absent.

**Hard rule (enforced by convention, watch for regressions):** the macro split must stay strictly
disjoint. `include_server_schema!(db = Postgres)` emits sqlx-only code; `include_server_schema!(db = None)`
emits axum-only code with no DB machinery at all; `include_embedded_schema!` emits rusqlite-only code;
`include_client_schema!` emits axum-free client code. No cross-backend impls leak between the four paths.

## Schema Macros

- `include_server_schema!("path.cstack", db = Postgres)` — sqlx + axum + generated routes + auth + events
- `include_embedded_schema!("path.cstack")` — rusqlite (sync, no tokio, no policies), compiles to native + wasm32
- `include_client_schema!("path.cstack")` — generated client types + reqwest runtime, no DB

## Key Patterns

- `[lib] name = "cratestack"` in all four facades (`cratestack-pg`, `cratestack-api`, `cratestack-sqlite`, `cratestack-client`) allows integration tests to resolve `::cratestack::*` paths directly
- `@@materialized` views only on server backend — macro hard-errors on embedded
- Policies (`@@allow`/`@@deny`) are enforced server-side only; embedded backend doesn't gate access

## Related

- [What a schema generates](generated-surface.md)
- [Building block view](architecture/05-building-block-view.md)
- [How the decimal backends work](decimal-backends.md)
