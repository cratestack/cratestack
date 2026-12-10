# How signed transport works in Dart

`package:cratestack_cbor/cose.dart` signs requests and opens signed responses for a Dart client. The server side is in [how signed transport works on the server](signed-transport.md). Use of the package: [the `cratestack_cbor` README](../dart-packages/cratestack_cbor/README.md).

## Signed transport (COSE) — `package:cratestack_cbor/cose.dart`

A server behind CrateStack's envelope layer (ADR 0006) accepts only
`COSE_Sign1` or `COSE_Mac0` bodies, bound to the call by an AAD neither side
sends. This package seals and opens them through the **one** Rust
implementation, `cratestack-cose`, over the same backends as the codec —
flutter_rust_bridge natively, the `cratestack-cbor-wasm` build on the web.
There is **no Dart reimplementation** of COSE, the canonical query or the
AAD, and no crypto in `lib/`. Codec-only apps import nothing new: the
runtime is the codec's, started once.

```dart
import 'package:cratestack_cbor/cose.dart';

final envelope = await ClientEnvelope.create(
  signer: Ed25519Signer.fromSeed(seed), // in memory: never a device key
  serverKeys: [CoseServerKey.ed25519(serverPublicKey)], // pinned at enrolment
  audience: 'payments', // the configured service name, never the host
);

final binding = CallBinding(
  method: 'POST',
  route: 'procedure.echo', // the RPC op id, or the REST route template
  contractSha: opContractDigest, // 32 bytes, the generated client's OP_CONTRACTS
);
final sealed = await envelope.sealRequest(cborPayload, binding);
// POST `sealed` with Content-Type and Accept: envelope.mediaType and
// Cratestack-Contract: ClientEnvelope.contractHeaderValue(opContractDigest)
final opened = await envelope.openResponse(
  responseBody,
  binding: binding,
  sealedRequest: sealed,
  status: 200,
);
final reply = codec.decodeJson(opened.payload);
```

- **Signers:** `HmacSigner(CoseAlg, secret)` for `COSE_Mac0` (at least 32
  random bytes) and `Ed25519Signer.fromSeed(seed)` for `COSE_Sign1`. Both hold
  the key in memory, so they are for service credentials and tests. A key that
  must stay in the Android Keystore, the Secure Enclave or WebCrypto signs
  through `ExternalSigner.esp256` (next section). `CoseSigner` is sealed:
  an exhaustive `switch` over it needs a third arm.
- **External signer (keystore).** See the section below.
- **Compact wire keys / other payload types.** `CallBinding(payloadType: ..,
  payloadAccept: [..])` seals the payload under that media type (bound in the
  AAD; compact keys are `application/vnd.cratestack.compact+cbor`) and lets
  the answer come back in the listed types, as the Rust client's `seal_call`
  does. Send `envelope.selectorHeaders(binding)` (the
  `Cratestack-Payload-Type` / `Cratestack-Payload-Accept` headers, empty for a
  default call) with the body, pass the response's `Cratestack-Payload-Type`
  header to `openResponse(responsePayloadType: ..)`, and read
  `Opened.payloadType`. A type the call did not accept is `CoseRejected`; a
  type that cannot be sealed is `CoseMisuse`.
- **Mount parameters come first.** `CallBinding.pathParams` are the values the
  server's router matched, in order: if it is mounted under a path with
  parameters (`nest("/t/{tenant}", ..)`), the mount's values precede the
  route's own, as in the Rust client.
- **Required only,** like the Rust client: every request is sealed, and only
  a response to a sealed request opens.
- **Errors:** every failure the Rust side reports is a `CoseException`; the
  constructors of the key and binding types throw `ArgumentError` for what can
  never be right (a digest that is not 32 bytes, a non-HMAC algorithm for an
  HMAC type), and `contractHeaderValue` before the backend started is a
  `StateError`. The in-memory signers keep their key bytes for as long as they
  are reachable (Dart cannot wipe memory): drop them once the envelope exists.
  `CoseRejected` is any
  failed verification and carries no detail, so the client is no more of an
  oracle than the server; `CoseMisuse` is a key or binding that is wrong
  locally.
- **Headers you set yourself:** a bound `Idempotency-Key` or `If-Match` goes
  into `CallBinding` *and* onto the request, byte for byte, or the server
  answers `401`.
- **Binding version 2.** The sealed bytes are the shared vectors'
  (`crates/cratestack-cose/tests/vectors`), which `test/cose/` checks through
  this public API on both backends, with no copy of the files.
- **`cose_testing.dart`** pins `iat` and `cti` for those vectors
  (`ClientEnvelopeForVectors.forVectors`). A pinned `cti` is a replayed
  request: never in production code.
