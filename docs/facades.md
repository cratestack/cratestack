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
[`examples/client-only-verification`](examples/client-only-verification) and
[`examples/no-database-verification`](examples/no-database-verification).
