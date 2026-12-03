# 1. Introduction and goals

## Why

- **One source of truth.** The server, the offline store, and every client are
  generated from the same schema, so they cannot drift. A field rename is a
  compile error in all of them, not a bug you find in production.
- **Compile-time, not runtime.** Codegen happens during `cargo build`. Nothing
  to run, nothing to check in, nothing to keep in sync.
- **Access policy lives with the data.** `@@allow` / `@@deny` sit on the model
  and are enforced by generated server code — not reimplemented in each handler.
- **Rust owns the state, on every target.** The same embedded schema compiles to
  iOS, Android, desktop, and the browser (OPFS-backed SQLite over wasm), so your
  UI layer stays a UI layer.
- **You only pay for your shape.** Four strictly disjoint facades: a mobile build
  never links sqlx, a client SDK never links Axum, a server never links rusqlite.

There is no runtime reflection, no code-generation step to wire into your build,
and no generated Rust files to commit. Change the schema, and the compiler tells
you what broke.

## What this is

CrateStack is a Rust-native, schema-first framework. You write a `.cstack` schema and a compile-time
macro generates the typed Rust surface — models, CRUD routes, procedures, policies, clients — for one
of three deployment roles. The framework is pre-1.0; the public crates are versioned together off the
workspace `version` in the root `Cargo.toml`.
