# 1. Introduction and goals

CrateStack turns one schema into the typed Rust code of a server, an embedded store or a client.
This section says what it is, the goals it is built for, and who uses it.

## What this is

CrateStack is a Rust-native, schema-first framework. You write a `.cstack` schema and a compile-time
macro generates the typed Rust surface — models, CRUD routes, procedures, policies, clients — for one
of three deployment roles. The framework is pre-1.0; the public crates are versioned together off the
workspace `version` in the root `Cargo.toml`.

## Quality goals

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

## Stakeholders

| Stakeholder | What they build or do | Where to start |
|---|---|---|
| Service developers | An HTTP service that owns a Postgres database, or a procedures-only service | [How the facades work](../facades.md) |
| App developers | A mobile, desktop or browser app with a local SQLite | [How the facades work](../facades.md) |
| Client developers | A crate or an app that calls a CrateStack service, in Rust, Dart or TypeScript | [What a schema generates](../generated-surface.md) |
| Contributors | Changes to the framework itself | [CONTRIBUTING.md](../../CONTRIBUTING.md), [conventions](../conventions.md) |
| Coding agents | Code against CrateStack, from the `cratestack-skills` repository | [Conventions](../conventions.md), "Docs and skills parity" |
