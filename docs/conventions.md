# Conventions

The rules every change to this repository follows, for people and agents. The checks that enforce them are listed in [build and test the workspace](build-and-test.md).

## Rules

- `unsafe_code = "forbid"` workspace-wide — declared once in the root `Cargo.toml`'s `[workspace.lints.rust]`
  and actually enforced: every workspace member opts in via `[lints]\nworkspace = true` (cratestack#523;
  `just verify-lints-optin` is the regression guard, wired as a CI job). Three FFI-boundary crates
  (`cratestack-cbor-napi`, `examples/react-nextjs-daisyui/napi`, `examples/embedded-expo/native` — napi-derive
  trampolines and a raw C-ABI export) manually override `unsafe_code = "allow"` instead, each with a comment
  explaining why (Cargo rejects combining `workspace = true` with a per-package override in the same
  manifest). `cratestack-cbor-wasm` and `cratestack-studio-ui` (wasm-bindgen) need no override — verified
  clean under the forbid. Standalone example/vitrine workspaces excluded from the root `[workspace] members`
  list (`cratestack-studio-ui`, the `no-database-verification*` crates, `client-only-verification`) declare
  the same `forbid` locally, since the root table can't reach a disjoint workspace.
- **Transport parity — REST and RPC ship together, never REST first.** Any feature that touches the
  request/response surface (query parameters, projections, per-request arguments, new response shapes,
  client call surfaces) must land on BOTH transports in the same PR — server dispatch, `RpcListInput`/
  `RpcGetInput` frame slots, AND every generated client (Rust/Dart/TS, plus swr/riverpod layers where
  they exist). The mechanism that makes this cheap: RPC dispatch synthesizes a real URL query string
  and re-enters the REST parsing/validation path (`cratestack-axum/src/rpc/synthesize.rs`), so the
  server side is usually one frame field + one `pairs.push`. History says this rule is needed: the
  `@computed` params surface shipped REST-only in v1 and closing the gap took three follow-up PRs
  (cratestack#724 and kin). If a transport is genuinely excluded, that is a design-doc'd,
  changelog'd decision — not an omission.
  **MCP is exempt, by decision (ADR 0002 D5, cratestack-docs `internals/mcp-operator-adr.md`,
  § "Transport parity").** The rule binds REST and RPC because both carry the *application API*.
  MCP (`cratestack-mcp`, behind the `mcp` feature of `cratestack-pg`/`cratestack-api`) carries an
  opt-in subset for agents — the `@mcp(tool)` procedures — so a new request-surface feature ships on
  REST and RPC and reaches MCP only when someone deliberately extends MCP. A feature missing from
  MCP is therefore not a parity gap; one missing from RPC still is.
- **Docs and skills parity — a feature is not done until all three repos agree.** A user-facing
  change has two companions, and they drift in opposite directions: `cratestack/cratestack-docs`
  (VitePress, for humans) goes stale, and `cratestack/cratestack-skills` (agent skills, installed
  with `npx skills add cratestack/cratestack-skills`) actively teaches coding agents to generate
  code against a surface that no longer exists — which is worse than a gap, because the agent is
  confident. Any PR that adds a `### ` entry under `## Unreleased` must therefore fill in section 9
  of the PR template with a link for each companion, or `n/a — <reason>`; a bare `n/a` is rejected.
  `just verify-parity-declaration` (CI job `docs & skills parity (declaration)`) enforces it.
  **Read what that gate actually proves:** it reads the PR body and nothing else. It cannot see the
  other two repositories, so a green run means somebody wrote down what they did — not that docs or
  skills are in sync. Which skill a change belongs in is mapped in the skills repo's `COVERAGE.md`.
- Rust source uses `snake_case` filenames (rustfmt convention); all other files are `kebab-case`.
- **200-LoC file ceiling:** there is an active, validated convention of keeping each source file under
  ~200 lines, splitting larger files by concern (this is why `macros/` and `axum/` are deeply nested).
  When adding code, prefer extending the existing fine-grained module layout over growing a file past
  the threshold. Refactor PRs are scoped per-crate.
- Don't commit generated build output, local DB state, or the studio tarballs (gitignored by design).
- Changelog entries go under the `## Unreleased` heading at the top of each declared changelog
  (`.ci/changelog-files.sh` — currently `CHANGELOG.md` and the `CHANGELOG.md` of `dart-packages/cratestack_cbor`, `cratestack_annotations` and `cratestack_builder`),
  never under the newest dated section. A release bump promotes `## Unreleased` into a dated section and
  re-seeds a fresh, empty one above it (`.ci/changelog-seed.sh`), so it's always there for the next PR.

### Vendored Rust skills (`.claude/skills/`)

Two third-party agent skills are committed under `.claude/skills/`, installed with the `npx skills`
CLI and recorded in `skills-lock.json`: `rust-best-practices` (apollographql/skills) and
`rust-async-patterns` (wshobson/agents). The lock holds each skill's source and a content hash but no
upstream commit, so the committed copies are the pin. They are copied **unmodified**, so
`npx skills update -p -y` can refresh them to upstream HEAD; review that diff like any other
third-party change before committing it. Their file names follow upstream, so the kebab-case naming
convention does not apply inside `.claude/skills/`.

They are general Rust advice. Where they disagree with this file, **this file wins**:

- **Gates.** The bar is `just all-checks` / `just lint` (above), not the skill's
  `cargo clippy --all-targets --all-features --locked`. `--all-features` does not compile in this
  workspace (see "Plain tests" above).
- **No `#![deny(missing_docs)]`.** The workspace lints are `[workspace.lints]` in the root `Cargo.toml`;
  don't add crate-level lint denials the rest of the workspace doesn't carry.
- **`unwrap`/`expect`.** Not banned outside tests here; clippy as `just lint` runs it is the rule. Prefer
  `?` and typed errors on fallible paths, and keep an `expect` only for a genuine invariant, with a
  message that says which.
- **Tests.** "One assertion per test" does not apply: PG and end-to-end tests here assert a whole
  scenario (a stream of frames, a commit and its retry) in one test because setup is expensive. Name
  tests for the behaviour they prove.
- **Dependencies.** Don't copy the async skill's quick-start `Cargo.toml` (`tokio = { features =
  ["full"] }`, `anyhow`, …). Add dependencies through `[workspace.dependencies]` with the narrowest
  features that build. `cratestack-core` and the client crates must still build for
  `wasm32-unknown-unknown`, and `anyhow` belongs in binaries only.
- **Files.** The 200-LoC ceiling and the facade disjointness rule above outrank any
  "extract a function / keep it together" advice in the skills.

<!-- BEGIN: AI Governance stanza (managed by ADORSYS-GIS/ai-governance) -->

## Direct sqlx use is correct here — do not "fix" it

Downstream consumers of this framework operate under a policy that bans hand-written SQL and direct
`sqlx` dependencies in favour of the generated model client (webank-context ADR 0038). **That policy
explicitly exempts this repository**, which is the layer that wraps sqlx: `cratestack-sqlx`,
`cratestack-pg` and `cratestack-cli` depend on and re-export sqlx by design, and the SQL builders in
`crates/cratestack-sqlx/src/query/` are the implementation the policy points consumers at.

Recorded here so a future reader does not mistake this for the drift that policy is aimed at. If you
are consolidating sqlx usage, consolidate it — but do not remove it, and do not route it through a
facade that does not exist.

Two gaps that policy named as blocking its consumers were filed against this repo. Both are
closed; know the fixes when touching the relevant code:

- **A server-internal write path** — closed in 0.7.10 (#486, ADR 0038 blocker B1). Writes are still
  gated through the model's `@@allow` policies identically for a procedure and for the generated
  route, but a policy can name `auth().isSystem()`, which only a context from
  `cratestack_core::SystemContext::for_service("...")` satisfies, so server code can write through
  the ORM without opening that action to end users. A route that must not exist at all is
  suppressed with `@@internal("action")` on REST, RPC and every generated client (0.8.14, #743).
- **Per-call-site `ON CONFLICT DO NOTHING`** — closed in 0.7.10 (#487, ADR 0038 blocker B3).
  `.upsert(input).do_nothing()` (`crates/cratestack-sqlx/src/query/write/upsert_do_nothing*.rs`)
  returns `UpsertOutcome::Inserted` or `UpsertOutcome::Existing` and never mutates a settled row,
  whatever the descriptor's `upsert_update_columns`.

## Code Conventions

- Files: `kebab-case` (Rust: `snake_case` per `rustfmt`)
- Public types: `PascalCase`
- `Cargo.toml` edition: `2024`
- **Transport parity: REST and RPC ship together, never REST first.** Any request/response-surface
  feature (query params, projections, per-request arguments, client call surfaces) lands on both
  transports in the same PR — server dispatch, RPC frame slots, and every generated client. RPC
  dispatch re-enters the REST parse/validate path via query synthesis
  (`cratestack-axum/src/rpc/synthesize.rs`), so server-side parity is usually one frame field + one
  `pairs.push`. A genuinely excluded transport is a documented decision, not an omission. MCP is
  one, decided (ADR 0002 D5): it carries an opt-in subset of procedures for agents, not the
  application API, so a feature reaches MCP only when someone deliberately extends MCP.
- **Docs and skills parity: a feature is not done until all three repos agree.** A user-facing
  change has two companions — `cratestack/cratestack-docs` (VitePress site, for humans) and
  `cratestack/cratestack-skills` (agent skills, `npx skills add cratestack/cratestack-skills`).
  They fail differently: docs go stale, while stale skills actively teach coding agents to emit
  code against a surface that no longer exists. Any PR adding a `### ` entry under
  `## Unreleased` must fill in section 9 of the PR template with a link per companion, or
  `n/a — <reason>` (a bare `n/a` is rejected). Gate: `just verify-parity-declaration`. It reads
  the PR body only — it cannot see the other repositories, so green means "declared", not
  "in sync". The feature-to-skill map is `COVERAGE.md` in the skills repo.

## Lints

- `unsafe_code = "forbid"` (workspace-level)
- Clippy runs with `-D warnings` in `just all-checks`
