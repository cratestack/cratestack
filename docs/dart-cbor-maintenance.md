# How the Dart CBOR package is built and checked

`cratestack_cbor` ships vendored native and wasm artifacts. This page is for contributors who change them: how to regenerate them, how to check both backends, and why the package lives in `dart-packages/`. Use of the package: [the `cratestack_cbor` README](../dart-packages/cratestack_cbor/README.md).

## Regenerating the vendored artifacts

> **Working on this package rather than using it?** Read
> [docs/tooling/cratestack-cbor-development.md](https://github.com/cratestack/cratestack/blob/main/docs/tooling/README.md)
> first. It covers the toolchain pins, the first-run steps, and four
> failure modes that each *look like success* — a missing `.pubignore`
> silently publishing a package without its binaries, a web test that
> passes against the native backend, a bridged function that is 2x slower
> than pure Dart because it is async, and rustfmt reformatting generated
> glue.

All artifacts are build outputs from crates in this repo and are
regenerated, not hand-written. From the repository root:

```bash
just cbor-vendor-native          # flutter_rust_bridge glue + blobs/linux-x64/*.so
just cbor-vendor-web             # wasm-pack --target web build -> lib/src/web/wasm-pkg/
just cbor-vendor-android         # cargo ndk cross-compile -> blobs/android/<abi>/*.so (reuses cbor-vendor-native's glue — run that first)
just cbor-vendor-lib windows-x64 # release build (must run ON Windows) -> blobs/windows-x64/*.dll (reuses cbor-vendor-native's glue — run that first)
just cbor-vendor-macos           # release build for BOTH Darwin arches (must run ON macOS) -> macos/Frameworks/CratestackCborNative.xcframework (reuses cbor-vendor-native's glue — run cbor-vendor-glue first)
just cbor-vendor-ios             # release build for all THREE iOS triples (must run ON macOS) -> ios/Frameworks/CratestackCborNative.xcframework (reuses cbor-vendor-native's glue — run cbor-vendor-glue first)
```

See the `justfile` for what each does.

**None of the vendored output is `git`-tracked** — not the Dart glue at
`lib/src/native/rust/`, the native libraries at `blobs/linux-x64/`,
`blobs/android/<abi>/`, and `blobs/windows-x64/`, the assembled xcframeworks
at `macos/Frameworks/` and `ios/Frameworks/`, nor the wasm build at
`lib/src/web/wasm-pkg/`. This matches `CLAUDE.md`'s "don't
commit generated build output", cratestack#563's own "frb glue is generated
in CI, not committed" decision (which gitignores the byte-identical
`frb_generated.*` files in `crates/cratestack-client-flutter`), and the two
sibling npm packages: `@cratestack/cbor-node`'s compiled `.node` addon and
`@cratestack/cbor-web`'s `wasm-pkg/` are both gitignored, with the release
workflow building them immediately before publishing.

