# Client, RPC, MCP and authentication examples

These examples cover the generated TypeScript and Dart clients, the RPC transport, the MCP operator and authentication. The other examples are listed in [the examples README](README.md).

## Phase D — Generated TypeScript client presets

| Example | Macro(s) | Shape |
|---|---|---|
| [`react-vite-swr/`](react-vite-swr) | `include_server_schema!` (`transport rest`) | Postgres + axum REST server, plus a `cratestack generate-typescript --swr` client (checked in under `client/`) consumed by a real React + Vite app with **zero hand-written data-fetching code** — every `useSWR`/`useSWRMutation` call, cache key, and fetcher is generated. Also calls a plain generated function from a Node script, outside React, proving the swr layout's two-layer (plain functions + hooks) design is real. The schema is split across files with `part` (cratestack#924). |
| [`react-vite-refine/`](react-vite-refine) | No server macro — schema only (`transport rest`) | No database, no hand-written server: a `cratestack generate-typescript --refine` client + `cratestack generate-wiremock` stubs drive a real [refine.dev](https://refine.dev) admin app (`@cratestack/refine`'s `createCratestackDataProvider`) against a live, stateful WireMock container built from `crates/cratestack-mock-wiremock`. Three models exercise plain CRUD, `@@paged` + `@version` optimistic locking, and a non-`id` primary key. |

```bash
docker compose up -d postgres
DATABASE_URL=postgres://cratestack:cratestack@localhost:55432/cratestack_test cargo run -p react-vite-swr-example
cd examples/react-vite-swr && pnpm install && pnpm --filter react-vite-swr-web run dev
```

See [`react-vite-swr/README.md`](react-vite-swr/README.md) for the full schema → generate → run path.

```bash
just react-vite-refine-fixture
docker build -t cratestack-wiremock-stateful -f crates/cratestack-mock-wiremock/docker/Dockerfile crates/cratestack-mock-wiremock/docker
docker run -d --name cratestack-refine-mock -p 8080:8080 -v "$(pwd)/examples/react-vite-refine/wiremock/mappings:/home/wiremock/mappings:ro" cratestack-wiremock-stateful
cd examples/react-vite-refine/web && pnpm install && pnpm run dev
```

See [`react-vite-refine/README.md`](react-vite-refine/README.md) for the full run path, the
deliberate "no sort/filter/pagination controls" decision, and what this mock backend can and
can't prove (`If-Match` is enforced since #605, mirroring the real server; `create` still never
honors a client-submitted primary key).

## Phase E — Generated Dart/Flutter client presets

| Example | Macro(s) | Shape |
|---|---|---|
| [`flutter-riverpod/`](flutter-riverpod) | `include_server_schema!` (`transport rest`, reused from `react-vite-swr`) | A `cratestack generate-dart --preset riverpod` client (checked in under `client/`) consumed by a real Flutter app with **zero hand-written providers** — every `ref.watch(boardListProvider)` / controller call is generated. Also the end-to-end proof for `generate-dart --run-build-runner` (issue #303): the CLI flag that runs `dart run build_runner build --delete-conflicting-outputs` for you after generation. |

```bash
docker compose up -d postgres
DATABASE_URL=postgres://cratestack:cratestack@localhost:55432/cratestack_test cargo run -p react-vite-swr-example
cd examples/flutter-riverpod/app && flutter create . --org dev.cratestack.examples --platforms=macos,ios,android
flutter run -d macos
```

See [`flutter-riverpod/README.md`](flutter-riverpod/README.md) for the full schema → generate →
build_runner → run path.

## Phase F — RPC transport (framework-native)

`transport rpc` is CrateStack's own JSON/CBOR RPC binding — two endpoints (`POST /rpc/{op_id}`,
`POST /rpc/batch`) dispatched by a generated string match. See
[`docs/design/rpc-transport.md`](../docs/design/rpc-transport.md).

