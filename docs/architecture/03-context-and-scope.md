# 3. Context and scope

CrateStack is a set of libraries and tools, not a running service. It runs inside the crate or
app that calls one of its entry macros. This section lists what that code talks to, and what
crosses each boundary.

## System context

```mermaid
flowchart LR
  dev["Developer<br/>[Person]<br/>Writes a .cstack schema"]
  agent["AI agent<br/>[Person or software]<br/>Calls opt-in procedures"]
  cs["CrateStack<br/>[Software system: Rust crates, CLI]<br/>Generates the server, store and clients from the schema"]
  pg[("PostgreSQL<br/>[External: database]<br/>Server data")]
  sqlite[("SQLite<br/>[External: embedded database]<br/>On-device data, native or OPFS")]
  redis[("Redis<br/>[External: store]<br/>Idempotency and rate-limit state")]
  clients["Client apps<br/>[External: Rust, Dart, TypeScript]<br/>Call the generated routes"]
  reg["Package registries<br/>[External]<br/>crates.io, npm, pub.dev, VS Code Marketplace, Open VSX"]
  dev -->|Writes schemas, runs the CLI| cs
  cs -->|Reads and writes, SQL over sqlx| pg
  cs -->|Reads and writes, rusqlite| sqlite
  cs -->|Stores keys and buckets| redis
  clients -->|Call routes, REST or RPC over HTTP, CBOR or JSON| cs
  agent -->|Calls tools and reads resources, MCP| cs
  cs -->|Published to| reg
```

## Boundaries

| Neighbour | What crosses the boundary | Source |
|---|---|---|
| PostgreSQL | SQL through `sqlx`, from `include_server_schema!(db = Postgres)` | [How the facades work](../facades.md) |
| SQLite | Calls through `rusqlite`, native or `wasm32-unknown-unknown` with OPFS | [What a schema generates](../generated-surface.md) |
| Redis | Idempotency and rate-limit records, through `cratestack-redis` | [Building block view](05-building-block-view.md) |
| Client apps | HTTP requests on REST routes or `POST /rpc/{op_id}`, coded as CBOR or JSON; signed envelopes when the envelope layer is on | [What a schema generates](../generated-surface.md), [signed transport](../signed-transport.md) |
| Subscribers | Server-sent events, WebSocket or WebTransport sessions | [How rate limiting works](../rate-limiting.md), "Subscriptions" |
| AI agents | `@mcp(tool)` procedures and `@@mcp(resource)` models, over MCP | [Building block view](05-building-block-view.md) |
| Editors | `.cstack` language support through `cratestack-lsp` | [The CrateStack packages](../ecosystem.md) |
| Package registries | The crates, the npm and Dart packages, the editor extension | [The CrateStack packages](../ecosystem.md) |
| `cratestack-docs` and `cratestack-skills` | The user docs at cratestack.dev and the agent skills, kept in step with each change | [Conventions](../conventions.md), "Docs and skills parity" |

## Out of scope

- The host's authentication: a service supplies an `AuthProvider` ([what a schema generates](../generated-surface.md)).
- The tracing subscriber and exporter: generated routes emit `tracing` events, and their setup stays with the host.
