# cratestack_cbor

Native CBOR codec for CrateStack Dart/Flutter clients (cratestack#563). One
uniform API, two backends selected automatically per platform — mirrors
[`@cratestack/cbor`](../../packages/cratestack-cbor)'s conditional-export
umbrella shape for JavaScript (`@cratestack/cbor-node` / `@cratestack/cbor-web`
behind one import path).

```dart
import 'package:cratestack_cbor/cratestack_cbor.dart';

final codec = await createCborCodec();
final bytes = codec.encodeJson('{"hello":"world"}');
final json = codec.decodeJson(bytes);
```

`createCborCodec()` is **idempotent** — call it from as many places as you like,
concurrently or not, and you get the same one-time initialization back
(cratestack#794). That matters because you rarely have only one caller: an app
that uses this package directly *and* has a generated `transport rpc` Dart
client has two, and the generated client calls it from inside its own runtime
where you cannot hand it a codec you already built. It also respects a runtime
you bootstrapped yourself, rather than trying to initialize
`flutter_rust_bridge` a second time. `isCborRuntimeInitialized` (exported
alongside `createCborCodec` on every platform) reports whether the backend
runtime is already up, for a consumer with its own bootstrap path that wants to
cooperate rather than guess.

## The `flutter_rust_bridge` pin — read this before `pub add`

This package depends on **`flutter_rust_bridge: 2.13.0`**, and in pub's
grammar a bare version is an *exact* pin, not a range. The practical
consequence is blunt:

> **If your app (or any other package in your dependency graph) already
> depends on a different `flutter_rust_bridge` version, you cannot add
> `cratestack_cbor` at all.** `pub get` fails during version solving,
> before any code runs.

```
Because your_app depends on flutter_rust_bridge 2.12.0 and every version of
cratestack_cbor depends on flutter_rust_bridge 2.13.0, cratestack_cbor is
forbidden.
```

**This is not a constraint CrateStack chose, and it is not one CrateStack can
relax.** flutter_rust_bridge requires that its codegen, its Dart runtime
package, and its Rust runtime crate all be *exactly* the same version — see
[upstream's compatibility page](https://cjycode.com/flutter_rust_bridge/guides/miscellaneous/compatibility),
which states that all flutter_rust_bridge packages "will need to have exactly
the same version". It is enforced in the generated code, not merely
recommended: the glue this package ships carries `String get codegenVersion =>
'2.13.0'`, and flutter_rust_bridge's `BaseEntrypoint.initImpl` compares that
against its own runtime constant with `==` on a plain `String` and throws a
`StateError` on any difference. flutter_rust_bridge's own project scaffolding
emits the same exact pins it demands of us (`flutter_rust_bridge = "=X.Y.Z"`
in `Cargo.toml`, bare `flutter_rust_bridge: X.Y.Z` in `pubspec.yaml`). Upstream
[issue #2694](https://github.com/fzyzcjy/flutter_rust_bridge/issues/2694)
asked for cross-minor-version compatibility for exactly this reason and was
closed without it.

**Why not a range like `^2.13.0` or `>2.12.0`?** Because a range resolves to
the *newest* matching version, and this package's glue is fixed at one. Today
2.13.0 is newest, so a range would appear to work. The day flutter_rust_bridge
publishes 2.14.0, every fresh `pub get` starts selecting it while the glue in
this archive still declares `2.13.0` — and every new consumer gets a
`StateError` on first use. Nothing in this repository would have changed, and
our CI would stay green, because the breakage is triggered by upstream's
release schedule rather than by anything we do. An exact pin fails loudly at
install time, in a way we control and can fix; a range fails quietly at
runtime, at a moment chosen by someone else.

A range also does not do what people usually hope. Pub excludes prereleases
from ranges, so if your app is pinned to something like `2.13.0-beta.6`, no
range on our side admits it — `>2.12.0 <2.13.0` matches *no versions at all*.
Converging on the same stable release is the only thing that actually works.

**`dependency_overrides` is not a workaround — it is a worse failure.** It
gets you past `pub get`, and then the version check above throws at
`createCborCodec()` instead. You have converted an install-time error into a
runtime one. Upstream's own bypass for that check
(`forceSameCodegenVersion: false`) is not reachable either — it is a parameter
on the generated entrypoint's `init`, which this package calls internally
(`lib/src/native/native_cbor_codec.dart`) and does not expose. And even if it
were, the vendored native library here was *compiled* against
flutter_rust_bridge 2.13.0's Rust runtime; nothing on the Dart side changes
that half of the pair.

**What to do instead**, in the order you should consider them:

1. **Converge on 2.13.0** if the other package in your graph can move. The
   mechanical part is cheaper than it looks — install
   `flutter_rust_bridge_codegen` 2.13.0 and re-run `generate`, which rewrites
   the Dart *and* Rust dependency for you. The cost is the re-validation:
   this regenerates that package's bridge glue, so budget for re-testing its
   native surface, not just for the version edit.
2. There is no pure-Dart fallback any more: `cratestack generate-dart`'s
   `--no-native-cbor` (pure-Dart `package:cbor`) was removed, so a generated
   client always depends on this package, and option 1 is the only way.
3. **Tell us which version you need.** The pin is a maintainer decision that
   tracks one flutter_rust_bridge release at a time; if adoption is
   concentrating on a newer one, that is worth knowing. Open an issue on
   [the tracker](https://github.com/cratestack/cratestack/issues).

One wrinkle worth naming, because it surprises people: **web-only apps pay
this pin too.** The web backend is wasm-bindgen and imports no
flutter_rust_bridge whatsoever, but pub has no conditional-dependency
mechanism, so the pin sits in `pubspec.yaml` unconditionally and constrains
every consumer regardless of which backend they actually compile to.

## Backends

| Platform | Backend | Artifact |
| --- | --- | --- |
| Native (`dart.library.io`) | [flutter_rust_bridge](https://pub.dev/packages/flutter_rust_bridge) `=2.13.0` over `crates/cratestack-client-flutter`'s `cbor` module | A **vendored prebuilt native library** — `blobs/linux-x64/libcratestack_client_flutter.so` (Linux), `blobs/android/<abi>/libcratestack_client_flutter.so` (Android: arm64-v8a, x86_64, armeabi-v7a), `blobs/windows-x64/cratestack_client_flutter.dll` (Windows), `macos/Frameworks/CratestackCborNative.xcframework` (macOS, universal arm64 + x86_64), or `ios/Frameworks/CratestackCborNative.xcframework` (iOS, device arm64 + universal simulator arm64/x86_64) in this release. No Rust toolchain, no network fetch, at consumer build time. |
| Web (`dart.library.js_interop`) | The **existing** [`cratestack-cbor-wasm`](../../crates/cratestack-cbor-wasm) wasm-bindgen artifact (already shipped to npm as [`@cratestack/cbor-web`](../../packages/cratestack-cbor-web)) | A **vendored** `wasm-pack --target web` build — `lib/src/web/wasm-pkg/` — loaded at runtime via `dart:js_interop`. No new codec binding; this reuses the exact same Rust wasm-bindgen crate the JS package already binds. |

Linux, Android, Windows, macOS, and iOS share the same flutter_rust_bridge Dart glue (`lib/src/native/rust/`, platform-independent — frb codegen introspects Rust source, not a target triple) but vendor three genuinely different resolution mechanisms: Linux and Windows each resolve the vendored library by an executable-relative path (the two paths differ — no `lib/` subdirectory on Windows, see `windows/CMakeLists.txt`), Android resolves it by bare SONAME from the app's own native library directory (populated by `android/build.gradle`'s `jniLibs.srcDirs`), and macOS/iOS both resolve it by a *fixed* relative framework path with no computation at all — that only works because CocoaPods **links** the vendored xcframework into the built app rather than merely copying it (see `macos/cratestack_cbor.podspec`/`ios/cratestack_cbor.podspec` and `lib/src/native/native_cbor_codec.dart`). The two Apple platforms share that Dart-side resolution function outright (`_resolveMacosLibraryPath`, reused by the iOS branch too) — only the *xcframework's own internal shape* differs between them, not the mechanism: macOS's is a versioned bundle (`Versions/A/...` + symlinks, shipped zipped because `dart pub publish` dereferences symlinks), iOS's is flat/shallow (no symlinks at all, shipped unpacked) — see those two podspecs' header comments.

Both backends round-trip byte-identical CBOR to `cratestack-codec-cbor`'s
`CborCodec` for the same input — see `test/shared_fixtures.dart`, which both
`test/native_cbor_codec_test.dart` and `test/web_cbor_codec_test.dart` assert
against, using the **same** hex fixtures `cratestack-cbor-napi`,
`cratestack-cbor-wasm`, and `crates/cratestack-client-flutter`'s own test
suites assert (three independent bindings agreeing on the same wire bytes).

## Compact wire keys

`createCompactKeys` loads the key tables a generated client emits
(`cratestackKeyTables`) and swaps schema field names for integer keys on the
wire, and back. It works on both backends and needs nothing beyond the codec:

```dart
final keys = await createCompactKeys(cratestackKeyTables);
final hooks = CratestackCompactHooks(
  toCompact: keys.toCompact,
  fromCompact: keys.fromCompact,
  selector: keys.selector,
);
```

`direction` is the string `'request'` or `'response'`. A bad op, direction or
body throws `CratestackCborCodecError`.

## Signed transport (COSE)

`package:cratestack_cbor/cose.dart` signs requests and opens signed responses. See [how signed transport works in Dart](https://github.com/cratestack/cratestack/blob/main/docs/signed-transport-dart.md).

## Why a JSON-text boundary, not a native Dart value type

flutter_rust_bridge has no dynamic "any JSON value" wire type the way napi's
`serde-json` feature or wasm-bindgen's `JsValue` do — every bridged Rust
function signature is a concrete, statically-known type its codegen can walk
ahead of time. So `encodeJson`/`decodeJson` cross the native FFI boundary as
`String` (JSON text), and the web backend normalizes to the exact same
boundary (via the browser's own `JSON.parse`/`JSON.stringify`) so **callers
never branch on platform** — one uniform `CratestackCborCodec` interface, see
`lib/src/cbor_codec.dart`.

## Scope of this release — read before depending on this in production

Every platform this package claims is backed by a real prebuilt binary and a
real end-to-end test. The one gap left is **Linux arm64**, and it is not
follow-up work — it is blocked upstream:

- **Native platform matrix:** Linux x86_64, Android (arm64-v8a, x86_64,
  armeabi-v7a), Windows x86_64, macOS (arm64 + x86_64, universal), and iOS
  (device arm64 + universal simulator arm64/x86_64).
  `resolveVendoredLibraryPath()` throws a clear `UnsupportedError` on Linux
  arm64 rather than silently failing — though see below for why almost
  nobody can reach that throw.
- **Linux arm64: blocked upstream, not deferred.** Flutter
  publishes **no arm64 Linux SDK on any channel**. Checked directly against
  the release manifest — of 734 entries in
  `https://storage.googleapis.com/flutter_infra_release/releases/releases_linux.json`,
  every entry is either tagged `dart_sdk_arch: x64` or predates that field
  entirely (those all dated 2018-02-27 → 2022-01-27, all x64 tarballs);
  **zero** archive paths contain `arm` or `aarch`. A throwaway
  spike on a real `ubuntu-24.04-arm` runner confirmed the practical effect:
  the host itself is fine (native `aarch64-unknown-linux-gnu` rustc, and
  clang/cmake/ninja/GTK3/xvfb all install cleanly), but
  `subosito/flutter-action` fails with `Unable to determine Flutter version
  for channel: stable version: any architecture: arm64`, so `flutter build
  linux` never runs. A user cannot reach this package's missing `.so` on
  arm64 Linux without first running a Flutter SDK that does not exist for
  their host. Revisit if Flutter ever publishes arm64 Linux archives.
- **Plain `dart test`/`dart run` is not an escape hatch from that.** An
  earlier version of this section said it was — that plain `dart` "needs no
  Flutter bundling at all" and so was separately reachable on arm64 Linux.
  Wrong, and corrected in cratestack#823. This package declares
  `flutter.plugin.platforms`, which obliges `environment.flutter` (pub
  validates the one against the other), so the Flutter SDK is required to
  **resolve** this package, not merely to bundle it. Measured on a clean
  `dart:stable` container with no Flutter on `PATH` — identically for a
  pub.dev dependency, a `path:` dependency, and the package in place:

  ```text
  Because cratestack_cbor requires the Flutter SDK, version solving failed.
  ```

  That reproduces on **x86_64**, so it is not an architecture problem at
  all. The standalone Dart SDK *does* ship arm64 Linux
  (`dartsdk-linux-arm64-release.zip`, 236 MB at 3.13.2) — true, and not
  sufficient. An arm64 Linux user fails at `pub get`, before
  `createCborCodec()` is ever called. Linux arm64 is therefore unsupported:
  the pure-Dart `--no-native-cbor` fallback that used to cover it was removed,
  so generated clients are Flutter-only and need a platform this package
  ships a library for.

## Flutter app integration

How the package is proven inside a real Flutter app: see [how the Dart CBOR package runs inside a Flutter app](https://github.com/cratestack/cratestack/blob/main/docs/dart-cbor-flutter-integration.md).

## Serving the web files from another folder

On the web, the codec loads `cratestack_cbor_wasm.js` and
`cratestack_cbor_wasm_bg.wasm` at run time. By default it looks where
`flutter run -d chrome` and a plain `flutter build web` put them, relative to
the page's base URL. If your build moves them, for example a release served
from its own folder through Flutter's `assetBase`, name their folder in the
page:

```html
<meta name="cratestack-cbor-wasm-base" content="v/1a2b3c4/assets/packages/cratestack_cbor/lib/src/web/wasm-pkg/">
```

The content is resolved against the page's base URL. When the tag is there,
only that folder is tried, and the error names it if the files are missing.
An empty content counts as no tag.

## Contributing to this package

Regenerating the vendored artifacts and checking both backends: see [how the Dart CBOR package is built and checked](https://github.com/cratestack/cratestack/blob/main/docs/dart-cbor-maintenance.md).

## License

MIT
