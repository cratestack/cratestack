<!-- Split out of ROADMAP.md, which stays under the 2,400-word page limit. -->

[Back to the roadmap](../ROADMAP.md)

# `Int` and `BigInt` as built-in integer types: `BigInt` shipped in 0.15.4, the `Int` cutover is pending ([#1130](https://github.com/cratestack/cratestack/pull/1130))

Accepted on 2026-09-30 as [ADR 0019](architecture/09-architecture-decisions.md),
with the per-target changes, diagrams and the three-PR plan in
[`docs/design/int-and-bigint.md`](design/README.md) (§7). The ADR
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
