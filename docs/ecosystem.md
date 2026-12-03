# The CrateStack packages

CrateStack ships Rust crates, npm packages, Dart packages, an editor extension and a studio. This page lists them. Which facade crate to depend on: [how the facades work](facades.md).

## Ecosystem

**Rust crates** — [`cratestack-pg`](https://crates.io/crates/cratestack-pg) ·
[`cratestack-api`](https://crates.io/crates/cratestack-api) ·
[`cratestack-sqlite`](https://crates.io/crates/cratestack-sqlite) ·
[`cratestack-client`](https://crates.io/crates/cratestack-client) ·
[`cratestack-cli`](https://crates.io/crates/cratestack-cli), plus
`cratestack-auth` (Ed25519 request signing, SD-JWT identity tokens, multi-issuer
JWKS), `cratestack-cose` (COSE_Sign1 / COSE_Mac0 request and response signing,
ADR 0006), `cratestack-outbox`, `cratestack-service` (env config, health checks,
graceful shutdown), `cratestack-catalog` (the RFC 9727 API catalogue at
`/.well-known/api-catalog`, also reached through the `catalog` feature of
`cratestack-pg`/`cratestack-api`), and `cratestack-migrate`.

`cratestack-exec` is the transport-neutral execution layer (L3) that owns
idempotency and rate-limit admission; you don't depend on it directly — it
arrives transitively through whichever facade your schema selected, and the HTTP
entry points stay `cratestack_axum::idempotency::IdempotencyLayer` and
`cratestack_axum::ratelimit::RateLimitLayer`, now thin adapters over
`OpExecutor::admit` and `OpExecutor::admit_rate_limit`.

**npm packages** — [`@cratestack/cli`](https://www.npmjs.com/package/@cratestack/cli),
`@cratestack/ts-types`, `@cratestack/runtime-fetch`, `@cratestack/runtime-axios`,
`@cratestack/adapter-tanstack-query`, `@cratestack/adapter-rtk`,
`@cratestack/refine`, `@cratestack/validator-zod`, `@cratestack/validator-yup`,
`@cratestack/link-batch`, `@cratestack/link-logger`, the `@cratestack/api`
compat umbrella over that family, and the CBOR codecs
`@cratestack/cbor`, `@cratestack/cbor-node`, `@cratestack/cbor-web`.

**Dart packages** — `cratestack_cbor`, `cratestack_annotations`, and
`cratestack_builder` on pub.dev.

**Editor tooling** — the `CrateStack Schema` extension for `.cstack` files, on
the [VS Code Marketplace](https://marketplace.visualstudio.com/items?itemName=cratestack.cratestack-vscode-plugin)
and [Open VSX](https://open-vsx.org/extension/cratestack/cratestack-vscode-plugin).
It wraps `cratestack-lsp`, a standalone language server you can point any
LSP-capable editor at.

**Studio** — an admin and testing surface over your schemas. Describe the
workspace once in a `studio.toml` and the shipped binary serves the UI:

```bash
cratestack studio init      # writes ./studio.toml
cratestack studio run       # binds 127.0.0.1:7878
```

`cratestack studio eject --out <dir>` gives you a self-contained starter crate to
customize; add `--with-ui` for the Leptos front-end sources.

## Related

- [How the facades work](facades.md)
- [Building block view](architecture/05-building-block-view.md)