- **Size:** `cratestack-cose` and its crypto add about 460 KB to the stripped
  Linux x86_64 library (956,096 to 1,417,784 bytes) and about 270 KB to the
  web `.wasm` (130,810 to 403,503 bytes after `wasm-opt`; gzipped 48,667 to
  168,114). Both artifacts carry it for every app, COSE or not, because the
  vendored binaries are built once. `@cratestack/cbor-web` on npm is built
  without it and stays codec-only.

`test/cose/live_test.dart` (tag `live`) runs a real round trip against the
example server of `crates/cratestack-api`, with the real clock and
randomness: `CRATESTACK_COSE_SERVER=<path of the built cose_roundtrip_server
example> dart test test/cose/live_test.dart`. `just cbor-verify-package`
builds the server and sets the variable.

### Keystore keys: `ExternalSigner.esp256` (cratestack#1151)

For a P-256 key that must never enter the process, the envelope is given the
key's **public** half and a callback that signs. The callback receives the
complete to-be-signed bytes and returns an ECDSA signature over the SHA-256 of
exactly those bytes; the CBOR, the binding, DER to raw `r || s`, low-`s`, and a
check that the signature verifies under your public key before anything is
sent are all `cratestack-cose`'s, so the callback does none of it. The `kid`
is derived from the public key (`envelope.kid`), never supplied.

```dart
final signer = ExternalSigner.esp256(
  publicKey: publicKey, // SEC1 point or a SubjectPublicKeyInfo
  timeout: const Duration(seconds: 60), // required: only your app knows
  sign: (tbs) async {
    try {
      return SignOutcome.signature(await keystore.sign(tbs));
    } on PromptDismissed {
      return const SignOutcome.cancelled();
    } catch (e) {
      return const SignOutcome.failed('keystore unavailable');
    }
  },
);
final envelope = await ClientEnvelope.create(
  signer: signer,
  serverKeys: [CoseServerKey.ed25519(serverPublicKey)],
  audience: 'payments',
);
```

- **Sign the bytes as given, never a digest** (the platform hashes for you).
  Android: `Signature.getInstance("SHA256withECDSA")`, `update(tbs)`,
  `sign()`. iOS: `SecKeyCreateSignature(key, .ecdsaSignatureMessageX962SHA256,
  tbs, &error)`. Web: `crypto.subtle.sign({name: 'ECDSA', hash: 'SHA-256'},
  key, tbs)`. DER (Android, iOS) and raw `r || s` (WebCrypto) are both
  accepted, and a high `s` is normalised.
- **The public key** is a SEC1 point (65 bytes uncompressed or 33 bytes
  compressed) or a P-256 `SubjectPublicKeyInfo` (Android's
  `publicKey.encoded`). Server keys (`CoseServerKey.p256Sec1`) stay SEC1 only. Anything else, a
  point off the curve, or an SPKI of another curve or with trailing bytes is
  `CoseMisuse` from `ClientEnvelope.create`.
- **Return an outcome, do not throw.** `SignOutcome.signature(bytes)`,
  `.cancelled()` (the person dismissed the prompt: `CoseSignerCancelled`),
  `.timedOut()` (`CoseSignerTimedOut`) and `.failed(message)`
  (`CoseSignerFailed(message)`). A throw is still caught and becomes
  `CoseSignerFailed`, naming the exception's type but not its text.
- **A signature that is not a valid one by your key is `CoseMisuse`**, not a
  signer failure: the callback did not fail, the bytes are wrong.
- **`timeout` is required and has no default.** Exceeding it is
  `CoseSignerTimedOut`. It does **not** cancel the platform prompt: the
  callback keeps running and its late answer is discarded. A Dart isolate that
  dies mid-call leaves that seal pending.
- The callback runs once per seal, on the isolate that called `sealRequest`.
  Seals may overlap; each keeps its own outcome.

### Through the Rust runtime: `FlutterRuntime::with_envelope` (cratestack#1011)

An app that sends its calls through `cratestack-client-flutter`'s `FlutterRuntime` (a native shim crate, not the Dart `cose.dart` API above) seals through the same `cratestack-cose`. `FlutterRuntimeEnvelope` names the mode (`CoseSign1`, `CoseMac0`), but a config cannot carry a key, so `FlutterRuntime::new` refuses one with a `BadInput` that points at `FlutterRuntime::with_envelope(config, &FlutterClientEnvelope, OP_CONTRACTS)` (feature `cose`). Raw requests must be RPC ones; a stream is refused as `envelope_streams_unsupported` until chain verification (cratestack#1009). A generated Dart client has no signed mode of its own: it never seals, and a transport that does is the only layer that can (ADR 0006 §11).

## Related

- [How signed transport works on the server](signed-transport.md)
- [`cratestack_cbor` README](../dart-packages/cratestack_cbor/README.md)
