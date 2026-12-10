// cratestack#1000: `CratestackRpcHttpAdapter.batchSeq` sends `/rpc/batch` as
// `application/cbor-seq` (one CBOR `RpcRequest` per item) and yields each
// answered frame as it arrives, over the HTTP seam with a fake transport. The
// server side is `crates/cratestack-pg/tests/rpc_batch_cbor_seq.rs`. Run by
// `just verify-dart` against the generated `ci_rpc` package.

import 'dart:async';
import 'dart:typed_data';

import 'package:cbor/simple.dart' as cbor;
import 'package:dart_verify_ci_rpc/dart_verify_ci_rpc.dart';
import 'package:flutter_test/flutter_test.dart';

class _Transport implements CratestackHttpTransport {
  _Transport(this.respond);

  final CratestackHttpResponse Function(CratestackHttpRequest) respond;
  final List<CratestackHttpRequest> requests = [];

  @override
  Future<CratestackHttpResponse> send(CratestackHttpRequest request) async {
    requests.add(request);
    return respond(request);
  }
}

CratestackRpcHttpAdapter _adapter(
  CratestackHttpTransport transport, {
  CratestackWireFormat format = CratestackWireFormat.cbor,
}) => CratestackRpcHttpAdapter(
  transport,
  baseUri: Uri.parse('http://127.0.0.1:9'),
  format: format,
);

Uint8List _seq(Iterable<Object?> values) {
  final out = BytesBuilder();
  for (final value in values) {
    out.add(cbor.cbor.encode(value));
  }
  return out.takeBytes();
}

CratestackHttpResponse _seqAnswer(Stream<Uint8List> body, {int status = 200}) =>
    CratestackHttpResponse(
      status: status,
      headers: {'Content-Type': 'application/cbor-seq'},
      body: body,
    );

Map<String, Object?> _answer(int id) => {
  'id': id,
  'output': {'echoed': id},
};

const _requests = [
  RpcRequest(id: 1, op: 'procedure.ping', input: {'args': {'message': 'a'}}),
  RpcRequest(id: 2, op: 'procedure.ping', input: {'args': {'message': 'b'}}),
];

void main() {
  test('sends one CBOR item per request under the cbor-seq type', () async {
    final transport = _Transport(
      (_) => _seqAnswer(Stream.value(_seq([_answer(1), _answer(2)]))),
    );
    final frames = await _adapter(transport).batchSeq(_requests).toList();
    expect(frames.map((f) => f.id), [1, 2]);
    expect(frames[1].output, {'echoed': 2});

    final sent = transport.requests.single;
    expect(sent.method, 'POST');
    expect(sent.uri.path, '/rpc/batch');
    expect(sent.headers['Content-Type'], 'application/cbor-seq');
    expect(sent.headers['Accept'], 'application/cbor-seq');
    final items = await CratestackCborSeqScanner().feed(sent.body!);
    expect(items, hasLength(2));
    final first = cbor.cbor.decode(items[0]) as Map;
    expect(first['id'], 1);
    expect(first['op'], 'procedure.ping');
    expect(first['input'], {'args': {'message': 'a'}});
  });

  test('an answer is yielded before the rest of the body has arrived', () async {
    final body = StreamController<Uint8List>();
    final adapter = _adapter(_Transport((_) => _seqAnswer(body.stream)));
    final frames = StreamIterator(adapter.batchSeq(_requests));
    final wire = _seq([_answer(1), _answer(2)]);
    final split = _seq([_answer(1)]).length + 2;
    body.add(Uint8List.sublistView(wire, 0, split));
    expect(await frames.moveNext().timeout(const Duration(seconds: 5)), isTrue);
    expect(frames.current.id, 1);
    body.add(Uint8List.sublistView(wire, split));
    unawaited(body.close());
    expect(await frames.moveNext(), isTrue);
    expect(frames.current.id, 2);
    expect(await frames.moveNext(), isFalse);
  });

  test('a failing frame carries its own error and the rest still arrive', () async {
    final answers = _seq([
      _answer(1),
      {'id': 2, 'error': {'code': 'not_found', 'message': 'no such op'}},
    ]);
    final adapter = _adapter(_Transport((_) => _seqAnswer(Stream.value(answers))));
    final frames = await adapter.batchSeq(_requests).toList();
    expect(frames[0].error, isNull);
    expect(frames[1].error!.code, 'not_found');
  });

  test('an in-band error item ends the stream after the frames before it', () async {
    final wire = BytesBuilder()
      ..add(_seq([_answer(1)]))
      ..add([0xd9, 0xbf, 0x04])
      ..add(cbor.cbor.encode({
        'code': 'invalid_argument',
        'message': 'batch exceeds maximum of 1000 items',
      }));
    final adapter = _adapter(
      _Transport((_) => _seqAnswer(Stream.value(wire.takeBytes()))),
    );
    final received = <int>[];
    await expectLater(
      adapter.batchSeq(_requests).forEach((frame) => received.add(frame.id)),
      throwsA(isA<CratestackRpcException>().having(
        (e) => e.code, 'code', 'invalid_argument',
      )),
    );
    expect(received, [1]);
  });

  test('a refusal is the typed exception and a truncated answer is a format error', () async {
    final refused = _adapter(_Transport((_) => CratestackHttpResponse.buffered(
      status: 401,
      headers: {'Content-Type': 'application/cbor'},
      body: cbor.cbor.encode({'code': 'unauthenticated', 'message': 'no'}),
    )));
    await expectLater(
      refused.batchSeq(_requests).toList(),
      throwsA(isA<CratestackRpcException>().having((e) => e.status, 'status', 401)),
    );
    final whole = _seq([_answer(1)]);
    final truncated = _adapter(_Transport(
      (_) => _seqAnswer(Stream.value(Uint8List.sublistView(whole, 0, whole.length - 2))),
    ));
    await expectLater(truncated.batchSeq(_requests).toList(), throwsFormatException);
  });

  test('the JSON wire format cannot send a cbor-seq batch', () async {
    final adapter = _adapter(
      _Transport((_) => CratestackHttpResponse.buffered(status: 204)),
      format: CratestackWireFormat.json,
    );
    await expectLater(adapter.batchSeq(_requests).toList(), throwsStateError);
  });
}
