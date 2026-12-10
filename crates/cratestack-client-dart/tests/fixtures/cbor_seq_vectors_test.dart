// cratestack#1002: the shared `conformance/cbor-seq/*.json` vectors (also run
// by the Rust decoder's `tests/cbor_seq_vectors.rs` and the TypeScript
// scanner's `cbor-seq-vectors.test.ts`) through the generated pure-Dart
// `CratestackCborSeqScanner`. See `conformance/cbor-seq/README.md`.
// Run by `just verify-dart` inside the generated `ci_rpc` package;
// `CRATESTACK_CBOR_SEQ_VECTORS` is the vectors directory.
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:dart_verify_ci_rpc/dart_verify_ci_rpc.dart';
import 'package:flutter_test/flutter_test.dart';

// Vectors every framer must carry; a deleted file fails the suite.
const required = <String>[
  'empty-stream',
  'tag-48900-terminal',
  'tag-48900-mid-stream',
  'truncated-final-item',
  'cose-sign1-item',
  'cose-sign1-wrapping-48900',
  'tag-48901-checkpoint',
  'cose-sign1-wrapping-48901',
  'tag-48901-nested-in-array',
  'tag-48901-then-48900',
];

Uint8List fromHex(String text) => Uint8List.fromList(<int>[
      for (var i = 0; i < text.length; i += 2) int.parse(text.substring(i, i + 2), radix: 16),
    ]);

String toHex(Uint8List bytes) => bytes.map((b) => b.toRadixString(16).padLeft(2, '0')).join();

/// `error` when [item] leads with Tag(48900), `checkpoint` for Tag(48901)
/// (ADR 0006 chain mode), else `output` (a COSE_Sign1, tag 18, is an
/// ordinary item).
String kindOf(Uint8List item) {
  if (item.isEmpty || item[0] >> 5 != 6) return 'output';
  final info = item[0] & 0x1f;
  if (info <= 23) return 'output';
  final width = const <int, int>{24: 1, 25: 2, 26: 4, 27: 8}[info]!;
  var tag = 0;
  for (var i = 0; i < width; i++) {
    tag = tag * 256 + item[1 + i];
  }
  if (tag == cratestackRpcStreamErrorTag) return 'error';
  return tag == cratestackRpcStreamCheckpointTag ? 'checkpoint' : 'output';
}

/// The items and pending length, or `null` when the scanner rejects the stream.
Future<({List<Uint8List> items, int pending})?> run(List<Uint8List> chunks) async {
  final scanner = CratestackCborSeqScanner();
  final items = <Uint8List>[];
  try {
    for (final chunk in chunks) {
      items.addAll(await scanner.feed(chunk));
    }
  } on FormatException {
    return null;
  }
  return (items: items, pending: scanner.pendingLen());
}

List<List<Uint8List>> chunkings(Uint8List input) => <List<Uint8List>>[
      <Uint8List>[input],
      for (var at = 0; at <= input.length; at++)
        <Uint8List>[Uint8List.sublistView(input, 0, at), Uint8List.sublistView(input, at)],
      <Uint8List>[for (final byte in input) Uint8List.fromList(<int>[byte])],
    ];

void main() {
  final dir = Directory(Platform.environment['CRATESTACK_CBOR_SEQ_VECTORS']!);
  final files = dir.listSync().whereType<File>().where((f) => f.path.endsWith('.json')).toList()
    ..sort((a, b) => a.path.compareTo(b.path));
  final vectors = <Map<String, dynamic>>[
    for (final file in files) jsonDecode(file.readAsStringSync()) as Map<String, dynamic>,
  ];

  test('loads the required vectors', () {
    final names = vectors.map((v) => v['name']).toSet();
    expect(vectors.length, greaterThanOrEqualTo(required.length));
    for (final name in required) {
      expect(names, contains(name));
    }
  });

  for (final vector in vectors) {
    test('${vector['name']}: identical result for whole, byte-wise and every split', () async {
      final input = fromHex(vector['input'] as String);
      var runs = 0;
      for (final chunks in chunkings(input)) {
        runs++;
        final result = await run(chunks);
        if (vector['error'] != null) {
          expect(result, isNull, reason: 'expected a framing error');
          continue;
        }
        expect(result, isNotNull, reason: 'unexpected framing error');
        expect(result!.items.map(toHex).toList(), vector['items']);
        expect(result.pending, ((vector['pending'] as String?) ?? '').length ~/ 2);
        expect(result.items.map(kindOf).toList(), vector['kinds']);
      }
      expect(runs, input.length + 3, reason: 'the chunking loop must run');
    });
  }
}
