# How the Dart CBOR package runs inside a Flutter app

`cratestack_cbor` is proven in a real Flutter app, not only under `dart test`. This page records how that app is set up and checked on each platform. Use of the package: [the `cratestack_cbor` README](../dart-packages/cratestack_cbor/README.md).

## Flutter app integration — proven, not just `dart test`

`dart test`/`dart test -p chrome` prove the codec works as a Dart *library*.
They do not prove it works inside a real Flutter *app*: a compiled app has no
package source tree for `Isolate.resolvePackageUri` to find, a release web
bundle has no dev server to serve the `packages/...` URL convention from, and
Android/macOS/iOS have no `dart test` story at all. This package closes that
gap for **Linux desktop, Android, Windows desktop, macOS desktop, iOS, and
web**:

- **Linux desktop:** `linux/CMakeLists.txt` makes this package a Flutter FFI
  plugin (`pubspec.yaml`'s `flutter: plugin: platforms: linux: ffiPlugin:
  true`) that hands the vendored `blobs/linux-x64/libcratestack_client_flutter.so`
  to Flutter's own `<plugin>_bundled_libraries` mechanism — the same one
  `flutter create -t plugin_ffi` scaffolds, **not** the `cargokit` pattern
  most flutter_rust_bridge plugins use (that builds Rust from source at
  consumer build time; the maintainer decision on cratestack#563 rejected
  imposing a Rust toolchain on every consuming Flutter developer). A real
  `flutter build linux` copies the library into the built bundle's `lib/`,
  next to the app executable; `lib/src/native/native_cbor_codec.dart`
  resolves it there first (falling back to the dev-mode
  `Isolate.resolvePackageUri` path only for `dart test`/`dart run`).
  Deliberately **no** `flutter: sdk: flutter` dependency on this package —
  verified empirically that Flutter's plugin tooling honors the `flutter:`
  pubspec key without it, so plain `dart pub get`/`dart test` (no Flutter SDK
  at all) keep working exactly as before.
- **Android:** `android/build.gradle` makes this package an Android FFI
  plugin (`pubspec.yaml`'s `flutter: plugin: platforms: android: ffiPlugin:
  true`) that packages the vendored per-ABI libraries
  (`blobs/android/<abi>/libcratestack_client_flutter.so`) into the APK via
  the standard `jniLibs.srcDirs` source-set mechanism — again, no
  cargokit/CMake/NDK invocation at consumer build time, same constraint as
  Linux. This is a genuinely different resolution mechanism from Linux, not
  a relocated copy of it: Android's dynamic linker finds a bundled library
  by bare SONAME from the app's own native library directory, so
  `native_cbor_codec.dart`'s Android branch computes no path at all — it
  just opens `libcratestack_client_flutter.so` directly. See
  `docs/tooling/cratestack-cbor-development.md`'s gotcha 6 for why an APK
  that *compiles* does not by itself prove the library shipped.
- **Windows desktop:** `windows/CMakeLists.txt` makes this package a Flutter
  FFI plugin (`pubspec.yaml`'s `flutter: plugin: platforms: windows:
  ffiPlugin: true`) that hands the vendored
  `blobs/windows-x64/cratestack_client_flutter.dll` to the SAME
  `<plugin>_bundled_libraries` mechanism Linux uses — one shared Flutter-SDK
  template renders both platforms' `generated_plugins.cmake` glue. The
  install destination differs, though: Flutter's own Windows app template
  copies bundled libraries directly next to the built `.exe`, not into a
  `lib/` subdirectory (see `windows/CMakeLists.txt`'s header comment), so
  `native_cbor_codec.dart`'s Windows branch looks there instead.
  **Unverified by this repo's own CI/toolchain** (Linux-only —
  cross-compiling `x86_64-pc-windows-msvc` and running `flutter build
  windows` both require a Windows host); `just cbor-example-verify-windows`
  is the CI-facing proof, and `cratestack-cbor-windows` in
  `.github/workflows/ci.yml` is its first real execution.
- **macOS desktop:** `macos/cratestack_cbor.podspec` makes this package a
  Flutter FFI plugin (`pubspec.yaml`'s `flutter: plugin: platforms: macos:
  ffiPlugin: true`) that hands the vendored universal xcframework
  (`macos/Frameworks/CratestackCborNative.xcframework`, produced by `just
  cbor-vendor-macos`) to **CocoaPods'** `vendored_frameworks` — a genuinely
  different mechanism from the other three platforms, not a relocated copy:
  CocoaPods (Flutter's default macOS build path; verified NOT Swift Package
  Manager for a plugin like this one with no `Package.swift` — see the
  podspec's own header comment) **links** the vendored framework into the
  built app rather than merely copying it, so `native_cbor_codec.dart`'s
  macOS branch resolves it with a *fixed* relative string and computes no
  path at all — closer in spirit to Android's "no path to compute" than to
  Linux/Windows' executable-relative fallback chain, for a different
  underlying reason (dyld matching an already-linked image, not SONAME
  resolution). No dev-mode fallback exists either, so — like Android — the
  native backend has no `dart test` story on macOS; `example/` and `just
  cbor-example-verify-macos` are the only way to exercise it. **Unverified
  by this repo's own CI/toolchain** in the same sense Windows was before its
  own first CI run (Linux-only dev machine, no Xcode/`lipo`/`xcodebuild`);
  `just cbor-vendor-macos`'s exact assembly sequence and this mechanism were
  proven on a real `macos-latest` runner by a throwaway spike branch
  (`spike/cbor-macos-xcframework`) before landing here, and
  `cratestack-cbor-macos` in `.github/workflows/ci.yml` is this recipe's
  first real execution wired into CI.
- **iOS:** `ios/cratestack_cbor.podspec` makes this package a Flutter FFI
  plugin (`pubspec.yaml`'s `flutter: plugin: platforms: ios: ffiPlugin:
  true`) that hands the vendored xcframework (`ios/Frameworks/
  CratestackCborNative.xcframework`, produced by `just cbor-vendor-ios`) to
  **CocoaPods'** `vendored_frameworks` — the SAME mechanism macOS uses, not
  a fourth one: CocoaPods links the vendored framework into the built app,
  so `native_cbor_codec.dart`'s iOS branch resolves it with macOS's exact
  fixed relative string and computes no path at all, sharing that resolution
  function outright rather than duplicating it. The one genuine difference
  is inside the xcframework itself, not the mechanism: iOS uses flat/shallow
  frameworks (device arm64 + a `lipo`'d universal simulator arm64/x86_64
  slice, no `Versions/A/...`, no symlinks) rather than macOS's versioned
  bundle — see `ios/cratestack_cbor.podspec`'s and `just cbor-vendor-ios`'s
  own header comments for why that also means the iOS xcframework ships
  **unpacked**, with no zip/`prepare_command` step (macOS needs one because
  `dart pub publish` dereferences symlinks and a macOS framework has
  mandatory symlinks; a flat iOS framework has none to lose). No dev-mode
  fallback exists either, so — like macOS and Android — the native backend
  has no `dart test` story on iOS; `example/` and `just
  cbor-example-verify-ios` (simulator only — see that recipe's own comment
  for why a real device is out of scope for an unattended CI gate) are the
  only way to exercise it. **Unverified by this repo's own CI/toolchain**,
  same status every Apple-platform slice had before its own first CI run;
  `cratestack-cbor-ios` in `.github/workflows/ci.yml` is this recipe's first
  real execution.
- **Web:** `pubspec.yaml`'s `flutter: assets:` vendors the `.js`/`.wasm` pair
  as real Flutter assets, so a release `flutter build web` copies them into
  `build/web/assets/packages/cratestack_cbor/...`. `web_cbor_codec.dart` tries
  the dev-server `packages/...` URL first (unchanged, still what `dart test
  -p chrome`/`flutter run -d chrome` use), then falls back to the release
  `assets/packages/.../lib/...` URL — the two conventions coexist, neither
  subsumes the other. A page that serves them from another folder (a release
  under its own `assetBase`) names it in a `<meta
  name="cratestack-cbor-wasm-base">`, and then only that folder is tried.

`dart-packages/cratestack_cbor/example/` is a minimal Flutter app proving
all six, with real builds: see that directory's README, `just
cbor-example-verify` (Linux+web, wired into CI as `cratestack-cbor-example`),
`just cbor-example-verify-android` (Android APK build + per-ABI presence
proof, wired into CI as `cratestack-cbor-android`), `just
cbor-example-verify-windows` (Windows `.exe` build + DLL presence proof,
wired into CI as `cratestack-cbor-windows`), `just cbor-example-verify-macos`
(macOS `.app` build + universal-xcframework presence proof, wired into CI as
`cratestack-cbor-macos`), and `just cbor-example-verify-ios` (iOS simulator
`.app` build + xcframework presence proof, wired into CI as
`cratestack-cbor-ios`). Linux, web, Windows, macOS, and iOS all build in
**release** mode (iOS: `--simulator --no-codesign`, sidestepping the
signing identity a real device would need) and actually run the built app —
Linux headless via `xvfb-run`, web served and driven by a real headless
Chrome, Windows and macOS run directly (hosted runners have a real desktop
session, no headless wrapper needed), iOS via a booted simulator (`xcrun
simctl`) — not `flutter run`'s dev server, which resolves assets differently
and would prove nothing about a release deploy. Android additionally has a
**local/manual** companion, `just cbor-example-verify-android-emulator`,
that installs the built APK on a real Android emulator and asserts the app
actually round-trips CBOR at runtime — deliberately not wired into CI, since
booting an emulator on a hosted runner is substantially heavier and flakier
than everything else this package's CI already does; see that recipe's own
comment in the `justfile` for the full reasoning.

Linux arm64 has no entry here because it cannot have one: every platform
above is proven by building and running a real Flutter app, and there is no
arm64 Linux host that can run `flutter build linux` — see the platform matrix
note above for the release-manifest evidence.

## Related

- [`cratestack_cbor` README](../dart-packages/cratestack_cbor/README.md)
- [How the Dart CBOR package is built and checked](dart-cbor-maintenance.md)
