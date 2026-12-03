<div align="center">

# CrateStack

**Write one `.cstack` schema. Get a typed Rust server, an offline-first embedded database, and Rust / Dart / TypeScript clients — all generated at compile time.**

[![CI](https://github.com/cratestack/cratestack/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/cratestack/cratestack/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/cratestack-pg.svg?label=crates.io)](https://crates.io/crates/cratestack-pg)
[![docs.rs](https://img.shields.io/docsrs/cratestack-pg?label=docs.rs)](https://docs.rs/cratestack-pg)
[![npm](https://img.shields.io/npm/v/%40cratestack%2Fcli?label=npm)](https://www.npmjs.com/package/@cratestack/cli)
[![MSRV](https://img.shields.io/badge/MSRV-1.98.0-blue)](rust-toolchain.toml)
[![License: MIT](https://img.shields.io/badge/license-MIT-green.svg)](LICENSE)

[Documentation](https://cratestack.dev) · [Quickstart](https://cratestack.dev/getting-started/quickstart) · [Examples](examples) · [Roadmap](ROADMAP.md) · [Contributing](CONTRIBUTING.md) · [Get help](SUPPORT.md)

</div>

---

CrateStack is a schema-first framework for Rust. You describe your models,
procedures, and access policies once in a `.cstack` file; a procedural macro
reads it **at compile time** and emits the typed Rust surface for whatever the
consuming crate is — an HTTP service, an on-device SQLite store, or a client SDK
for someone else's service.

## Install

Install the CLI — no Rust toolchain needed if you use npm:

```bash
npm install --global @cratestack/cli        # prebuilt binary
# or
cargo install cratestack-cli
```

Add the facade that matches what you're building:

```toml
[dependencies]
cratestack = { package = "cratestack-pg", version = "0.19" }
```

## Use it

Write a schema:

```cstack
model Post {
  id        Int      @id
  title     String
  published Boolean  @default(false)
  authorId  Int

  author    User?    @relation(fields: [authorId], references: [id])

  @@allow("read",   published == true)
  @@allow("create", auth() != null)
  @@allow("update", auth().role == "admin")
}

procedure getFeed(args: FeedArgs): Post[]
```

Validate a schema:

```bash
cratestack check --schema schema.cstack
```

And point the macro at your schema:

```rust
use cratestack::include_server_schema;

include_server_schema!("schema.cstack", db = Postgres);
```

That's the whole integration. `cratestack_schema` now exists, fully typed.

The [quickstart guide](https://cratestack.dev/getting-started/quickstart) walks
through a complete service. To just watch something run:

```bash
git clone https://github.com/cratestack/cratestack.git && cd cratestack
cargo run --example sqlite_quickstart -p cratestack-sqlite
```

## How it works

- [Architecture](docs/architecture/README.md): goals, context, building blocks, decisions and glossary (arc42).
- [How the facades work](docs/facades.md): which facade crate and entry macro a crate picks.
- [What a schema generates](docs/generated-surface.md): the server, the embedded store, the clients and the transports.
- [The CrateStack packages](docs/ecosystem.md): crates, npm and Dart packages, editor tooling and the studio.
- [Known limits](docs/known-limits.md): CrateStack is pre-1.0.
- [Examples](examples/README.md): runnable, end-to-end projects.
- Server layers: [idempotency](docs/idempotency.md), [rate limiting](docs/rate-limiting.md),
  [signed transport](docs/signed-transport.md), [trusted proxy](docs/trusted-proxy.md).
- Tooling: [contract lock](docs/contract-lock.md), [`migrate baseline`](docs/migrate-baseline.md),
  [build and test](docs/build-and-test.md), [quality pipeline](docs/quality-pipeline.md).
- Clients: [signed transport in Dart](docs/signed-transport-dart.md),
  [React Native compatibility](docs/react-native-compatibility.md).

## Contributing · Security · License

Contributions are welcome, including your first one.

- **[Your first contribution](docs/contributing/first-contribution.md)** — a
  start-to-finish walkthrough assuming no prior knowledge of this codebase.
- **[Filing an issue](docs/contributing/filing-an-issue.md)** — which form to
  pick and what makes a report we can act on.
- **[CONTRIBUTING.md](CONTRIBUTING.md)** — the full development workflow.
- **[Code of Conduct](CODE_OF_CONDUCT.md)** · **[Security policy](SECURITY.md)**

Good places to start: [`good first issue`](https://github.com/cratestack/cratestack/labels/good%20first%20issue)
and [`help wanted`](https://github.com/cratestack/cratestack/labels/help%20wanted).

### AI governance

This project follows the
[ADORSYS-GIS AI Governance](https://adorsys-gis.github.io/ai-governance/)
discipline: **AI may accelerate the work, but humans own intent, verification,
and consequences.** Every pull request declares how AI was used, links a source
of truth, and shows verification evidence — enforced by CI. Using an assistant is
fine; submitting work you can't explain is not.

### License

MIT — see [LICENSE](LICENSE).
