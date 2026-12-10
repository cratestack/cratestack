# Build and test the workspace

This page lists the commands to build, test and check the CrateStack workspace. It also lists the traps that make a run look green when it is not. The contribution workflow is in [CONTRIBUTING.md](../CONTRIBUTING.md).

Building from source:

```bash
# --exclude embedded_flutter_native: that crate needs flutter_rust_bridge-generated
# glue that isn't checked in, so a bare --workspace build fails on a fresh checkout.
cargo build --workspace --exclude embedded_flutter_native
cargo test  --workspace --exclude embedded_flutter_native
just all-checks     # the canonical pre-PR gate: fmt, clippy, check, cargo-deny
```

Never pass `--all-features`: it does not compile. It turns on
`cratestack-client-flutter`'s `frb-glue` feature, which needs the same
uncommitted `flutter_rust_bridge` glue (E0583), and `cratestack-pg`'s
`crypto-aws-lc-rs`, an empty feature that exists only to fail loudly rather
than let `install_fips_crypto_provider` report success without installing a
FIPS provider ([#334](https://github.com/cratestack/cratestack/issues/334)).

## Tools

`mise.toml` pins the tools CI uses: the Rust toolchain, Node, Python, Flutter, Dart, Trunk,
wasm-bindgen and cargo-zigbuild. Run `mise install` once, then `mise exec -- <command>` (or activate mise in your
shell). For example, the studio UI that `cratestack-studio`'s `api_smoke` tests serve:

```bash
cd crates/cratestack-studio-ui && mise exec -- trunk build --locked
```

The `mise-pins` CI job (`just verify-mise-pins`) fails when a pin differs from what CI installs.
CI's Trunk, Flutter and Dart installs read their versions from `mise.toml`.

## Commands

Most workflows are encoded in the `justfile` (`just --list`). The important ones:

> **Linux prerequisite:** the workspace includes the `tauri-*` example crates, whose Linux backend pulls
> `glib-sys`/`webkit2gtk-sys` — so a fresh `--workspace` build/test on Linux needs the GTK/WebKit dev
> packages installed (`libgtk-3-dev`, `libwebkit2gtk-4.1-dev`, …). macOS uses the system WebKit and needs
> nothing extra. The rustdoc CI job sidesteps this by building the framework crates by name, not `--workspace`.

- **Pre-PR gate:** `just all-checks` — runs `cargo fmt`, `cargo fix`, `cargo clippy --fix -D warnings`,
  `cargo check --all-targets`, `just lint`, and `cargo deny check`, all scoped `--workspace --exclude
  embedded_flutter_native`. This is the canonical formatting + lint pass; run it before opening a PR.
  (Deliberately **not** `--all-features` — see the plain-tests note below.)
  The trailing `just lint` — the same no-`--fix` command CI's clippy job runs — is what makes a green
  `all-checks` actually predictive of CI (cratestack#775). It is not redundant with the `--fix` clippy
  line: `--fix` demotes a `-D warnings` error to a warning whenever the crate still compiles, so a lint
  with no machine-applicable rewrite passes `--fix` silently *and* leaves no working-tree diff. Measured:
  with such a violation present, `just lint` exited 101 while `all-checks` exited 0 on the same tree.
  Consequence, by design: `all-checks` now fails on lint drift `--fix` used to absorb.
- **Build:** `cargo build --workspace --exclude embedded_flutter_native` (the Flutter native crate needs
  flutter_rust_bridge-generated glue that isn't checked in — see the test note below).
- **Plain tests (no DB):** `cargo test --workspace --exclude embedded_flutter_native`. PG-backed
  integration tests (`banking_*` bar `banking_rate_limit`, and `policy_db_*`) **skip silently** when
  `CRATESTACK_TEST_DATABASE_URL` is unset — a green run here does *not* mean full coverage.
  Two flags to avoid: `embedded_flutter_native` needs flutter_rust_bridge-generated glue that isn't
  checked in (hence the `--exclude`, mirroring the `just` recipes), and `--all-features` does not
  compile — for two reasons, neither of them the decimal backends. It turns on
  `cratestack-client-flutter`'s `frb-glue` feature, whose `mod frb_generated;` is the same
  uncommitted glue (E0583) — and `--exclude` cannot help there, it is a framework crate, not an
  example. It also turns on `cratestack-pg`'s `crypto-aws-lc-rs`, a deliberately empty feature
  (`crates/cratestack-pg/Cargo.toml`) whose entire purpose is to hard-`compile_error!`
  (`crates/cratestack-pg/src/lib.rs`) rather than let `install_fips_crypto_provider` return `Ok(())`
  without installing a FIPS provider, as it once did (cratestack#334). The `decimal-*` backends are
  **not** a reason any more: since cratestack#505 any combination of them may be selected — see
  "Decimal backend selection: additive, not mutually exclusive" below.
- **PG-backed tests:** `just test-pg` — brings up the Postgres container from `compose.yml` (port `55432`),
  runs the full suite, and tears the container down on exit even on failure. `just test-pg-only` is the
  faster inner loop (server facade only). `just test-pg-tc` uses ephemeral per-binary testcontainers
  (what CI uses; stronger isolation, per-binary spin-up cost).
- **Single test:** `cargo test -p <crate> <test_name>`, or under PG:
  `just test-pg-only -- <test_name>` (extra args pass through to `cargo test`). Note: `just test-pg`
  hardcodes `--workspace`, which conflicts with `-p`, so use `test-pg-only` to scope to one crate.
- **Browser (OPFS) tests:** `just test-opfs` runs `cratestack-sqlite`'s `tests/opfs_store_wasm.rs` in a
  Dedicated Worker in headless Chrome. It needs `wasm-bindgen-cli` at the lockfile's `wasm-bindgen`
  version and a chromedriver of Chrome's major version (`CHROMEDRIVER=/path`). Not in CI yet.
- **Release validation:** `just release-check` (check + tests, run once; `SKIP_TESTS=1` overrides).
  It does *not* retry — the `generated_routes_emit_tracing_events` flake it used to absorb was
  fixed for real and the retry loop removed (#417).
- **Version bump:** `just bump 0.x.y` rewrites every `Cargo.toml` version literal and refreshes the lock.
- **Release:** `just release 0.x.y` (bump → validate → publish in topo order → tag; `PUSH=1` to push).
  Do not hand-maintain publish order — it is topo-sorted from `cargo metadata` at recipe time.
- **CLI:** `cargo run -p cratestack-cli -- <check|generate-dart|generate-typescript|generate-wiremock|studio|migrate|diff|print-ir|contract>` (`studio` takes `<init|run|eject>`; `migrate` takes `<diff|baseline>`)
- **Regenerate committed example clients:** `just regen-examples` — rewrites the two committed generated
  clients (`examples/flutter-riverpod/client` via `generate-dart --preset riverpod`, and
  `examples/react-vite-swr/client` via `generate-typescript --swr`) in place. Takes an `*args=''`
  passthrough (same shape as `just check`): CI's `flutter (flutter-riverpod example)` and
  `js (react-vite-swr example)` drift-check steps call `just regen-examples --check` directly, so the
  recipe *is* the CI check, not a hand-copied third invocation — they cannot copy-paste diverge. Run
  `just regen-examples` (no args) locally after changing a Dart or TypeScript codegen template, review
  `git diff`, and commit the result.

### Critical test gotcha

`-p cratestack` selects an **empty documentation-only vitrine crate**, not a real package — it will
return a false green. Always target `-p cratestack-pg` (server facade) or `-p cratestack-sqlite`
(embedded facade) explicitly. Likewise `embedded_flutter_native` is excluded from workspace test runs
(`--exclude embedded_flutter_native`) because of flutter_rust_bridge toolchain requirements.

**On rootless Docker, every testcontainers-backed suite skips and still prints `ok`.**
`testcontainers-rs`/`bollard` don't read `docker context` — they default to
`unix:///var/run/docker.sock` — so the container never starts, `connect_or_skip()` reads that as "no
database", and the skip reports as a pass. `docker info` succeeding proves nothing: that's the CLI,
which *does* read the context. Export the endpoint (derived, not hardcoded — the value encodes a uid)
and make a skip fail loudly:

```bash
export DOCKER_HOST="$(docker context inspect --format '{{.Endpoints.docker.Host}}')"
export CRATESTACK_REQUIRE_DB=1      # or CRATESTACK_REQUIRE_REDIS=1
```

To tell a skip from a pass after the fact, read `finished in` rather than the summary line — both say
`ok`, but a real PG binary takes seconds and a skipped one reports `0.00s`. Prefer `--test-threads=1`
for PG binaries; parallel testcontainers hit a rootless port-bind race that mimics a test failure.
Full write-up in `CONTRIBUTING.md`, "Rootless Docker: `DOCKER_HOST` and the false green".

## Which tests need a database

- PG integration tests (`banking_*` bar `banking_rate_limit`, and `policy_db_*`; the
  `generated_client_rust*` suites need no database) require either:
  - `just test-pg` — brings up `compose.yml` Postgres, tears down on exit
  - `CRATESTACK_TEST_DATABASE_URL=...` + manual `docker compose up -d postgres`
  - `just test-pg-tc` — ephemeral containers per test binary (CI default)
- Tests that need a newer server than the default (`uuidv7()` needs PostgreSQL 18, cratestack#1452) read
  their own variable, `CRATESTACK_TEST_DATABASE_URL_PG18` (for example
  `postgres://postgres:pw@127.0.0.1:5433/postgres`), and skip cleanly when it is unset, whatever
  `CRATESTACK_TEST_DATABASE_URL` points at. `crates/cratestack-pg/tests/uuidv7_default.rs` is the one so far.
- `embedded_flutter_native` is excluded from `--workspace` builds and tests because its
  `flutter_rust_bridge`-generated glue (`src/frb_generated.rs`) is not checked in, so a bare
  `--workspace` run fails with `E0583`. (Its underscored crate name is a separate
  `flutter_rust_bridge` cargokit requirement, not the reason for the exclusion.)

## Studio UI build

`cratestack-studio-ui` is a Trunk-built `wasm32` app, **excluded** from the workspace (`exclude` in root
`Cargo.toml`) so developers aren't forced onto the wasm toolchain. It's bundled into the served binary via
`just bundle-studio-ui` (requires `trunk` + the `wasm32-unknown-unknown` target) and shipped as gitignored
tarballs that `cargo publish` includes explicitly. `just publish-studio` re-bundles before publishing.

## Wasm Build Requirements

`cratestack-rusqlite` builds to `wasm32-unknown-unknown` but needs a wasm-capable clang:

- **macOS**: `brew install llvm && export CC=/opt/homebrew/opt/llvm/bin/clang`
- **Ubuntu/Debian**: `sudo apt-get install clang lld`

Apple Xcode clang lacks the wasm32 backend.

## VS Code Extension

```sh
cd packages/cratestack-vscode
pnpm install
pnpm run test:smoke
pnpm run package:vsix      # stages server binary first
```

## Version Bumping

Use `just bump NEW_VERSION` — it rewrites every `Cargo.toml` in the repo, every `packages/*/package.json`,
the `dart-packages/*` pubspecs and podspecs, and refreshes `Cargo.lock` and `pnpm-lock.yaml`.

## Release

The preferred path is the "Prepare Release" workflow (`prepare-release.yml`): it opens the bump PR, and
merging it tags (`cut-release-tag.yml`) and publishes (`release-cli.yml`). `just release VERSION` is the
local fallback, including topo-sorted crate publish order. See `RELEASE.md` for details.

## Related

- [CONTRIBUTING.md](../CONTRIBUTING.md)
- [Conventions](conventions.md)
