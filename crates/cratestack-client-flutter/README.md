# cratestack-client-flutter

Flutter bridge runtime for CrateStack clients.

## Overview

`cratestack-client-flutter` is a thin Rust crate that exposes the `cratestack-client-rust` `RuntimeHandle` through `flutter_rust_bridge`-friendly types. It is the Rust side of the architecture documented in [Offline-First with SQLite](https://cratestack.dev/guides/offline-first-sqlite): Rust owns state, persistence, and business logic; Flutter is UI only.

The public surface is purely `FlutterRuntime` plus wire-shaped POD structs (`FlutterRequest`, `FlutterResponse`, `FlutterRuntimeConfig`, `FlutterStateStoreConfig`, `FlutterRuntimeError`, etc.) — no Flutter widgets, no Dart code, and no schema-specific surface. Use this crate from a host-app cdylib that exports the bridge bindings.

## Installation

```toml
[dependencies]
cratestack-client-flutter = "0.19"
```

## Usage

```rust
use cratestack_client_flutter::{
    FlutterRuntime, FlutterRuntimeConfig, FlutterRuntimeCodec, FlutterRuntimeEnvelope,
    FlutterRuntimeTransportConfig, FlutterStateStoreConfig, FlutterRequest,
};

let runtime = FlutterRuntime::new(FlutterRuntimeConfig {
    base_url: "https://api.example.com".to_owned(),
    state_store: FlutterStateStoreConfig::JsonFile { path: "/app/state.json".to_owned() },
    transport: FlutterRuntimeTransportConfig {
        codec: FlutterRuntimeCodec::Cbor,
        envelope: FlutterRuntimeEnvelope::None,
    },
})?;

let response = runtime.execute(FlutterRequest {
    method: "GET".to_owned(),
    path: "/api/users".to_owned(),
    canonical_query: None,
    headers: vec![],
    body: vec![],
})?;
```

Codec options are `Cbor` and `Json`. Envelope options are `None`, `CoseSign1` and `CoseMac0`. A config can only *name* a signed envelope, because its keys cannot travel in it: `FlutterRuntime::new` refuses one with a `BadInput` that points at `FlutterRuntime::with_envelope` (feature `cose`), which takes the config, a `FlutterClientEnvelope` and the generated schema's `OP_CONTRACTS`.

## Streaming (`application/cbor-seq`)

For list-return procedures and any `Sequence`-kind RPC op, `FlutterRuntime::execute_streamed` delivers items **as bytes arrive on the wire** instead of buffering the full response body. On a flaky or metered mobile link this drops first-item latency from "buffer the whole body" to "decode one chunk."

The Rust shape is callback-driven; the typical Flutter integration wraps it with a `flutter_rust_bridge` `StreamSink<FlutterChunkWire>` so Dart code sees a normal `Stream<FlutterChunkWire>`:

```rust
// In your Flutter app's native crate (the one running flutter_rust_bridge_codegen):
use cratestack_client_flutter::{
    FlutterChunkWire, FlutterRequest, FlutterRuntime, FlutterRuntimeError,
};
use flutter_rust_bridge::frb;

#[frb(sync)]
pub fn execute_streamed(
    runtime: &FlutterRuntime,
    request: FlutterRequest,
    sink: flutter_rust_bridge::StreamSink<FlutterChunkWire>,
) -> Result<(), FlutterRuntimeError> {
    runtime.execute_streamed(request, move |chunk| {
        // Push to Dart. `add` returns Err if the Dart side cancelled
        // (await-for loop broke out / sink closed) — propagate that as
        // a cancellation signal so the stream stops cleanly.
        sink.add(chunk).is_ok()
    })
}
```

On the Dart side (after `flutter_rust_bridge_codegen generate`):

```dart
final Stream<FlutterChunkWire> stream = executeStreamed(
    runtime: runtime,
    request: request,
);

await for (final chunk in stream) {
    switch (chunk) {
        case FlutterChunkWire_Item(:final field0):
            final item = jsonDecode(await cborDecodeJson(bytes: field0)); // crate::cbor (cratestack#563)
            renderRow(item);
        case FlutterChunkWire_End():
            break;
        case FlutterChunkWire_Error(:final field0):
            handleError(field0);
            break;
    }
}
```

The chunked decoder (see `cratestack-client-rust::CborSeqChunkDecoder`) drives `reqwest::Response::bytes_stream()` and emits one `Item(Vec<u8>)` per complete CBOR item. Cancellation, terminal-end, and transport errors all flow as variants of `FlutterChunkWire`, so the Dart consumer needs just one match arm to cover all paths.

### RPC streaming

For schemas declared with `transport rpc`, list-return procedures (and any sequence-kind op) are served at `POST /rpc/{op_id}` with the same `application/cbor-seq` framing. `FlutterRuntime::rpc_call_streamed` is the dedicated entrypoint — same callback shape as `execute_streamed`, just constructs the `/rpc/{op_id}` URL for you:

```rust
#[frb(sync)]
pub fn rpc_call_streamed(
    runtime: &FlutterRuntime,
    op_id: String,
    input: Vec<u8>,
    headers: Vec<FlutterHeader>,
    sink: flutter_rust_bridge::StreamSink<FlutterChunkWire>,
) -> Result<(), FlutterRuntimeError> {
    runtime.rpc_call_streamed(&op_id, input, headers, move |chunk| sink.add(chunk).is_ok())
}
```

`op_id` is the dotted dispatch key the server emits — `model.User.list` for sequence-returning CRUD or `procedure.<name>` for list-return procedures. `input` is the codec-encoded RPC input body; decode each `FlutterChunkWire::Item(bytes)` on the Dart side against the right `Output` type for the op.

End-to-end tests live in [`tests/streaming_bridge.rs`](tests/streaming_bridge.rs).

### Decode-only mode (dio-driven HTTP)

The two entrypoints above run the HTTP request *and* the cbor-seq decoding in Rust. For apps that prefer to run the request via `dio` (or any Dart-side HTTP client) — to get native NSURLSession / OkHttp behavior, system proxy integration, Flutter DevTools visibility, or to share interceptors with the rest of the app — `FlutterCborSeqDecoder` exposes just the boundary scanner over FFI:

```rust
// On the Rust shim side, frb's auto-bridging is enough — no wrapper needed.
pub use cratestack_client_flutter::FlutterCborSeqDecoder;
```

```dart
import 'dart:convert';
import 'package:dio/dio.dart';

final decoder = FlutterCborSeqDecoder();
final response = await dio.post<ResponseBody>(
    '/rpc/$opId',
    data: input,
    options: Options(
        responseType: ResponseType.stream,
        headers: {
            'Accept': 'application/cbor-seq',
            'Content-Type': 'application/cbor',
        },
    ),
);

await for (final chunk in response.data!.stream) {
    final items = await decoder.feed(Uint8List.fromList(chunk));
    for (final item in items) {
        controller.add(jsonDecode(await cborDecodeJson(bytes: item))); // crate::cbor (cratestack#563)
    }
}
if (decoder.pendingLen() > 0) {
    controller.addError('truncated final cbor-seq frame');
}
```

`feed` is the unsigned consumer: it returns item bytes (an item starting with `Tag(48900)` is the stream's error sentinel) and refuses a `Tag(48901)` checkpoint of a signed chain-mode stream with a codec error, because the Flutter runtime does not verify chains yet (cratestack#1009). `feed_frames` returns each item as a `FlutterStreamFrame { kind, bytes }`, with `kind` one of `Item`, `Error` or `Checkpoint`, and never refuses a checkpoint; a COSE_Sign1 item (tag 18) is an `Item`. It is checked against the shared vectors in `conformance/cbor-seq/`.

A generated Dart client does this wiring for you: `CratestackRpcHttpAdapter(CratestackDioTransport(dio), baseUri: ...)` reads an `application/cbor-seq` answer frame by frame through a `CborSeqDecoderHandle`, with the HTTP stack chosen by the transport. Its default scanner is pure Dart; a host that wants this FFI decoder passes a `CborSeqDecoderHandle` backed by it as `cborSeqDecoder:`.

The decoder is a pure data structure — no I/O. The boundary-detection logic stays in Rust (where `minicbor::Decoder::skip` already lives); HTTP cancellation, retry, interceptors, and platform networking concerns stay in Dart with dio. Tests in [`tests/cbor_seq_decoder.rs`](tests/cbor_seq_decoder.rs).

This is **complementary** to `execute_streamed` / `rpc_call_streamed`, not a replacement — pick per request:

| Path | Best for |
|---|---|
| `execute_streamed` / `rpc_call_streamed` | Streaming is uncommon in the app and you want one HTTP stack (reqwest in Rust) for everything. |
| `FlutterCborSeqDecoder` + dio | Streaming is central; you want native HTTP visibility, dio interceptors, or to avoid shipping reqwest+rustls for the streaming path. |

## CBOR codec (`cratestack_cbor`, cratestack#563)

The [`cbor`](src/cbor/mod.rs) module wraps `cratestack-codec-cbor`'s `CborCodec` for `flutter_rust_bridge`. Unlike the
rest of this README's examples (which assume a separate native shim crate that depends on
`cratestack-client-flutter`), the CBOR bridge is wired directly into *this* crate — `encode_json`/`decode_json` in
`src/cbor/mod.rs` carry real `#[frb(sync)]` annotations, `Cargo.toml` declares `crate-type = ["cdylib", "rlib"]`, and
`flutter_rust_bridge.yaml` at the crate root points `flutter_rust_bridge_codegen` at `crate::cbor` directly. This is
the crate `flutter_rust_bridge_codegen` runs against to produce the `cratestack_cbor` pub.dev package (publishing
infrastructure is a separate, follow-up PR; this crate only carries the binding, its tests, and the CI verification
below). It composes with `FlutterCborSeqDecoder` above rather than overlapping: that type finds item *boundaries* in a
streamed body, `cbor::decode_json` decodes the bytes of each item once found.

The frb annotations and generated glue are feature-gated behind `frb-glue` (off by default — see `Cargo.toml`'s and
`src/lib.rs`'s comments), so a plain `cargo build`/`cargo test -p cratestack-client-flutter` never needs
`flutter_rust_bridge_codegen` to have run. Regenerate and exercise the real bridge with:

```bash
just frb-generate crates/cratestack-client-flutter        # writes src/frb_generated.rs + dart/lib/src/rust/ (gitignored)
cargo build -p cratestack-client-flutter --features frb-glue
```

or run the whole thing — generate, compile, `dart pub get`, and a real Dart round trip against the compiled cdylib —
in one step with `just frb-verify-client-flutter` (also CI's `flutter (cratestack-client-flutter frb bridge)` job).
The Dart harness lives at [`dart/verify_round_trip.dart`](dart/verify_round_trip.dart) — a hand-written, committed
script (the generated `dart/lib/src/rust/` it imports is not), so a Rust-side rename or signature change that would
silently break the Dart-facing API surface fails that script's `dart run` with a real Dart analyzer error, not just a
`flutter_rust_bridge_codegen generate` exit code.

The boundary type crossing the frb FFI edge is JSON text (`String`), not a native Dart value — flutter_rust_bridge has
no dynamic "any JSON value" wire type the way napi or wasm-bindgen do, so a Dart caller runs `jsonEncode`/`jsonDecode`
(both in `dart:convert`) on its side. The generated Dart signatures are synchronous (`Uint8List encodeJson(...)`, not
`Future<Uint8List> encodeJson(...)`) — confirmed by inspecting `dart/lib/src/rust/cbor.dart` after running
`flutter_rust_bridge_codegen generate` — which is the whole point of `#[frb(sync)]`: `benches/cbor_bridge/README.md`
measured the async-default binding at 0.5x pure-Dart `package:cbor` (i.e. **slower**), purely from per-call async
isolate/port dispatch overhead dwarfing the actual codec cost for a small payload.

`Decimal` round-trips as a plain JSON string, matching the Dart client generator's existing `Decimal` -> `String`
convention (`crates/cratestack-client-dart/src/wire_encode.rs`). `Uuid` does **not** byte-match a native
`uuid::Uuid`-typed struct's `CborCodec` encoding — see `src/cbor/mod.rs`'s module docs and
`tests/cbor_bridge.rs` for why (a JSON-shaped boundary can't carry `Serializer::is_human_readable() == false`) and
what that means for a future generator seam.

Round-trip tests: [`tests/cbor_bridge.rs`](tests/cbor_bridge.rs). Benchmark against pure-Dart `package:cbor`, with
real measured numbers (not carried over from another project): [`benches/cbor_bridge/README.md`](benches/cbor_bridge/README.md).

## COSE signed transport (`cose` feature, cratestack#1026)

With `--features cose` (implied by `frb-glue`; off by default, so a default build has no
`cratestack-cose` and no signature crate) the crate carries the signed transport of ADR 0006 for
`package:cratestack_cbor/cose.dart`. `cose::FlutterClientEnvelope` is an opaque handle built on
`CoseEnvelope::client` with `hmac(..)` (COSE_Mac0) and `ed25519_seed(..)` (COSE_Sign1) constructors, async
`seal_request` / `open_response`, and `mode`, `media_type`, `kid` getters. It only maps types: the
canonical query and the AAD inputs come from `cratestack_cose::CallBinding`, and the key never leaves
Rust. `FlutterCoseError` is a kind and a message because an enum with fields would make
`flutter_rust_bridge` generate a `freezed` class; a failed verification is always `Rejected` with no
message. `tests/cose_vectors.rs` drives the shared vectors through these types, ESP256 included
(`from_signer`, not bridged). The glue is generated from `crate::cbor,crate::cose`.

The keystore callback signer (cratestack#1151) is `FlutterClientEnvelope::esp256_external(public_key, sign, ..)`: `public_key` is a SEC1 point (uncompressed or compressed) or a P-256 SPKI (server keys stay SEC1 only), and `sign` is a Dart function returning a `FlutterSignOutcome` (a plain struct with a `Signed | Cancelled | TimedOut | Failed` kind), because a `DartFnFuture` that completes with an error panics in the generated glue. `ExternalSigner` (in `cratestack-cose`) still does the DER/raw conversion, low-`s` and verify-before-send; this crate adds a per-call slot (`cose/outcome.rs`) that carries the outcome kind out of the seal, since `cratestack-cose` wraps signer errors opaquely, so Dart sees `SignerCancelled`/`SignerTimedOut`/`SignerFailed` and not a bare misuse. `esp256_with` is the same thing over any Rust closure and is what `tests/cose_external_signer.rs` drives.

`FlutterRuntime::with_envelope(config, &envelope, OP_CONTRACTS)` (cratestack#1011) is the Rust-side route to the signed transport: the runtime seals every request and opens every response through `cratestack-client-rust`'s `RuntimeHandle::with_envelope`. The config must name the envelope's mode, the codec must be CBOR, raw requests must be RPC ones (`/rpc/{op_id}`), and streams are refused with `envelope_streams_unsupported` until chain verification of streamed responses (cratestack#1009) lands. `tests/cose_runtime.rs` covers the refusals and, against the `cose_roundtrip_server` example of `cratestack-api` (`CRATESTACK_COSE_SERVER`, as for the Dart live test), a signed round trip in both modes. A generated Dart client has no signed mode of its own: it never seals, and a transport that does is the only layer that can (ADR 0006 §11).

## See Also

- `cratestack-client-rust` — underlying runtime
- `cratestack-client-dart` — generated Dart surface
- [Offline-First with SQLite](https://cratestack.dev/guides/offline-first-sqlite)
- [Client Runtime](https://cratestack.dev/architecture/client-runtime)

## License

MIT
