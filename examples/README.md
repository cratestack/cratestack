# CrateStack Examples

Runnable, end-to-end examples covering the three deployment shapes CrateStack supports as of 0.3.0. Each example is a self-contained Cargo workspace member with its own README, schema, and tests.

Two homes for examples in this repository:

- **`crates/cratestack-sqlite/examples/` and `crates/cratestack-pg/examples/`** — cargo-native examples that live inside the backend crate they exercise. Run via `cargo run --example <name> -p cratestack-sqlite` (or `-p cratestack-pg`). Use these when the example is small enough to fit one file and only needs that crate's dev-dependencies. Note the package is the **backend** crate, never `-p cratestack`: that name selects the documentation-only vitrine crate, which has no examples and no tests, so targeting it returns a false green rather than an error you'd notice.
- **`examples/`** (this directory) — standalone workspace members with their own `Cargo.toml`, dependencies, tests, and binary entry. Use these when the example needs its own dependency surface (`clap` for a CLI, dev-dependencies for mock servers, etc.) or when the example is itself a multi-file template.

Every example listed under the root `Cargo.toml`'s `[workspace] members` builds and tests under `cargo build --workspace --exclude embedded_flutter_native` / `cargo test --workspace --exclude embedded_flutter_native` (that crate needs uncommitted `flutter_rust_bridge` glue). The standalone workspaces in its `exclude` list — `mcp-operator`, `auth-pluggable` and the `*-verification` crates — are run from their own directories.

## Phase A — Pure Rust (shipped in this release)

| Example | Macro(s) | Shape |
|---|---|---|
| [`crates/cratestack-sqlite/examples/sqlite_quickstart.rs`](../crates/cratestack-sqlite/examples/sqlite_quickstart.rs) | `include_embedded_schema!` | Smallest embedded program — in-memory DB, one model, CRUD |
| [`crates/cratestack-sqlite/examples/sqlite_offline_first.rs`](../crates/cratestack-sqlite/examples/sqlite_offline_first.rs) | `include_embedded_schema!` | File-backed DB, two models, exact-precision `Decimal` |
| [`crates/cratestack-sqlite/examples/sqlite_ffi_dispatch.rs`](../crates/cratestack-sqlite/examples/sqlite_ffi_dispatch.rs) | `include_embedded_schema!` | JSON FFI envelope dispatcher you'd wrap with `flutter_rust_bridge` |
| [`crates/cratestack-pg/examples/server_basic.rs`](../crates/cratestack-pg/examples/server_basic.rs) | `include_server_schema!` | Postgres + axum router + procedure registry + host auth provider |
| [`embedded-cli/`](embedded-cli) | `include_embedded_schema!` | `clap`-driven note-taking CLI against a file-backed SQLite database |
| [`embedded-daemon/`](embedded-daemon) | `include_embedded_schema!` | Long-running tokio + `notify` daemon: debounces filesystem events, persists through `spawn_blocking`. The canonical "async I/O on the outside, sync `ModelDelegate` on the inside" example |
| [`embedded-webhook/`](embedded-webhook) | `include_embedded_schema!` | Single-binary axum HTTP webhook receiver with its own SQLite — the inverted twin of `server_basic`'s Postgres setup, for edge / single-tenant deployments |
| [`client-stub-rust/`](client-stub-rust) | `include_client_schema!` | Standalone HTTP client; the "Rust service that calls another Rust service" shape |
| [`client-multi-service/`](client-multi-service) | Two `include_client_schema!` calls | BFF / orchestrator that fans out to two upstream services concurrently |
| [`microservice-pair/`](microservice-pair) | `include_server_schema!` + `include_client_schema!` | Service that owns its own database AND calls an upstream — the canonical microservice shape |
| [`shared-types-import/`](shared-types-import) | Two `include_embedded_schema!` calls | Two services, each with its own schema and SQLite database, `import` one shared `.cstack` of `type`/`enum`/`mixin` (multi-file schemas, 0.19.0): the same `Currency` and a wire-compatible `Money` in both, an `OrderRecord` mixin expanded into each model, a transitive import, and a shared file reached twice but loaded once |

## Browser, desktop and mobile examples

The browser (wasm32), desktop shell and mobile examples, with their build prerequisites: see [browser, desktop and mobile examples](browser-desktop-and-mobile.md).

## Client, RPC, MCP and authentication examples

Generated TypeScript and Dart clients, the RPC transport, the MCP operator and authentication: see [client, RPC, MCP and authentication examples](clients-rpc-and-auth.md).

## Standalone verification crates (not workspace members)

These prove a dependency-graph property that only holds outside Cargo's workspace-wide feature
unification, so each is deliberately listed in the root `Cargo.toml`'s `[workspace] exclude` array
instead of `members` (see the comments there and their own READMEs for why) — run their checks from
inside their own directory rather than via `-p` like the rest of this directory.

