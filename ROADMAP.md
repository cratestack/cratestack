# CrateStack Roadmap

**Last updated: 2026-12-10 · current release: 0.24.0**

This is a map of where CrateStack is, what's being built, and what's been
deliberately ruled out. It is not a schedule and not a commitment. CrateStack is
pre-1.0 and moves fast — 0.2.0 shipped on 2026-05-12 and 0.24.0 on 2026-12-10,
so anything below marked "considering" may land next month or never.

Three things this document tries to do that a changelog can't:

1. Say what's **shipped** in one place, because the changelog is 12,000 lines.
2. Say what's **being worked on right now**, and what's unclaimed.
3. Say what we've **decided against**, and why — so the same question doesn't
   get re-litigated every quarter.

Items marked 🔵 **needs a decision** are open maintainer calls. They are listed
rather than resolved on purpose.

---

## Where CrateStack is today

### The core is done and in use

What ships today is in the [README](README.md), the [package list](docs/ecosystem.md) and the [CHANGELOG](CHANGELOG.md).

### The engineering discipline is also shipped

Worth stating, because it's unusual for a pre-1.0 project and it's what makes
the above trustworthy: `unsafe_code = "forbid"` workspace-wide with a CI
opt-in guard, a CI-enforced layer-direction rule ([ADR 0014](docs/architecture/09-architecture-decisions.md)),
a facade-disjointness job that proves absence with real `cargo tree` runs, a
200-line file ceiling with a dated allowlist, and a changelog placement check.

### Shipped since the last update (0.20 → 0.24.0, and `## Unreleased`)

The [CHANGELOG](CHANGELOG.md) has the detail. In summary:

