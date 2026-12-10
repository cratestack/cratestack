# cbor-seq conformance vectors

One JSON file per vector, consumed by every `application/cbor-seq` framer:

- Rust: `crates/cratestack-codec-cbor/tests/cbor_seq_vectors.rs` (`CborSeqChunkDecoder`)
- TypeScript: `packages/cratestack-ts-types/tests/cbor-seq-vectors.test.ts` (`CborSeqBoundaryScanner`)
- Dart: not wired to a runner yet; the scanner is generated from
  `crates/cratestack-client-dart/templates/rpc_runtime/cbor_seq_scanner.dart.j2`.
  A Dart test reads these same files (`input`, `items`, `pending`, `error`).

Fields (all byte strings are lowercase hex):

| field | meaning |
| --- | --- |
| `name` | equals the file name without `.json` |
| `input` | the whole stream |
| `items` | the complete top-level items, in order (absent when `error` is set) |
| `kinds` | per item, `output` or `error` (`error` = leading tag 48900) |
| `pending` | bytes left buffered once all input is fed (a truncated final item) |
| `error` | `"malformed"`: feeding the stream must fail with a framing error |

A runner feeds each vector whole, one byte at a time, and split at every
byte offset into two chunks; the result must be identical every way.
Tag 48901 (ADR 0006 chain mode) cases belong here too.
