## Unreleased

## 0.25.0 (2026-12-18)

<!-- TODO: edit this section from the seed below -->
<!-- seeded from v0.24.0..HEAD at e6f4bb0a2aa892d3357ffac2fa64f8047b88efeb -->

This is an auto-generated seed. Please rewrite into narrative prose describing
the changes in this release, grouped by concern. Refer to existing entries in
this file for the house prose style. Do not commit with this placeholder text.

### Changes

#### Features

- signed subscriptions over the cbor-seq binding in chain mode (refs #1020) (#1561)
- fetch and pin the server COSE keys at enrolment from TypeScript (#1012) (#1568)
- TypeScript client resumes a dropped signed stream (refs #1019) (#1567)
- verify signed streams and pin server keys from TypeScript (#1010) (#1559)
- signed offline queue, sealed at creation with the counter persisted atomically (Refs #1015) (#1550)
- stream list-returning REST procedures as cbor-seq (refs #998) (#1544)
- classify cbor-seq frames and run the shared vectors (refs #1009, #1024) (#1558)
- fetch and pin the server's COSE keys at enrolment (#1012) (#1557)
- verify signed @stream chains, Verified and Optimistic consumption (refs #1009) (#1553)
- stream list-returning REST procedures as application/cbor-seq (#997) (#1548)
- signed subscriptions as a verified chain (refs #1020) (#1562)
- make field names in decode error details an opt-out feature (#1593)
- FlutterRuntime::with_envelope seals and opens through the Rust client (refs #1011) (#1551)
- NOT VALID then VALIDATE CONSTRAINT at postgres_min_version 18 (#1452 item 2) (#1578)
- @@open enums decode an unknown ordinal as Unrecognized(n) in the Rust client (#1416) (#1573)
- typed Postgres builders for composite primary keys (refs #1449) (#1565)
- read policy string literals with one scanner and refuse ambiguous spellings (refs #1392) (#1572)
- accept application/cbor-seq request bodies on /rpc/batch (#1000) (#1554)
- composite primary keys (@@id) for embedded models (#1571)
- null-safe row match on read builders, COLLATE "C" ordering, relation_none and partition-pruning pg tests (#1564)
- 16- and 32-bit integer columns, `Int @db.SmallInt` / `@db.Integer` (refs #1448) (#1579)
- array columns for list-valued scalar fields on Postgres (refs #1448, #1450) (#1569)
- postgres_min_version datasource setting and @default(uuidv7()) (#1575)
- resumable @stream producers and Rust client resume (refs #1019) (#1563)
- resumable signed streams, @stream(resumable) and Cratestack-Resume (refs #1019) (#1556)

#### Fixes

- cratestack check refuses the policy string literals the macros refuse (#1576)
- allow arc_with_non_send_sync on wasm32 in with_counter (just lint red on main) (#1570)

#### Documentation

- file the eight entries the v0.24.0 tag shipped under 0.24.0 (#1574)
- bring ROADMAP.md up to 0.24.0 and the current open work (#1581)

#### Chores

- bump github/codeql-action/upload-sarif (#1587)
- bump jsonschema from 0.64.1 to 0.65.0 (#1589)
- bump the cargo-minor-patch group across 1 directory with 18 updates (#1594)
- bump the npm-minor-patch group (#1586)
- bump webpack-dev-server (#1583)
- bump @modelcontextprotocol/inspector (#1584)
- bump the npm-minor-patch group across 7 directories with 7 updates (#1590)
- bump vite (#1585)

#### Refactoring

- tauri examples use the generated store bootstrap and delete (refs #1382) (#1552)

#### Tests

- seed and extend the cbor-seq chunk decoder fuzz target (#1560)
- pin `cratestack check` as a reader of the policy attributes (fixes main) (#1580)
- run the shared cbor-seq conformance vectors through the Dart scanner (#1549)
- assert SQLSTATE 42501 in the insert_if_absent privilege test; cargo fmt after #1565 (#1566)
- row-lock read tests skip without Postgres instead of failing (#1596)
- browser tests for store bootstrap and opfs delete_store (#1555)

## 0.24.0 (2026-12-10)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.23.1 (2026-12-05)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.23.0 (2026-12-05)

### `cratestack_cbor`: the page can name where the web wasm is

A Flutter web release that serves its files from its own folder (its
`assetBase`, such as `v/<id>/`) broke the web codec: `createCborCodec()` looked
for `cratestack_cbor_wasm.js` only relative to the page's base URL, under
`packages/...` and `assets/packages/...`, so every generated client's first
call failed. The page now names the folder in a
`<meta name="cratestack-cbor-wasm-base" content="...">`, and only that folder
is tried. The error message, which pointed to a README section that did not
exist, now says how. Pages without the tag load as before.

## 0.22.0 (2026-12-03)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares. The workspace's
  `DateTime` is now `cratestack::DateTime` instead of `chrono`'s, but the bytes
  on the wire are the same RFC 3339 text, so generated Dart code and
  `decodeJson` read timestamps as before. The README is shorter: its long form moved
  to the documentation site (cratestack#1472).

## 0.21.1 (2026-12-02)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.21.0 (2026-11-21)

- No change to this package's code. From 0.21.0 a CrateStack server writes a
  schema `Bytes`, `Geography` or `Geometry` field as a CBOR byte string
  instead of an array of integers (cratestack#1425, #1426). `decodeJson` has
  handed a byte string over as a list of integers since 0.19.6, so generated
  Dart code reads both forms alike; new tests in `native_cbor_codec_test.dart`
  and `web_cbor_codec_test.dart` pin it on native and web. An app resolving
  this package below 0.19.6 breaks against a 0.21.0 server: upgrade it first.
  Dart still sends integer arrays, which servers accept.

## 0.20.6 (2026-11-20)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.20.5 (2026-11-20)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.20.4 (2026-11-16)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.20.3 (2026-11-16)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.20.2 (2026-11-15)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.20.1 (2026-11-15)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.20.0 (2026-11-15)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.19.8 (2026-11-15)

- Keystore callback signer for the COSE transport (cratestack#1151):
  `ExternalSigner.esp256(publicKey:, sign:, timeout:)` signs a `COSE_Sign1`
  (ESP256) with a P-256 key that never enters the process (Android Keystore,
  iOS Secure Enclave, WebCrypto). `sign` gets the complete to-be-signed bytes
  and returns a `SignOutcome` (`signature`, `cancelled`, `timedOut` or
  `failed(message)`); DER or raw `r || s` are accepted, and low-`s`
  normalisation and a verify-before-send check are done in Rust. `publicKey` is
  a SEC1 point (uncompressed or compressed) or a P-256
  `SubjectPublicKeyInfo` (the kid is derived from it); server keys
  (`CoseServerKey.p256Sec1`) remain SEC1 only.
  `timeout` is required and has no default; exceeding it is
  `CoseSignerTimedOut` and does not cancel the platform prompt. The three
  signer exceptions `CoseSignerCancelled`, `CoseSignerTimedOut` and
  `CoseSignerFailed`, reserved since 0.15.4, are now produced; a signature
  that is not a valid one by the key is `CoseMisuse`. Native and web.
  - **Sealed class.** `CoseSigner` gains a third subtype, so an exhaustive
    `switch` over it in your code needs an `ExternalSigner()` arm. Nothing else
    changes for existing signers.
  - **Regenerate the glue.** The flutter_rust_bridge glue gains
    `FlutterSignOutcome` and `FlutterClientEnvelope.esp256External`; the
    vendored wasm gains tagged signer outcomes on `ClientEnvelope.external`.
  - Tests: the four ESP256 request vectors now run through the Dart API (all
    17 request vectors seal byte for byte), the outcome kinds, and a live round
    trip with a software P-256 key. `pointycastle` is a **dev** dependency for
    that one test; the library has no crypto dependency.

## 0.19.7 (2026-11-14)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.19.6 (2026-11-14)

- Fix: `decodeJson` now writes a CBOR byte string (major type 2) as a JSON
  array of integers on both backends (cratestack#1359). The native backend
  used to throw a `CratestackCborCodecError` for the whole body
  (`invalid type: byte array`), because the JSON value it decodes into has no
  byte-string arm, and the web backend wrote a `Uint8Array` as an index-keyed
  object (`{"0":1,"1":35,...}`). This is how a server's 16-byte `Uuid` reaches
  generated Dart clients, whose `cratestackDecodeUuid` turns the 16 integers
  back into the canonical string. Behaviour change for direct callers of
  `decodeJson`: a body that used to throw, or to produce an index-keyed
  object, now decodes. Everything else decodes exactly as before, including
  tags, bignums and 64-bit integers (pinned against the previous decode).
  `encodeJson` is unchanged: it still writes a JSON string as a CBOR text
  string, which servers from this release accept for a `Uuid`. The
  `encode_json`/`decode_json` signatures are unchanged, so the bridge glue
  does not need regenerating.

## 0.19.5 (2026-11-12)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.
- Example app only: the Android build of `example/` moves its Gradle wrapper
  from 9.1.0 to 9.3.1 and its Android Gradle Plugin from 9.0.1 to 9.1.1, the
  minimums `flutter build apk` accepts on Flutter 3.50 (cratestack#1341). The
  published plugin ships no Gradle wrapper and builds with the consuming
  app's own Gradle, so nothing a dependent receives changes.

## 0.19.4 (2026-11-11)

- Security: the native and web codecs now refuse CBOR nested deeper than 128
  levels (arrays, maps and tags; a scalar is depth 0) with a
  `CratestackCborCodecError` instead of overflowing the stack on hostile
  input (cratestack#1315). The package inherits the default from the shared
  Rust codec (`cratestack-codec-cbor`) through both the native and the wasm
  backend; the limit is not configurable from Dart yet. Input that
  legitimately nests deeper than 128 levels is now refused.
- No other functional changes. The rest of this release (TypeScript COSE
  signing, cursor pagination for generated list routes) does not touch this
  package. Version kept in lockstep with the CrateStack workspace, which every
  published CrateStack artifact shares.

## 0.19.3 (2026-11-09)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.19.2 (2026-11-09)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.19.1 (2026-11-08)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.19.0 (2026-11-08)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.18.1 (2026-11-07)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.18.0 (2026-11-06)

- New: compact wire key payloads can be sealed. `CallBinding` gains
  `String? payloadType` (the type the request payload is sealed under, bound
  in the AAD; `null` is `application/cbor`, compact keys are
  `application/vnd.cratestack.compact+cbor`) and `List<String>? payloadAccept`
  (the types the answer may come back in). `ClientEnvelope.selectorHeaders(binding)`
  returns the `Cratestack-Payload-Type` / `Cratestack-Payload-Accept` headers
  to send when they are not the CBOR default (empty otherwise).
  `openResponse` takes the response's `Cratestack-Payload-Type` as
  `responsePayloadType` and `Opened` gains `payloadType`; a response type the
  call did not accept is `CoseRejected`, a type that cannot be sealed
  (`+cbor-seq`, an envelope, multipart) is `CoseMisuse`. The rules are the
  Rust client's, in `cratestack-cose`'s `CallBinding`; native (frb) and web
  (wasm) both carry them. Additive: a default call is byte-identical.

- New: `createCompactKeys(Uint8List tables)` and the `CompactKeys` interface
  (compact wire keys, `docs/design/compact-wire-keys.md`). Built from the
  `cratestackKeyTables` a generated client emits, it swaps a schema's field
  names for integer keys on the wire and back: `toCompact` / `fromCompact`
  over CBOR bytes, `toCompactJson` / `fromCompactJson` over JSON text, and
  `selector(op)` for the `Cratestack-Contract` header value. `direction` is
  the string `'request'` or `'response'`, so the method tear-offs fit the
  generated client's `CratestackCompactHooks` without a shared type. The
  native backend adds the opaque `FlutterCompactKeys` to the
  `flutter_rust_bridge` glue and the web backend a `CompactKeys` class to the
  wasm build (in the codec-only build too, not behind `cose`). Failures are
  `CratestackCborCodecError`. Additive: nothing existing changes.

## 0.17.2 (2026-10-31)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.17.1 (2026-10-31)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares. This release
  is about authentication on the server and in the generated clients
  (`@authn` and step-up, cratestack#1244; the `AuthProvider` seam,
  cratestack#1243), none of which this package exposes. The crates it builds
  on changed only additively: `cratestack-codec-cbor` gained a Rust
  `CborSeqChunkDecoder` for `application/cbor-seq` streams (not exposed
  here), and its error envelopes now carry optional extra members
  (cratestack#1208) without changing a byte of an envelope that has none,
  which `tests/error_envelope_bytes.rs` pins; `cratestack-cose`'s changes are
  server-side (a COSE signer's principal now reports `amr: ["pop"]`), so
  sealing and opening are unchanged.

## 0.17.0 (2026-10-28)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares. The crates
  this package builds on changed only additively: `cratestack-cose` gained
  standalone signed claim objects (cratestack#1231), which this package does
  not expose, and `cratestack-codec-cbor`'s encoding is unchanged.

## 0.16.0 (2026-10-23)

- `decodeJson` now refuses bytes after the first CBOR item, on the native
  and the web backend alike, instead of decoding the first item and
  ignoring the rest: `01 ff ff de ad` used to decode to `1` and now throws
  `CratestackCborCodecError`, whose message names how many bytes were left
  unconsumed. A unit enum variant sent as a one-entry map (`{"A": null}`)
  is refused the same way. Both backends call the shared Rust codec
  (`cratestack-codec-cbor`), which is where the check landed
  (cratestack#1153); a server running CrateStack 0.16.0 answers such a body
  with a 400, as it already did for JSON. Bytes a CrateStack encoder
  produced are always exactly one item, so they decode as before.

## 0.15.4 (2026-10-11)

- Test-only: the shared fixtures now pin a CrateStack `BigInt` (ADR 0019) as a CBOR text string
  (`i64::MAX`, `i64::MIN`, `2^53 + 1`, `0` and `-1`, byte for byte) through the native and web
  codecs. No library code changed: a text string already survives both JSON-text boundaries.
- New `package:cratestack_cbor/cose.dart`: seal requests and open responses
  of CrateStack's COSE signed transport (ADR 0006) from Dart, through
  `cratestack-cose` over the same backends as the codec (flutter_rust_bridge
  natively, `cratestack-cbor-wasm` on the web). `ClientEnvelope`,
  `HmacSigner` (COSE_Mac0) and `Ed25519Signer.fromSeed` (COSE_Sign1, in
  memory), `CoseServerKey`, `CallBinding`, and a sealed `CoseException`
  hierarchy. No Dart reimplementation of COSE, no crypto in `lib/`;
  codec-only apps are unchanged. The vendored native library and the
  vendored web `.wasm` now carry `cratestack-cose` (cratestack#1026): the
  stripped Linux x86_64 library grows from 956,096 to 1,417,784 bytes, and
  the web `.wasm` from 130,810 to 403,503 bytes (gzipped 48,667 to 168,114).

## 0.15.3 (2026-09-30)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.15.2 (2026-09-30)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.15.1 (2026-09-30)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.15.0 (2026-09-29)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.14.2 (2026-09-27)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.14.1 (2026-09-27)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.14.0 (2026-09-26)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.13.0 (2026-09-26)

- No functional changes to this package. Version kept in lockstep with the
  CrateStack workspace, which every published CrateStack artifact shares.
- The one workspace change that reaches this package's native side is
  byte-for-byte inert here: `cratestack-codec-cbor`, the codec this package
  ships through `cratestack-client-flutter`, gained an `encode_into` method
  for the COSE signing envelope (#1005, #1069), and `encode` now delegates to
  it. A test pins `encode_into`'s output to exactly what `encode` returns, so
  the bytes this package produces and accepts are unchanged.
  `cratestack-client-flutter` itself has no change since 0.12.0.

## 0.12.0 (2026-09-06)

- No functional changes to this package. Version kept in lockstep with the
  CrateStack workspace, which every published CrateStack artifact shares.
- The one workspace change that reaches this package's native side is inert
  here: `cratestack-client-flutter` — the frb-bridged crate this package's
  codec ships from — gained a `middleware` Cargo feature forwarding
  `cratestack-client-rust`'s pluggable HTTP transport (#926, #927). It is
  additive and off by default, adds nothing to the dependency graph unless
  enabled, and does not touch the CBOR bridge: the only diff in that crate is
  the feature declaration in its `Cargo.toml`, with no source change.

## 0.11.1 (2026-09-03)

- **`example/tool/verify_web_console.dart`'s headless-Chrome readiness check no longer flakes on a
  cold CI runner.** The DevTools-readiness deadline was a hardcoded 15s that a loaded runner could
  miss with zero diagnostics (Chrome's stderr was discarded, and nothing checked whether Chrome had
  already exited); this failed `just cbor-example-verify`'s web step three times in one day before
  clearing on a plain rerun. The deadline is now 60s by default (`--devtools-ready-timeout-seconds` /
  `CRATESTACK_CBOR_DEVTOOLS_READY_SECONDS`), a dead Chrome now fails immediately with its captured
  stderr and exit code instead of waiting out the deadline, and one automatic relaunch is attempted
  before giving up. Not a published-artifact change — this is example/CI tooling only, split into
  `example/tool/verify_web_console/*.dart` to stay under this repo's 200-line-per-file convention.
- **That same fix's first landing hung the job it was fixing** — reading `process.exitCode` to
  detect an already-exited Chrome opens a native exit-watch handle that keeps the Dart isolate alive
  until the process is truly reaped, and a bare `process.kill()` doesn't guarantee that. Every exit
  path now tears down deterministically (`ChromeProcess.shutDown`, escalating to SIGKILL) and
  finishes with an explicit `exit(code)` instead of trusting the event loop to drain on its own; a
  new `HardTimeoutWatchdog` (`--hard-timeout-seconds`, default 180s) is an in-process backstop, and
  `just cbor-example-verify` now also wraps the tool invocation in `timeout 300` as a second,
  OS-level line of defence.

## 0.11.0 (2026-09-03)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.10.1 (2026-09-01)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.10.0 (2026-08-31)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.9.4 (2026-08-30)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.9.3 (2026-08-30)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.9.2 (2026-08-30)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.9.1 (2026-08-29)

- **`lints` dev-dependency raised `^5.0.0` → `^6.0.0`**, matching every other package in this
  repo — this was the sole straggler. No lint violations surfaced in analyzable code. Stated
  precisely because it is weaker than a clean run: this package cannot be fully analyzed in a
  bare checkout, since it needs flutter_rust_bridge-generated glue that is not committed, so the
  analyzer's findings here are all missing-file errors rather than lint results.

- **Linux arm64 is blocked upstream in both halves, not just the Flutter
  one** (cratestack#823). The README's "Scope of this release", the library
  doc comment, this package's `UnsupportedError` message and
  `native_cbor_codec.dart`'s header all said that plain `dart test`/`dart
  run` "needs no Flutter bundling at all" and was therefore separately
  reachable on arm64 Linux. Measured, and it is not: this package declares
  `flutter.plugin.platforms`, which obliges `environment.flutter`, so a
  standalone Dart SDK fails with `Because cratestack_cbor requires the
  Flutter SDK, version solving failed` — for a pub.dev dependency, a
  `path:` dependency, and the package in place alike, and on x86_64 too.

  The standalone Dart SDK does ship arm64 Linux; that was the true half of
  the claim and it is not sufficient. Since Flutter publishes no arm64 Linux
  SDK on any channel, an arm64 user fails at `pub get` before
  `createCborCodec()` is called. Use `--no-native-cbor` for that target.
  Text only — no behaviour change.

- **The Linux arm64 `dart test`/`dart run` gap is now tracked on
  cratestack#823, not cratestack#563.** cratestack#563 — the ticket that built
  and published this package — was closed as completed on 2026-08-29, so the
  three places naming it as that gap's *open* home were pointing readers at a
  closed issue: `lib/cratestack_cbor.dart`'s library doc,
  `lib/src/native/native_cbor_codec.dart`'s header comment, and the
  `UnsupportedError` message a user actually sees on an unsupported host.

  Nothing about the gap itself changed. The Dart SDK does ship arm64 Linux, so
  the dev-mode `Isolate.resolvePackageUri` path is reachable there and throws;
  Flutter on arm64 Linux remains blocked upstream (no arm64 Linux SDK on any
  channel) rather than deferred. Text-only — no behaviour change, and every
  other cratestack#563 reference in this package is historical provenance and
  stays as it is.

## 0.8.15 (2026-08-28)

- **`createCborCodec()` is idempotent, and resolves its vendored library under
  `flutter test`** (cratestack#794). Three related fixes; the first is the one
  that turns a footgun into a non-issue.

  1. **A second `createCborCodec()` no longer throws `Bad state: Should not
     initialize flutter_rust_bridge twice`.** Any app that uses this package
     directly *and* has a generated `transport rpc` Dart client has two
     independent callers — its own code, and the generated client's RPC codec,
     which imports `package:cratestack_cbor` itself and cannot be handed an
     existing codec. Neither call site is wrong and neither can see the other.
     The returned `Future` is now memoized, so concurrent callers share one
     initialization instead of racing, and the `init` is guarded on
     flutter_rust_bridge's own state rather than on a flag private to this
     library, so a consumer that bootstrapped the bridge itself is respected
     too. Only a *successful* initialization is memoized: a failure is usually
     fixable in-process, and a memoized rejection would replay it forever.
     The web backend gets the same memoization — its second call was never
     fatal, but the race was identical.
  2. **New `isCborRuntimeInitialized`**, exported alongside `createCborCodec`
     on every platform. It reports the backend runtime's own state, so a
     consumer with its own bootstrap path can cooperate rather than guess.
  3. **`flutter test` can now resolve the vendored library with no
     `CRATESTACK_CBOR_NATIVE_LIB`.** `flutter_tester` does not implement
     `Isolate.resolvePackageUriSync`, so the dev-mode resolution strategy did
     not merely fail there, it threw `Unsupported operation`. Resolution now
     falls back to reading `.dart_tool/package_config.json` directly (walking
     up from the working directory, so nested directories and pub workspaces
     resolve too). This removes the reason consumers wrote a second bootstrap
     in the first place — the workaround for this gap is what created the
     double-init in (1). The package's own suite now runs under `flutter test`
     as well as `dart test`, in CI, with that env var explicitly unset.

## 0.8.14 (2026-08-27)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.8.13 (2026-08-26)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.8.12 (2026-08-24)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.8.11 (2026-08-24)

- **`flutter_rust_bridge` moves from 2.12.0 to 2.13.0.** This is the pin that
  decides which Flutter apps can depend on this package at all: a bare version
  is an exact pin in pub's grammar, so an app on any other flutter_rust_bridge
  version cannot add `cratestack_cbor` — `pub get` fails during version
  solving (cratestack#716). The pin cannot be widened (see below), so moving it
  is the only lever there is.

  **This is a breaking change for anyone currently on 2.12.0**, and a fix for
  anyone on 2.13.0. If you are pinned to a 2.13.0 *prerelease* such as
  `2.13.0-beta.6`, you are still blocked and need to move to stable 2.13.0 —
  pub excludes prereleases from ranges, so there is no constraint we can write
  that admits both.

  Verified end to end rather than by editing version strings: glue regenerated
  with codegen 2.13.0, `cargo build --features frb-glue`, the Dart round-trip
  harness, and this package's own `dart test` (7 tests) all pass, with the
  cross-binding CBOR fixtures still matching byte for byte — the wire format
  is unchanged by the upgrade.

- **The pin is now documented as an install-blocking constraint**, in a README
  section placed ahead of the quickstart rather than left implicit in a
  dependency line. It explains why a range is not an option: a range resolves
  to the *newest* match while the shipped glue is fixed at one version, so it
  would work today and start handing consumers 2.14.0 against 2.13.0 glue the
  day upstream publishes it — breaking on upstream's release schedule rather
  than ours, with our CI still green. The README also documents the workaround
  an affected app has today (`cratestack generate-dart --no-native-cbor`, the
  pure-Dart codec, which has no flutter_rust_bridge dependency) and notes that
  web-only apps are constrained by the pin too, since pub has no conditional
  dependencies and the web backend imports no flutter_rust_bridge at all.

  **Correction:** the first draft of these docs claimed flutter_rust_bridge's
  codegen "rejects a ranged constraint outright". That was wrong and is
  retracted. The `bail!("unexpected version range")` it cited applies to
  `ffigen`, and reaches `flutter_rust_bridge` only through an `.is_ok()` in
  `auto_upgrade.rs` that discards it. Measured: `just cbor-vendor-glue` runs to
  completion with a ranged constraint in `pubspec.yaml`. Tooling does not block
  a range — the runtime version mismatch does, and that alone is sufficient.

- **The example app's round-trip marker no longer depends on a widget
  building.** The round trip hung off a `late final` field on the page's
  `State`, read only inside `build()`, making the marker every headless
  verification greps for a side effect of constructing the widget tree. It
  now starts in `main()`, and the widget is handed the already-running
  future. Scope, precisely: `runApp` schedules the root attach on a bare
  `Timer.run` and inflates the tree synchronously, so the old code ran one
  event-loop turn later — no frame or platform scene was ever required, and
  this is not a fix for cratestack#704. Example-only; no change to the
  published `cratestack_cbor` API or to either codec backend.

- **The example's `flutter test` now runs as part of `just cbor-example-verify`.**
  It previously ran nowhere (not in CI, and it failed on a clean checkout with
  `Unsupported operation: Isolate.resolvePackageUriSync` — `flutter test`'s
  test VM does not support the synchronous package-URI resolution the native
  backend's dev-mode fallback tries). The pre-existing
  `CRATESTACK_CBOR_NATIVE_LIB` override, checked before that resolution runs,
  now points the test at the vendored Linux blob directly. No change to the
  published API.

- **Linux arm64 is now documented as blocked upstream rather than as pending
  work.** Flutter publishes no arm64 Linux SDK on any channel (verified
  against the release manifest: 732 entries, all x64, zero containing `arm`
  or `aarch`), and a spike on a real `ubuntu-24.04-arm` runner confirmed
  `flutter build linux` therefore cannot run on such a host. No behaviour
  change — the platform already threw a clear `UnsupportedError`; the message
  and the docs now say *why*, and distinguish the Flutter case (impossible)
  from plain `dart test`/`dart run` on arm64 Linux (still open — the Dart
  SDK, unlike Flutter's, does ship for that host).

## 0.8.10 (2026-08-23)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.8.9 (2026-08-23)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.8.7 (2026-08-23)

- **Adds macOS, Windows and iOS.** The package previously supported Linux x64,
  web and Android; it now also ships prebuilt binaries for **macOS**
  (arm64 + x86_64, one universal xcframework), **Windows** x64, and **iOS**
  (device `ios-arm64` plus a universal simulator slice). As with every other
  platform here, these are vendored prebuilt artifacts: no Rust toolchain, no
  cargokit, and no network fetch at your build time. The same CBOR fixture
  round-trips byte-identically on all six targets, each verified by building
  and running a real Flutter app rather than by compiling alone.
- **Linux arm64 remains unsupported**, and is the only platform left in the
  matrix. Every other platform the package claims now has a real prebuilt
  binary and a real end-to-end test behind it.
- The macOS xcframework is shipped as a `.zip` inside the archive and unpacked
  by the plugin's CocoaPods `prepare_command` at pod-install time. This is
  invisible if you just depend on the package, and is required because
  `dart pub publish` dereferences symlinks: a macOS framework is a versioned
  bundle whose symlinks are structural, and without them `codesign` rejects it
  and `flutter build macos` fails. iOS frameworks are shallow bundles with no
  symlinks, so iOS ships unpacked.
- The archive grew accordingly — every consumer carries every platform's
  payload, which is the cost of one package covering the whole matrix.

## 0.8.6 (2026-08-21)

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.

## 0.8.3

- No functional changes. Version kept in lockstep with the CrateStack
  workspace, which every published CrateStack artifact shares.
- First version published by the automated release pipeline rather than by
  hand (cratestack#563).

## 0.8.2

Package metadata only — the codec, the platform support and the vendored
artifacts are unchanged from 0.8.0.

- Declares `environment.flutter: ">=1.20.0"`. This package deliberately ships
  no `ios/` folder, and Flutter only permits a plugin to omit platform folders
  from 1.20 onward — pub.dev rejects the upload otherwise. The Dart constraint
  (`sdk: ^3.5.0`) remains the real floor.
- Removes the `publish_to: none` guard that kept earlier revisions from being
  published by accident.
- Shortens the package description to pub.dev's 180-character recommendation.

(0.8.1 was never published to pub.dev.)

## 0.8.0

- Initial package structure (cratestack#563). One uniform `CratestackCborCodec`
  API, auto-selected per platform:
  - Native: flutter_rust_bridge over a vendored prebuilt library. This
    release vendors **Linux x86_64 and Android (arm64-v8a, x86_64,
    armeabi-v7a)** — the remaining platform matrix (iOS, macOS, Windows,
    Linux arm64) is follow-up work.
  - Web: the existing `cratestack-cbor-wasm` wasm-bindgen artifact,
    vendored and loaded via `dart:js_interop`.
- Flutter app integration, proven by real builds (cratestack#563):
  - Linux: a Flutter FFI plugin (`linux/CMakeLists.txt`) bundles the
    vendored `.so` into a real `flutter build linux` app, instead of the
    `cargokit` build-Rust-from-source pattern most flutter_rust_bridge
    plugins use.
  - Android: a Flutter FFI plugin (`android/build.gradle`) packages the
    vendored per-ABI `.so` files into the APK via the standard `jniLibs`
    mechanism — no CMake/NDK invocation at consumer build time. Verified
    by a real `flutter build apk`, per-ABI presence assertion, and a
    real install-and-run on an Android emulator round-tripping CBOR.
  - Web: `pubspec.yaml`'s `flutter: assets:` vendors the `.js`/`.wasm`
    pair so a release `flutter build web` actually ships them; the web
    loader now tries both the dev-server and release asset URL
    conventions.
  - `example/`: a minimal Flutter app exercising the codec, verified with
    real `flutter build linux`/`flutter build web`/`flutter build apk`
    builds — see `just cbor-example-verify` and
    `just cbor-example-verify-android`.