| Example | Macro(s) | Shape |
|---|---|---|
| [`no-database-verification/`](no-database-verification) | `include_server_schema!` (`db = None`) | Standalone crate with its own `Cargo.lock` proving via `cargo tree` that `sqlx`/`cratestack-sqlx` are absent from a `cratestack-pg`, `default-features = false` consumer by default, and present once the `postgres` feature is enabled |
| [`no-database-verification-api/`](no-database-verification-api) | `include_server_schema!` (`db = None`) | Same `cargo tree` proof for a `cratestack-api` consumer, which never depends on `cratestack-sqlx` under any feature |
| [`client-only-verification/`](client-only-verification) | `include_client_schema!` (`cratestack-client` facade) | `cargo tree` proof that `cratestack-axum`, and so `axum`, is absent from a `cratestack-client` consumer's graph (also with `--features cose`); the generated client round-trips over a non-`axum` HTTP server |
| [`db-transaction-verification/`](db-transaction-verification) | `include_server_schema!` (`db = Postgres`) | A multi-write `db.transaction(...)` with no `sqlx` entry in the crate's `Cargo.toml` and no `sqlx::` path in its source (cratestack#513) |
| [`declarative-query-verification/`](declarative-query-verification) | `include_server_schema!` (`db = Postgres`) | A two-aggregate `FILTER (WHERE …)` query declared in `.cstack`, with no `sqlx` dependency, no `sqlx::` path and no SQL string in `src/` (cratestack#867) |

```bash
cd examples/no-database-verification && cargo tree | grep -i sqlx   # -> no output
cd examples/no-database-verification-api && cargo tree | grep -i sqlx   # -> no output
```

## How to run every example at once

```bash
cargo test --workspace --exclude embedded_flutter_native    # tests for every workspace-member example
cargo build --workspace --exclude embedded_flutter_native   # builds every workspace-member example binary

# Run a specific cargo example — the package is the BACKEND crate that owns it,
# not `-p cratestack` (that is the empty vitrine crate; see "Two homes" above).
cargo run --example sqlite_quickstart -p cratestack-sqlite
cargo run --example server_basic      -p cratestack-pg

# Run a specific standalone example:
cargo run -p embedded-cli-example -- --db /tmp/notes.db add "First"
cargo run -p client-stub-rust-example
cargo run -p client-multi-service-example
cargo run -p microservice-pair-example
```

## Picking an example

| If you want to… | Read this |
|---|---|
| Stand up a CrateStack server quickly | [`server_basic`](../crates/cratestack-pg/examples/server_basic.rs) |
| Build an offline-first mobile/desktop app | [`embedded-cli`](embedded-cli) (start here) → `sqlite_offline_first` → `sqlite_ffi_dispatch` |
| Call another CrateStack service from Rust | [`client-stub-rust`](client-stub-rust) |
| Aggregate calls to multiple services | [`client-multi-service`](client-multi-service) |
| Build a microservice that talks to other microservices | [`microservice-pair`](microservice-pair) |
| Run the schema in a browser tab (OPFS) | [`embedded-browser-vite`](embedded-browser-vite) — or `embedded-browser-webpack` if your shop uses Webpack |
| Run the schema in React + a real component library | [`react-vite-daisyui`](react-vite-daisyui) |
| Run all three CrateStack surfaces in one app with offline-first sync | [`react-nextjs-daisyui`](react-nextjs-daisyui) |
| Build a thick desktop app with everything in native Rust | [`tauri-native`](tauri-native) |
| Run a long-running async daemon that persists locally | [`embedded-daemon`](embedded-daemon) |
| Stand up a small HTTP service with its own SQLite | [`embedded-webhook`](embedded-webhook) |
| Drive the schema from Flutter (iOS + Android + desktop) | [`embedded-flutter`](embedded-flutter) |
| Drive the schema from React Native + Expo | [`embedded-expo`](embedded-expo) |
| Consume a generated REST/RPC TypeScript client with zero hand-written data-fetching code (SWR hooks) | [`react-vite-swr`](react-vite-swr) |
| Consume a generated Dart/Flutter client with zero hand-written Riverpod providers | [`flutter-riverpod`](flutter-riverpod) |
| Let an AI agent call your procedures and read your models over MCP, under the same policies | [`mcp-operator`](mcp-operator) |
| Require a fresh, strong sign-in for one operation (step-up), and handle it in Rust, Dart and TypeScript clients | [`step-up-procedures`](step-up-procedures) |

## Examples

Thirty-odd runnable, end-to-end projects live in [`examples/`](examples) — full
index in [`examples/README.md`](examples/README.md). A sample:

| | Run |
| --- | --- |
| Smallest embedded program (in-memory DB) | `cargo run --example sqlite_quickstart -p cratestack-sqlite` |
| Postgres server + Axum + procedures | `cargo run --example server_basic -p cratestack-pg` |
| Note-taking CLI on file-backed SQLite | `cargo run -p embedded-cli-example -- --db /tmp/notes.db add "First"` |
| Microservice: owns a DB *and* calls upstream | `cargo run -p microservice-pair-example` |
| BFF / orchestrator fanning out to two services | `cargo run -p client-multi-service-example` |
| Two services sharing types through `import` | `cargo run -p shared-types-import-example` |
| Browser: wasm + OPFS + Vite | `examples/embedded-browser-vite` |
| React 19 + Vite + Tailwind + DaisyUI | `examples/react-vite-daisyui` |
| Next.js 16: wasm in the browser, napi on the server, typed HTTP client upstream | `examples/react-nextjs-daisyui` |
| React Native: Expo + embedded SQLite | `examples/embedded-expo` |
| Flutter + Riverpod, generated Dart client | `examples/flutter-riverpod` |
| Tauri 2 desktop shell | `examples/tauri-web` |