- **Database surface for existing schemas** ([#1440](https://github.com/cratestack/cratestack/issues/1440)–[#1451](https://github.com/cratestack/cratestack/issues/1451)). These landed in 0.24.0:
  - the migration apply lock, advisory locks, `claim()` and row-locking reads;
  - `insert_if_absent` and grouped aggregates with `HAVING`;
  - `latest_per`, `distinct_on` and `after_tuple`;
  - `update_many`/`delete_many` with set expressions;
  - `tx.set_local`, per-transaction options, savepoints and retry;
  - `@identity` and `@generated(..)`.

  `@@map` / `@map` storage names had landed earlier, in 0.20.
- **Unreleased on `main`:**
  - Array columns with `any_of` / `has` ([#1448](https://github.com/cratestack/cratestack/issues/1448), [#1450](https://github.com/cratestack/cratestack/issues/1450)).
  - 16- and 32-bit integers, `Int @db.SmallInt` / `@db.Integer` ([#1448](https://github.com/cratestack/cratestack/issues/1448)).
  - Composite primary keys for typed Postgres builders and embedded SQLite ([#1449](https://github.com/cratestack/cratestack/issues/1449)).
  - `postgres_min_version`, with `@default(uuidv7())` and two-step `NOT VALID` / `VALIDATE CONSTRAINT` migrations at 18+ ([#1452](https://github.com/cratestack/cratestack/issues/1452), items 1–2).
  - `@@open` enums in the Rust client ([#1416](https://github.com/cratestack/cratestack/issues/1416)).
  - **Breaking:** policy string literals are read as one literal, and `cratestack check` refuses the ambiguous spellings ([#1392](https://github.com/cratestack/cratestack/issues/1392)).
- **COSE and signed streams** ([#1030](https://github.com/cratestack/cratestack/issues/1030), [#1026](https://github.com/cratestack/cratestack/issues/1026)–[#1028](https://github.com/cratestack/cratestack/issues/1028)):
  - chain-mode signed streams and signed subscriptions;
  - resumable signed streams on the server, the Rust client and the TypeScript client;
  - published and pinned server COSE keys;
  - `window` replay mode;
  - a signed offline queue;
  - `CompositeEnvelope`;
  - TypeScript signing and verification.
- **cbor-seq parity** ([#1029](https://github.com/cratestack/cratestack/issues/1029)):
  - subscriptions over `application/cbor-seq`;
  - a streamed `/rpc/batch` request body;
  - REST clients in Rust, TypeScript and Dart that read cbor-seq;
  - shared conformance vectors.
- **Errors and the wire.** Every transport now has:
  - structured error details (ADR 0025);
  - application domain errors;
  - `Bytes`/`Geography`/`Geometry` as CBOR byte strings.
- **Breaking:** `DateTime` is `cratestack::DateTime`, and `chrono` is gone (RUSTSEC-2026-0543).
- **New crate:** `cratestack-catalog`, which serves `/.well-known/api-catalog` (RFC 9727).

---

## In flight

### 🚧 OpExecutor — the L3 execution layer ([#875](https://github.com/cratestack/cratestack/issues/875))

The architectural epic in progress. `docs/design/rpc-transport.md` §4 specified an
`OpExecutor` on 2026-05-15 and `docs/design/layering.md` §2 called L3 "the one
layer with no members" for three months. [ADR 0015](docs/architecture/09-architecture-decisions.md)
(accepted, amended 2026-09-03) settles building it in slices.

The problem it solves is precise: idempotency, rate limiting, row-level policy
and audit fan-out are applied at **four different layers**, so there is no point
at which an operation can be seen whole — see `docs/design/layering.md` §5.1 for
the table. `ADR 0018` made in-process invocation a compatibility-committed
dispatch path, which is the second input shape that made building L3 correct.

| Slice | Scope | Status |
| --- | --- | --- |
| 1 | Idempotency admission → L3; `@no_idempotency` goes live | ✅ landed ([#876](https://github.com/cratestack/cratestack/issues/876)) |
| 2 | Rate-limit admission → L3; `@no_rate_limit` honoured under `Router::nest` | ✅ landed ([#877](https://github.com/cratestack/cratestack/issues/877), [#995](https://github.com/cratestack/cratestack/pull/995)) |
| 3 | Row-level policy replayed against streamed `ModelEvent<T>` | planned |
| 4 | Audit fan-out | planned |

Slice 3 was scoped to close a real correctness gap: a subscriber authenticated
but got **no per-row filtering**, because `@@allow` is compiled into SQL and
streamed events never passed through it. That gap was closed outside L3 in
0.17.1 (each `@@subscribe` event is now checked against the subscriber's read
policy before it is sent); slice 3 itself, moving that check into `OpExecutor`,
is still planned.

Also at L3: `OpExecutor` can derive the idempotency key from the `(kid, cti)` of a signed request
([#1017](https://github.com/cratestack/cratestack/issues/1017)). No transport supplies a
`SignedIdentity` yet, so no request changes behaviour.

### 🆕 React Native (Expo + bare) as a client target ([#893](https://github.com/cratestack/cratestack/issues/893))

React Native is the one major mobile host with no client SDK coverage
(`examples/embedded-expo` covers the embedded SQLite host shape, while client
generation remains in progress). Scoped into five stories: a Rust-backed CBOR
codec that runs on device, a `react-native` export condition across the shared
packages, a generated RN client following the Dart preset pattern, a generated
RTK Query endpoint set (shipped in 0.12.0 as `generate-typescript --rtk`,
[#906](https://github.com/cratestack/cratestack/issues/906)), and Expo + bare
examples.

Start at [#899](https://github.com/cratestack/cratestack/issues/899), a decision
ticket: Hermes is gaining WebAssembly support, and if that lands broadly
`@cratestack/cbor-web` may serve React Native with no native module at all.

### 🚧 `Int` and `BigInt` as built-in integer types: `BigInt` shipped in 0.15.4, the `Int` cutover is pending ([#1130](https://github.com/cratestack/cratestack/pull/1130))

Accepted on 2026-09-30 as [ADR 0019](docs/architecture/09-architecture-decisions.md),
with the per-target changes, diagrams and the three-PR plan in
[`docs/design/int-and-bigint.md`](docs/design/README.md) (§7). The ADR
landed in #1130. **Handoff, 2026-10-09:** PR A and PR B landed on `main`
together; PR C (the `Int` cutover) and the live-server TypeScript round trip
B13 are not built and pass to a colleague. The plan was to hold A and B until C
and ship all three in 0.16.0; instead A and B shipped in **0.15.4**
(2026-10-11), and 0.16.0 through 0.24.0 have been released without C. The ADR's
"Amendment (PR B, 2026-10-09)" records where the build differs from the plan.

The problem is precise: a schema `Int` is a Rust `i64` and a JSON number that
carries every digit, and no JavaScript consumer can hold that range. TypeScript
rounds anything above 2^53 without an error, `@cratestack/cbor-web` refuses to
decode it, and Dart on dart2js rounds it. skyport-billing, which stores money as
`i64` e8 units, is the reported victim. Since 0.15.4 the per-field fix is to
declare the field `BigInt`; an unknown attribute such as `@string`, which used
to report `schema OK` and change nothing, is now a `check` error.

What the ADR decides:

- **`Int` becomes `i32`** (`INTEGER`), exact in every client by construction.
- **`BigInt` is the new built-in `i64`**: `cratestack::BigInt` in Rust, `bigint`
  in TypeScript, `BigInt` in Dart. It travels as a canonical decimal string on
  JSON **and** on CBOR (a text string, major type 3), so there is one wire form
  on every codec, and a JSON number or a CBOR integer at a `BigInt` key is
  refused.
- **Field attributes become a closed list** per declaration kind, so an unknown
  name is a `check` error instead of a silent no-op.
- **`cratestack upgrade int-to-bigint`** rewrites every `Int` to `BigInt` by
  parser span and moves snapshots to format 3, with no DDL. Narrowing a field
  back to `Int` is a deliberate per-field edit, `Lossy` in `migrate diff`. The
  command ships in 0.16.0 and is deleted in 0.17.0.

The ADR planned all three PRs as one breaking release (0.16.0). A and B
shipped early, in 0.15.4; C is still unscheduled, and when it lands it is the
breaking release in which a user regenerates every client and rebuilds every
server.

| PR | Scope | Status |
| --- | --- | --- |
| A | Field attributes become a closed list per declaration kind ([#679](https://github.com/cratestack/cratestack/issues/679) option (a)); validators on a `type` field and on a `model` procedure argument are enforced ([#1156](https://github.com/cratestack/cratestack/issues/1156), fixed by this merge) | **shipped in 0.15.4** (merged 2026-10-09) |
| B | `BigInt` end to end: core type and serde on both codecs, SQL, migrate, JSON Schema, MCP, TypeScript and Dart clients, fail-closed policies | **shipped in 0.15.4** (merged 2026-10-09). Tests: `cratestack-pg` `bigint_end_to_end`, `bigint_end_to_end_rpc`, `bigint_policies`, `bigint_wire_shapes`; `cratestack-sqlite` `bigint_round_trip` |
| B13 | The generated TypeScript client driven against a real server (JSON and `@cratestack/cbor-node`, `@cratestack/link-batch`, a REST body and query, TanStack and RTK keys) | **pending** (colleague). Until then the TypeScript claim rests on the client-side suites in `crates/cratestack-client-typescript/tests/js` |
| C | `Int` becomes 32-bit: snapshot format 3, digest domains `v2`, the `int-to-bigint` codemod | **pending** (colleague); starts from design §7, "What C inherits from B" |
| Docs and skills | The `cratestack-docs` pages and `cratestack-skills` entries named in design §4.4 | **pending** |

The ADR required B and C to ship together, or a hand edit from `Int` to
`BigInt` would be a `Lossy` `ALTER` to the same type; B shipped alone in 0.15.4
regardless. Until C lands, `Int` is still an `i64`, and 0.15.4's changelog entry
for B says so. Separately, `Int @db.SmallInt` / `@db.Integer` (Unreleased, #1448) bind one field
to an existing `smallint` / `integer` column without waiting for C.

### 🚧 PostgreSQL 18 and 19 features, gated by `postgres_min_version` ([#1452](https://github.com/cratestack/cratestack/issues/1452))

| Item | Scope | Status |
| --- | --- | --- |
| 1 | `postgres_min_version` and `@default(uuidv7())` | ✅ landed ([#1575](https://github.com/cratestack/cratestack/pull/1575)) |
| 2 | `ADD CONSTRAINT .. NOT VALID`, then a `_validate` migration | ✅ landed ([#1578](https://github.com/cratestack/cratestack/pull/1578)) |
| 3 | PG19 `ON CONFLICT DO SELECT` | open |
| 4 | `RETURNING OLD` before-images | open (started, not pushed) |
| 5 | `WITHOUT OVERLAPS` temporal keys | open |

### 🚧 The rest of the datasource-schema tickets

- [#1448](https://github.com/cratestack/cratestack/issues/1448): these are still open:
  - `Decimal[]`;
  - enum arrays;
  - `Json` stored as `jsonb` on writes.
- [#1449](https://github.com/cratestack/cratestack/issues/1449): composite keys on REST, RPC, the generated clients and relations. 🔵 This **needs a decision** on the wire shape of a composite key in a route and a client call. Until then, the generators refuse a composite-key model.
- `@@open` enums in the TypeScript and Dart clients. This is the follow-up to [#1416](https://github.com/cratestack/cratestack/issues/1416), which shipped the Rust client only.
- [#1380](https://github.com/cratestack/cratestack/issues/1380): a CBOR-only RPC router. Its first slice is [#1577](https://github.com/cratestack/cratestack/pull/1577), open for review. The ticket also has open follow-ups:
  - the subscribe route when a schema has a subscription op;
  - the WebSocket JSON path;
  - the TypeScript and Dart sockets;
  - the non-CBOR half of [#1309](https://github.com/cratestack/cratestack/issues/1309).
- These tickets are still open:
  - Bytes as CBOR byte strings in the Dart client and in bare procedure returns ([#1428](https://github.com/cratestack/cratestack/issues/1428), [#1427](https://github.com/cratestack/cratestack/issues/1427));
  - [#1444](https://github.com/cratestack/cratestack/issues/1444), [#1447](https://github.com/cratestack/cratestack/issues/1447) and [#1451](https://github.com/cratestack/cratestack/issues/1451), whose first slices shipped in 0.24.0.

### 🚧 COSE envelope and cbor-seq epics: what remains

These are still open under [#1030](https://github.com/cratestack/cratestack/issues/1030) and [#1029](https://github.com/cratestack/cratestack/issues/1029):

- the remaining slices of server chain mode ([#1008](https://github.com/cratestack/cratestack/issues/1008));
- Flutter `CoseSign1` through the FRB runtime ([#1011](https://github.com/cratestack/cratestack/issues/1011));
- the Dart halves of key pinning, resumable streams and signed subscriptions ([#1012](https://github.com/cratestack/cratestack/issues/1012), [#1019](https://github.com/cratestack/cratestack/issues/1019), [#1020](https://github.com/cratestack/cratestack/issues/1020));
- signed `/rpc/batch` uploads ([#1016](https://github.com/cratestack/cratestack/issues/1016));
- `CborPackedCodec` ([#1021](https://github.com/cratestack/cratestack/issues/1021));
- cbor-seq fuzzing ([#1024](https://github.com/cratestack/cratestack/issues/1024));
- IANA registration of CBOR tags 48900/48901 ([#1013](https://github.com/cratestack/cratestack/issues/1013)).

### 🧪 Human tests for `BigInt`

[#1159](https://github.com/cratestack/cratestack/issues/1159) to [#1165](https://github.com/cratestack/cratestack/issues/1165) cover the parts that automated tests cannot reach:

- devices and browsers;
- the Studio UI;
- VS Code;
- a real MCP client;
- live WireMock;
- the downstream upgrades.

### 🐞 Open bugs

- [#879](https://github.com/cratestack/cratestack/issues/879) — the governance
  check treats a `#` inside a fenced code block as a heading and truncates the
  section.
- [#932](https://github.com/cratestack/cratestack/issues/932) — `cargo doc` never
  terminates when an `include_server_schema!` expansion is glob re-exported out
  of a private module.

---

## Database engines — the decision

**We investigated adding SeaORM and Diesel alongside sqlx. Both are ruled out.
sqlx stays. What ships instead is more *dialects*, not more ORMs.**

This is the part of the roadmap most likely to be proposed again by a
well-meaning newcomer, so the reasoning is recorded in full.

The full comparison of SeaORM, Diesel and sqlx, and the measured cost of a second dialect, are kept in the maintainers' records.

### 🔵 Needs a decision

- **Is MySQL/MariaDB support actually wanted**, or is Postgres-plus-embedded-
  SQLite the intended shape of the framework forever? Everything above assumes
  the promise in that error message is real. If it isn't, the honest fix is to
  delete the promise, not to keep it as a permanent IOU.
- **If yes: MySQL or MariaDB first?** They diverge exactly where it hurts —
  MariaDB has `RETURNING`, MySQL doesn't. Starting with MariaDB is dramatically
  cheaper and may create the illusion the harder half is done.
- **Server-side SQLite via sqlx** is a much smaller job than MySQL (SQLite has
  `RETURNING` since 3.35 and `ON CONFLICT`) and would let one schema run a
  single-tenant server without Postgres. Worth doing first?

---

## Under consideration

Sourced from `docs/design/`, ADR statuses, and the reserved-ADR list. None are
committed.

### Architecture

- **[ADR 0016 — Store SPI scope](docs/architecture/09-architecture-decisions.md)** is at
  **Proposed**. How far the store SPI should reach is an open architectural
  question with a written analysis and no decision. 🔵
- **ADR 0007–0010 are reserved but unwritten**: migration strategy, relation
  loading, privileged operations, multi-framework support. (0006, COSE envelope
  modes, was accepted on 2026-09-24.) The ADR index already warns the *titles*
  are stale. Each is a real decision someone eventually has to make. 🔵

### Capability gaps

Comparing against what mature schema-first frameworks in other ecosystems ship
(ZenStack v3 was the specific prompt for this review — see below), three gaps
stand out that CrateStack genuinely lacks:

- **Polymorphism / model inheritance.** CrateStack has `mixin` + `@use(...)`,
  which is field reuse, not a type hierarchy. There's no delegate-model or
  single-table-inheritance story. This is the largest modelling gap.
- **OpenAPI emission.** `docs/design/wiremock-stubs.md` notes "no OpenAPI
  emitter" exists. The schema already carries everything one needs, and the
  WireMock emitter proves the traversal works.
- **Client capability slicing.** CrateStack has server-side route suppression;
  narrowing what a *generated client* can express is a different axis.

Smaller ideas filed and unclaimed:

- [#1305](https://github.com/cratestack/cratestack/issues/1305): a drift check that covers policies and validators.
- [#1306](https://github.com/cratestack/cratestack/issues/1306): list-length validators.
- [#1308](https://github.com/cratestack/cratestack/issues/1308): a compact contract-lock layout.
- [#1309](https://github.com/cratestack/cratestack/issues/1309): documenting a CBOR-only server.
- [#1310](https://github.com/cratestack/cratestack/issues/1310): the size cost of `Bytes` over JSON.
- [#1505](https://github.com/cratestack/cratestack/issues/1505): expression upserts.
- [#1506](https://github.com/cratestack/cratestack/issues/1506): a `json` (not `jsonb`) column.
- [#1507](https://github.com/cratestack/cratestack/issues/1507): writable `query` blocks.
- [#1508](https://github.com/cratestack/cratestack/issues/1508): resumable SSE with `Last-Event-ID`.

The React Native and Redux gaps that review also surfaced are no longer
"under consideration" — they are scoped in
[#893](https://github.com/cratestack/cratestack/issues/893).

### Deferred / known

- Exact typed non-Rust client generation across arbitrary projection shapes is
  still stabilizing.
- The embedded backend does not enforce `@@allow` / `@@deny`. **This is a design
  decision, not a gap** — clients are untrusted; authorization is the server's
  job. It is listed here only because it gets reported as a bug.

---

## The road to 1.0

🔵 **Undecided, and genuinely a maintainer call.**

There is currently no written definition of what 1.0 means for CrateStack — no
milestone, no criteria, no target. Given the release cadence (twenty-three minor
lines, 0.2 through 0.24, in seven months) and that breaking changes still
land in minors, the useful question isn't "when" but "what has to be true".

Candidate gates, offered as a starting point and **not** as a decision:

- [ ] The four OpExecutor slices land, so an operation is visible whole at L3.
- [ ] Wire-contract stability commitment — what may break in a minor after 1.0?
- [ ] The `db =` promise resolved either way (MySQL ships, or the promise is withdrawn).
- [ ] ADR 0016 decided; ADR 0007–0010 written or formally retired.
- [ ] Non-Rust client generation exact across arbitrary projection shapes.
- [ ] A deprecation policy, since four facades and 15 npm packages version together.

---

## How to influence this

- **Something here matters to you?** Comment on the linked issue, or
  [open one](https://github.com/cratestack/cratestack/issues/new/choose).
  Real use cases move priorities more than anything else.
- **Want to build one of these?** Start with
  [Your first contribution](docs/contributing/first-contribution.md), then say so
  on the issue before you start.
- **Think something here is wrong?** That's a documentation issue and a welcome
  one. This file is maintained by hand and will drift.

Nothing on this page is a commitment. Items marked 🔵 are open questions, not
plans — if you need one resolved to build something, say so and it gets decided.