| Example | Macro(s) | Shape |
|---|---|---|
| [`rpc-procedures/`](rpc-procedures) | `include_server_schema!` (`transport rpc`, `db = None`) | Smallest possible RPC server — one query procedure and one mutation procedure, no database, no models. Proves the RPC binding's unary route shape in isolation |
| [`rpc-batch/`](rpc-batch) | `include_server_schema!` (`transport rpc`, `db = None`) | RPC server demonstrating `POST /rpc/batch` — multiple op calls in one round-trip, per-frame error isolation, request order preserved on the response |
| [`rpc-batch-debounce/`](rpc-batch-debounce) | `include_server_schema!` (`transport rpc`, `db = None`) | Client-side `BatchDebouncer` that coalesces independent RPC calls into a single `POST /rpc/batch`, wrapping the in-process `rpc-batch` router |
| [`rpc-streaming/`](rpc-streaming) | `include_server_schema!` (`transport rpc`, `db = None`) | RPC server streaming a list-return procedure via `Accept: application/cbor-seq` — the same route serves a single CBOR `Vec` or a stream of CBOR chunks depending on content negotiation |
| [`rpc-streaming-client-rust/`](rpc-streaming-client-rust) | `include_client_schema!` | Rust client consuming the `rpc-streaming` server's cbor-seq stream through a typed, generated streaming method (`RpcStream<Tick>`) — companion to `rpc-streaming` |
| [`realtime-chat/`](realtime-chat) | `include_server_schema!` (`transport rpc`, Postgres, `extension websocket`/`webtransport`) | A chat that is live over every binding: messages as a model feed, typing indicators on a topic behind a subscription procedure, a dev certificate for local WebTransport, and the generated clients' `"auto"` falling back WebTransport → WebSocket → SSE, proven in Chromium with UDP blocked |
| [`rpc-client/`](rpc-client) | `include_client_schema!` (`cratestack-client` facade) | Pure RPC HTTP client consuming a `transport rpc` server — unary `BatchableCall` `.await` **and** a batched `POST /rpc/batch` round-trip via `BatchBuilder`/`queue`/`take`. Companion to `rpc-procedures`. First client example to use the pure `cratestack-client` facade |
| [`signed-compact/`](signed-compact) | `include_server_schema!` (`transport rpc`, `db = None`) **and** `include_client_schema!` (two crates) | COSE-sealed RPC (ADR 0006) with compact wire keys under the seal: the server's `EnvelopeLayer` opts the compact payload types in, the generated client uses `with_envelope` + `with_compact_keys`; first call named -> compact answer, second call compact both ways, outer `application/cose` throughout |

```bash
cargo run -p rpc-procedures-example
cargo run -p rpc-batch-example
cargo run -p rpc-batch-debounce-example
cargo run -p rpc-streaming-example

# rpc-streaming-client-rust needs rpc-streaming running in another terminal:
REMOTE_URL=http://localhost:3001 cargo run -p rpc-streaming-client-rust-example

# rpc-client needs rpc-procedures running in another terminal:
REMOTE_URL=http://localhost:3000 cargo run -p rpc-client-example

# signed-compact: server in one terminal, client in another (port 3000)
cargo run -p signed-compact-server
cargo run -p signed-compact-client
```

## Phase G — MCP operator (standalone workspace)

The MCP operator (ADR 0002) serves a schema's `@mcp(tool)` procedures and `@@mcp(resource: ...)`
models to agents over the Model Context Protocol. It runs through the same generated policy checks as
REST and RPC. The example is its own `[workspace]` root, listed in the root `Cargo.toml`'s `exclude`:
it turns on `cratestack-pg`'s `mcp` feature, which a root member would switch on for every
`--workspace` build. Run its commands from its directory.

| Example | Macro(s) | Shape |
|---|---|---|
| [`mcp-operator/`](mcp-operator) | `include_server_schema!` (`db = Postgres`, `mcp` feature) | A query tool, a mutation tool with an editors-only `@allow`, and a read-only `@@mcp(resource: "posts")` model, served over stdio (the identity is a token from the environment) and over Streamable HTTP (behind an example audience-checking `AuthProvider`, with RFC 9728 metadata). `just mcp-conformance` drives both transports with the official MCP Inspector CLI at protocol `2026-07-28`. |