There is a real trap here, and `.pubignore` is what disarms it. Per
[pub.dev's publishing docs](https://dart.dev/tools/pub/publishing), `pub`
uses `git ls-files` to decide what to publish when the package directory
sits inside a Git working tree — so files excluded by `.gitignore` are
**silently omitted from the published tarball**, with no `files`-field
equivalent to opt them back in and no warning. Gitignoring these
directories naively would ship a package missing the very artifacts this
ticket exists to vendor.

`.pubignore` resolves it: when present in a directory, `pub` consults it
*instead of* `.gitignore` there. This package's `.pubignore` is
intentionally NOT empty for exactly one platform (macOS — it excludes the
unpacked xcframework in favor of the zip beside it, see "The macOS framework
ships zipped" in `docs/tooling/dart-publishing.md`); every other gitignored
build output, including iOS's unpacked xcframework, is still packed as-is.
**Verified, not assumed** — `dart pub publish --dry-run` with all five
vendored artifact directories (`blobs/`, `lib/src/web/wasm-pkg/`,
`lib/src/native/rust/`, `macos/Frameworks/`, `ios/Frameworks/`) gitignored
and untracked still lists them all:

```
├── blobs
│   ├── android
│   │   ├── arm64-v8a
│   │   │   └── libcratestack_client_flutter.so (904 KB)
│   │   ├── armeabi-v7a
│   │   │   └── libcratestack_client_flutter.so (492 KB)
│   │   └── x86_64
│   │       └── libcratestack_client_flutter.so (946 KB)
│   └── linux-x64
│       └── libcratestack_client_flutter.so (903 KB)
...
│           ├── cratestack_cbor_wasm.js (21 KB)
│           └── cratestack_cbor_wasm_bg.wasm (121 KB)
```

Total compressed archive size was ~1 MB with the pre-iOS four native
platforms (Linux, Android, Windows, macOS) plus the wasm pair vendored —
still a small fraction of pub.dev's 100 MB gzip recommendation (see
cratestack#563's thread for the original size-budget analysis). Adding iOS's
xcframework (two Mach-O slices, roughly comparable in size to macOS's own)
grows that total somewhat but is not expected to approach the 100 MB
recommendation — this has not been re-measured with a real iOS artifact
(this repo's dev toolchain cannot build one; see `just cbor-vendor-ios`'s own
header comment), so treat the ~1 MB figure as pre-iOS, not current. `git
ls-files` reports zero of the vendored artifacts tracked regardless. So the
published package vendors its binaries exactly as decided, while the
repository stays free of build output.

Regenerate them with the `just` recipes above; treat them as build outputs
to keep in sync with the source crates, never as source to hand-edit.
**`.pubignore` must stay tracked** — without it in a fresh
checkout, publishing silently reverts to dropping these files.

## Verifying both backends

```bash
just cbor-verify-package        # both backends, native (dart test) + web (dart test -p chrome) + flutter test
```

or directly, from this directory:

```bash
dart test                        # native backend only (@TestOn('vm'))
dart test -p chrome              # web backend only (@TestOn('browser'))
flutter test                     # the same VM suite, under a different runtime
```

The third one is not a redundant re-run of the first (cratestack#794).
`flutter test` executes on `flutter_tester`, which does not implement
`Isolate.resolvePackageUriSync` — so the dev-mode library resolution `dart
test` exercises does not merely fail there, it throws `Unsupported operation`,
and the `.dart_tool/package_config.json` fallback runs instead. Before that
fallback existed, this package could not be exercised under `flutter test`
without setting `CRATESTACK_CBOR_NATIVE_LIB`, which is exactly what pushed
consumers into writing a second bootstrap of their own — and *that* is what
collided with this package's own initialization. Run it with the env var
unset, or it proves nothing.

`@TestOn('vm')` / `@TestOn('browser')` are load-bearing, not decorative — see
`test/web_cbor_codec_test.dart`'s doc comment for why: the conditional export
in `lib/cratestack_cbor.dart` is resolved by the *compile target*, not by
which test file imported it, so an unguarded `dart test` would otherwise
silently compile the "web" test file against the native backend on the VM
and report false-positive passes without ever touching `dart:js_interop`.

## Why `dart-packages/`, not `packages/`

The npm umbrella this mirrors lives at `packages/cratestack-cbor`
(`@cratestack/cbor`) — but `pnpm-workspace.yaml` globs `packages/*`, and
every existing entry under `packages/` is a pnpm workspace member (has a
`package.json`). This package has none (it's pure Dart/pub, not npm), so
placing it at `packages/cratestack_cbor` would put an unrecognized directory
inside pnpm's workspace glob. It also can't reuse the exact name
`packages/cratestack-cbor` (already the npm umbrella) even if collisions
were fine, since Dart requires a `snake_case` package name
(`cratestack_cbor`) while this repo's `packages/` entries are `kebab-case`.
`dart-packages/` is a new top-level directory, parallel to `crates/`
(Rust), `packages/` (npm), and `examples/` — reserved for Dart/pub packages,
not swept into any existing tool's workspace glob.

## Related

- [`cratestack_cbor` README](../dart-packages/cratestack_cbor/README.md)
- [How the Dart CBOR package runs inside a Flutter app](dart-cbor-flutter-integration.md)
