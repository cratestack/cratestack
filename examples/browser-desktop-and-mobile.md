# Browser, desktop and mobile examples

These examples run a schema in the browser over wasm32, in a desktop shell, and on mobile. The other examples are listed in [the examples README](README.md).

## Phase B — Browser / wasm32 + desktop shell

| Example | Macro(s) | Shape |
|---|---|---|
| [`embedded-browser-vite/`](embedded-browser-vite) | `include_embedded_schema!` | `wasm32-unknown-unknown` + Vite + TypeScript, OPFS persistence inside a Dedicated Worker |
| [`embedded-browser-webpack/`](embedded-browser-webpack) | `include_embedded_schema!` | Same Rust crate as Vite, Webpack 5 + ts-loader config delta |
| [`embedded-browser-vite-pwa/`](embedded-browser-vite-pwa) | `include_embedded_schema!` | Same Rust crate, Vite + `vite-plugin-pwa` — installable PWA with Workbox-generated service worker precaching the wasm bundle |
| [`react-vite-daisyui/`](react-vite-daisyui) | `include_embedded_schema!` | React 19 + Vite 8 + Tailwind 4 + DaisyUI 5 — same wasm/OPFS shape with a real component library on top |
| [`react-nextjs-daisyui/`](react-nextjs-daisyui) | `include_embedded_schema!` (×2) **and** `include_client_schema!` | Next.js 16 App Router with three CrateStack surfaces: wasm/OPFS in the browser, napi-rs `.node` addon on the Node side, typed HTTP client to upstream services. Serwist PWA + offline-first sync engine reconciling OPFS ↔ napi over a delta protocol. |
| [`sync-notes/`](sync-notes) | `include_server_schema!` **and** `include_embedded_schema!` (one schema) | Prototype offline sync (`cratestack-sync`, ADR 0020 *Proposed*): three wasm/OPFS devices and a Postgres server; offline writes, server-side writes via REST, policy-checked replay, scope isolation, rejected-write rollback |
| [`tauri-web/`](tauri-web) | `include_embedded_schema!` **and** `include_client_schema!` | Tauri 2 desktop shell. Webview hosts the embedded wasm (OPFS); native shell hosts the typed HTTP client called via Tauri commands. |

Build prerequisites for the wasm examples above:

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-pack
brew install llvm                    # macOS — sqlite-wasm-rs needs wasm-capable clang
# (Linux: distro clang 14+ works directly)
```

`tauri-web` additionally needs the Tauri 2 platform deps — see [tauri.app/start/prerequisites](https://tauri.app/start/prerequisites/) (macOS: Xcode CLI; Linux: GTK + WebKit; Windows: MSVC + WebView2).

Run any browser example:

```bash
cd examples/embedded-browser-vite/web      # or -webpack/web, -vite-pwa/web, or react-vite-daisyui/web
pnpm install
pnpm run dev                                # auto-runs wasm-pack first
```

Run the Tauri example:

```bash
cd examples/tauri-web                       # project root — tauri-cli walks down for the conf
pnpm install
pnpm tauri dev                              # spawns Vite + the Tauri shell
```

Run the Next.js example (pnpm workspace with napi-rs addon):

```bash
cd examples/react-nextjs-daisyui
pnpm install                                # installs both web/ and napi/
pnpm --filter react-nextjs-daisyui-example run dev
                                            # builds wasm + napi, then next dev
```

The bundled `examples/scripts/wasm-build.mjs` helper detects Homebrew LLVM at `/opt/homebrew/opt/llvm/bin/clang` (or the Intel-Mac equivalent) and points `cc-rs` at it so `pnpm run dev` works out of the box on macOS.

## Phase C — Mobile + native desktop

| Example | Macro(s) | Shape |
|---|---|---|
| [`tauri-native/`](tauri-native) | `include_embedded_schema!` **and** `include_client_schema!` | Tauri 2 desktop shell with **everything CrateStack-shaped in native Rust**. Renderer is a pure view layer — every data op (local SQLite + remote HTTP) goes through Tauri commands. Compare with `tauri-web` to see the wasm-in-webview vs. native-Rust split. |
| [`embedded-flutter/`](embedded-flutter) | `include_embedded_schema!` | Flutter app bridged via [`flutter_rust_bridge`](https://cjycode.com/flutter_rust_bridge/) 2.x. Material 3 UI over a Dart-generated API surface; same `ModelDelegate` shape as the CLI and browser examples. |
| [`embedded-expo/`](embedded-expo) | `include_embedded_schema!` (via FFI dispatch) | React Native (Expo SDK 58) calling into a Rust cdylib through a local Expo native module. Uses `cratestack_rusqlite::ffi::{OperationRequest, OperationResponse}` as the JSON envelope across the JS↔native boundary. |

The Rust side of all three is *checked* in CI, not tested — CI's `check`/`msrv` jobs run
`just check`, which `cargo check --workspace`s everything except `embedded_flutter_native`
(that crate needs `flutter_rust_bridge_codegen`-generated glue that isn't checked in; see
`embedded-flutter/README.md`), so `tauri-native-shell-example` and `embedded-expo-native`
get a compile check but `embedded_flutter_native` doesn't even do that.

Their `cargo test` coverage differs per crate, as of #597:

- **`embedded-expo-native` runs in CI.** Its three tests (dispatcher round-trip and two error
  paths) execute in `test-ci-host` — they need no platform SDK, only the host toolchain.
- **`tauri-native-shell-example` does not.** Still excluded: its 2 tests need the GTK/WebKit
  dev packages no test job installs.
- **`embedded_flutter_native` does not**, and can't — it is excluded from `--workspace`
  entirely, since its `mod frb_generated;` source is generated and gitignored.

To run their Rust tests locally:

```bash
cargo test -p tauri-native-shell-example
just frb-generate examples/embedded-flutter && cargo test -p embedded_flutter_native
cargo test -p embedded-expo-native
```

The mobile front-ends (Flutter / Expo) require platform SDKs (Flutter SDK, Xcode, Android NDK + `cargo-ndk`) that are scoped per-example — see each README for the bootstrap. The native-side scaffolding is a mix: Flutter's platform directories (`ios/`, `android/`, …) and Expo's `app/ios/`, `app/android/` prebuild output are generated by the host tooling on first checkout and gitignored, but the Expo *native module* source (`CratestackNotesModule.kt`/`.swift`, its podspec, `build.gradle`) is checked in and hand-completed — see `embedded-expo/README.md` before running its bootstrap step.
