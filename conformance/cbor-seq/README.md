# cbor-seq conformance vectors

One JSON file per vector, consumed by every `application/cbor-seq` framer:

- Rust: `crates/cratestack-codec-cbor/tests/cbor_seq_vectors.rs` (`CborSeqChunkDecoder`)
- TypeScript: `packages/cratestack-ts-types/tests/cbor-seq-vectors.test.ts` (`CborSeqBoundaryScanner`)
- Flutter FFI: `crates/cratestack-client-flutter/tests/cbor_seq_vectors.rs`
  (`FlutterCborSeqDecoder::feed_frames`, and `feed` for the checkpoint refusal)
- Dart: `crates/cratestack-client-dart/tests/fixtures/cbor_seq_vectors_test.dart`
  (`CratestackCborSeqScanner`, generated from
  `crates/cratestack-client-dart/templates/rpc_runtime/cbor_seq_scanner.dart.j2`).
  `just verify-dart` copies it into the generated `ci_rpc` package and runs it
  with `CRATESTACK_CBOR_SEQ_VECTORS` set to this directory.

Fields (all byte strings are lowercase hex):

| field | meaning |
| --- | --- |
| `name` | equals the file name without `.json` |
| `input` | the whole stream |
| `items` | the complete top-level items, in order (absent when `error` is set) |
| `kinds` | per item, `output`, `error` (leading tag 48900) or `checkpoint` (leading tag 48901, ADR 0006 chain mode) |
| `pending` | bytes left buffered once all input is fed (a truncated final item) |
| `error` | `"malformed"`: feeding the stream must fail with a framing error |

A runner feeds each vector whole, one byte at a time, and split at every
byte offset into two chunks; the result must be identical every way.
The tag wrapper is the whole classification: only a *leading* tag 48900 or
48901 makes an item an `error` or a `checkpoint`. A framer classifies and never
verifies; chain verification is `cratestack-cose`'s (ADR 0006 §11).
