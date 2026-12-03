# 9. Architecture decisions

CrateStack records its decisions as ADRs, in one numbering series across repositories. This page
indexes them. ADRs 0011 to 0019 are kept in the maintainers' private context repository, so the
index below names them without a link.

## Where ADRs live

The ADR series is **shared across two repositories**, split by audience:

- **`cratestack-docs/internals/*-adr.md`** — decisions that shape the *user-visible* surface
  (`.cstack` grammar, transport semantics, migration behaviour). Published to
  <https://cratestack.dev/internals/>, and referenced from this repo by URL.
- **`adr/cratestack/NNNN-slug.md`** in the maintainers' private context repository (in `docs/adr/` here until 2026-12-03) — decisions about the *internal shape* of the workspace:
  crate boundaries, dependency direction, where a concern is allowed to live. These have no
  user-facing surface and would be noise on the docs site.

Both halves draw from **one numbering series**, so a number identifies a decision unambiguously
regardless of which repo holds it.

## Numbering

| Range | Status |
|---|---|
| 0001–0005 | Written, in `cratestack-docs/internals/` |
| 0006 | **Accepted** (2026-09-24), in `cratestack-docs/internals/cose-envelope-adr.md` — COSE envelope modes and key management (proposed in [cratestack-docs#95](https://github.com/cratestack/cratestack-docs/pull/95), accepted in [cratestack-docs#99](https://github.com/cratestack/cratestack-docs/pull/99); the maintainer's decisions are recorded in #1003) |
| 0007–0010 | **Reserved** by ADR 0001's "Follow-Up ADRs" list — unwritten, do not reuse |
| 0011–0019 | This repo's internal-shape series |
| 0020 | **Proposed**, in `cratestack-docs/internals/sync-engine-adr.md` — offline sync engine (user-visible protocol and the proposed `@@sync` attribute, so it lives with the user-facing half). Context: [docs/design/sync-engine.md](../design/README.md) |
| 0021 | **Proposed**, in `cratestack-docs/internals/auth-seam-adr.md` — pluggable authentication: the `AuthProvider` seam (refusal envelope on every transport, principal contract, canonical request, MCP credential presence, provider chain, conformance kit, independence from auth libraries). Epic [#1243](https://github.com/cratestack/cratestack/issues/1243) |
| 0022 | **Proposed**, in `cratestack-docs/internals/authn-requirements-adr.md` — authentication requirements in the schema: the `@authn` procedure attribute (freshness, `amr`, `acr`) and RFC 9470's step-up refusal on every transport. Epic [#1244](https://github.com/cratestack/cratestack/issues/1244) |
| 0023 | **Accepted** (2026-11-08, decided under delegation by the maintainer), in `cratestack-docs/internals/multi-file-schemas-adr.md` — multi-file schemas: `part` / `part of` and `import`. Context: [docs/design/multi-file-schemas.md](../design/README.md). Epic [#910](https://github.com/cratestack/cratestack/issues/910) |
| 0024– | Next free number, in whichever repo the decision's audience dictates |

The gap is deliberate. ADR 0001 (`cratestack-docs/internals/core-architecture-adr.md`) names five
planned ADRs at 0006–0010 (COSE envelope modes, migration strategy, relation loading, privileged
operations, multi-framework support). Only 0006 has been written since — in `cratestack-docs`,
because it sets the wire format. Squatting 0007–0010 would either collide later or silently retire
four planned decisions. Note the reservation list is
already stale in its *titles* — the written ADR 0003 is "SQL Views as Projections of Models",
while the list predicted "Permission Expression Semantics" — so treat it as a topic reservation,
not a promise about content.

**Before adding an ADR:** take the next free number across *both* repos, not just this directory.

## Index

| # | Title | Status |
|---|---|---|
| 0011 | Architecture layer model | Accepted |
| 0012 | No IoC container | Accepted |
| 0013 | Facade disjointness invariant | Accepted |
| 0014 | Layer direction enforcement | Accepted |
| 0015 | OpExecutor as the L3 execution layer | Accepted (amended) |
| 0016 | Store SPI scope | Proposed |
| 0017 | Remove gRPC/protobuf support | Accepted |
| 0018 | CrateStack as an ORM is a supported posture | Accepted |
| 0019 | `Int` and `BigInt` as built-in integer types | Accepted (PR A and B shipped in 0.15.4; PR C, the `Int` cutover, not landed) |

Context for 0011–0016: [docs/design/layering.md](../design/README.md).
Context for 0019: [docs/design/int-and-bigint.md](../design/README.md).
