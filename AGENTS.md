# CrateStack agent instructions

CrateStack is a Rust-native, schema-first framework. A `.cstack` schema and a compile-time macro
generate the models, routes, procedures, policies and clients of one of three deployment roles.
Start at [README.md](README.md). The architecture is in [docs/architecture/](docs/architecture/README.md).

## Commands

- `just all-checks` is the pre-PR gate: fmt, clippy with `-D warnings`, check, `just lint` and
  `cargo deny check`. Run it rather than the single commands.
- `cargo test --workspace --exclude embedded_flutter_native` runs the tests. The Postgres tests
  skip without a database; `just test-pg` runs them against Docker Postgres.
- The other commands and the traps: [docs/build-and-test.md](docs/build-and-test.md).

## Rules

1. Never add `--all-features`: it does not compile.
2. Never test with `-p cratestack`: it is an empty vitrine crate and gives a false green. Use
   `-p cratestack-pg` or `-p cratestack-sqlite`.
3. The four facades stay disjoint. No code crosses between the entry macros
   ([docs/facades.md](docs/facades.md)).
4. REST and RPC ship together, in the same pull request, with every generated client. MCP is
   exempt (ADR 0002 D5).
5. A user-facing change names its docs and skills companions in section 9 of the pull request
   template (`just verify-parity-declaration`).
6. Direct `sqlx` use is correct in this repository. Do not remove it.
7. A source file stays under about 200 lines. A changelog entry goes under `## Unreleased`.
8. Where a vendored skill in `.claude/skills/` disagrees with these rules, these rules win.

The rules in full, with their reasons: [docs/conventions.md](docs/conventions.md).
Versions and releases: `just bump VERSION`, then the "Prepare Release" workflow
([docs/build-and-test.md](docs/build-and-test.md)).

<!-- BEGIN: AI Governance stanza (managed by ADORSYS-GIS/ai-governance) -->
## AI Governance

AI may accelerate the work, but humans own intent, verification, and consequences.
AI output is not truth: review AI-generated code as untrusted, and never submit work you cannot explain.

When opening issues or pull requests in this repo:

- Use the provided **issue forms** (Epic, User Story, Dev Ticket) and the **pull request template** — do not open blank issues/PRs.
- Fill in the **AI Usage Declaration** honestly (what AI was used for, what you verified).
- Include a **source-of-truth link** (a URL or `#123` reference). No source of truth means the work is not ready.
- Provide **verification evidence** (commands, logs, links, or checked verification boxes). No evidence means it is not done.

Source of truth and full doctrine: https://adorsys-gis.github.io/ai-governance/
This stanza is intentionally thin — read the site; do not duplicate the doctrine here.
<!-- END: AI Governance stanza -->