```bash
just pg-up
cd examples/mcp-operator
export MCP_EXAMPLE_SIGNING_KEY="$(openssl rand -hex 32)"
MCP_EXAMPLE_TOKEN="$(cargo run -q -- mint-token --audience cratestack://blog --id u-1 --role editor)" cargo run -q -- stdio
cargo run -q -- http                           # http://127.0.0.1:8787/mcp; tokens for that URL

just mcp-conformance                           # from the repository root: needs node, npm, docker
```

See [`mcp-operator/README.md`](mcp-operator/README.md) for pointing an MCP client at each transport.

## Phase H — Authentication

### One schema, three providers (standalone workspace)

One schema and one test suite, run against three `AuthProvider`s: CrateStack's own (signed requests
chained with COSE signers), Authkestra device signatures, and Authkestra OIDC with DPoP-bound tokens
(cratestack#1245, ADR 0021). Each provider is one file built only on the public seam. The example is
its own `[workspace]` root, listed in the root `Cargo.toml`'s `exclude`, because it is the only crate
in the repository that depends on Authkestra: the root `Cargo.lock` never sees it, and
`.ci/auth-pluggable-check.sh` proves no CrateStack crate in its graph reaches an `authkestra*`
package. Run its commands from its directory.

| Example | Macro(s) | Shape |
|---|---|---|
| [`auth-pluggable/`](auth-pluggable) | `include_server_schema!` (`db = None`) | `whoAmI` (any caller) and `adminReport` (`hasRole("admin")`), served by three binaries that differ only in their provider. One suite runs each provider through the conformance kit (REST, RPC unary and batch, MCP) and the example's own policies; the OIDC tests start `authkestra-op` in-process and send real DPoP proofs. |

```bash
cd examples/auth-pluggable
cargo test --locked                            # the three providers through one suite
../../.ci/auth-pluggable-check.sh              # no CrateStack crate reaches Authkestra
```

See [`auth-pluggable/README.md`](auth-pluggable/README.md) for the three provider files side by side.

### Step-up (`@authn`)

Step-up authentication end to end (cratestack#1245, on #1244's `@authn` and ADR 0022): a procedure
states how fresh and how strong the caller's authentication must be, the server refuses with RFC
9470's step-up signal, and each generated client reads it as `StepUpRequired`, re-proves and retries
once.

| Example | Macro(s) | Shape |
|---|---|---|
| [`step-up-procedures/`](step-up-procedures) | `include_server_schema!` (`db = None`) **and** `include_client_schema!`, each over REST and `transport rpc` | `payInvoice` under `@authn(maxAge: 300, amr: ["hwk"])`, `balance` with no requirement, behind CrateStack's in-house `SignedRequestAuthProvider`, which fills `auth_time` and `amr` from the id token. The generated Rust clients sign with a device key, meet `StepUpRequired`, re-prove and pay through `retry_after_step_up`, on REST, an RPC unary call and an RPC batch (only the payment's frame is refused). No database. |
| [`flutter-riverpod/`](flutter-riverpod) and [`react-vite-swr/`](react-vite-swr) | as above (Phase D, Phase E) | `clearDoneTasks` under the same `@authn`: a step-up screen driven by the generated Dart and TypeScript `StepUpRequired`, `retryAfterStepUp`, and a banner keyed on the refusal code. The session's facts travel as stand-in headers; the README of each says why a real provider must not do that. |

```bash
cargo run -p step-up-procedures-example        # the three flows against a loopback server
cargo test -p step-up-procedures-example
cd examples/flutter-riverpod/app && flutter test test/step_up_test.dart
cd examples/react-vite-swr && pnpm --filter react-vite-swr-web test
```
