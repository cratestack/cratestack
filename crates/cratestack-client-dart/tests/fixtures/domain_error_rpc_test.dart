// An application's own error (a server-side `DomainError`) over RPC: the
// error body carries it in its `domainError` member, unary and in a batch
// frame, read through `CratestackRpcException.domainError`. Run by
// `just verify-dart` against the generated `ci_rpc` package.

import 'dart:convert';

import 'package:dart_verify_ci_rpc/dart_verify_ci_rpc.dart';
import 'package:flutter_test/flutter_test.dart';

const _body = '{"error":{"message":"Re-engagement window closed","code":131047}}';

Map<String, Object?> _errorBody({Object? member}) => {
      'code': 'not_found',
      'message': 'Gone',
      'domainError': member ??
          {
            'status': 410,
            'code': 'window_closed',
            'contentType': 'application/json',
            'body': _body,
          },
    };

/// Answers the one request with [status] and the JSON [body].
class _Answer implements CratestackHttpTransport {
  _Answer(this.status, this.body);

  final int status;
  final Object? body;

  @override
  Future<CratestackHttpResponse> send(CratestackHttpRequest request) async =>
      CratestackHttpResponse.buffered(
        status: status,
        headers: {'Content-Type': 'application/json', 'Retry-After': '120'},
        body: utf8.encode(jsonEncode(body)),
      );
}

Future<CratestackRpcException> _error(int status, Object? body) async {
  try {
    await CratestackRpcHttpAdapter(
      _Answer(status, body),
      baseUri: Uri.parse('http://127.0.0.1:9'),
      format: CratestackWireFormat.json,
    ).call('x', {});
  } on CratestackRpcException catch (error) {
    return error;
  }
  fail('expected a CratestackRpcException');
}

void main() {
  test('a unary error carries the domain error, its body exactly as sent', () async {
    final error = await _error(410, _errorBody());
    expect(error.body.code, 'not_found');
    final domain = error.domainError!;
    expect(domain.status, 410);
    expect(domain.code, 'window_closed');
    expect(domain.contentType, 'application/json');
    expect(domain.body, _body);
    expect(error.headers['retry-after'], '120');
    expect(domain.toString(), isNot(contains('Re-engagement')));
  });

  test('a batch frame reads the same', () {
    final frame = RpcResponseFrame.fromWire({'id': 1, 'error': _errorBody()});
    expect(frame.error!.domainError!.body, _body);
  });

  test('an ordinary error, or a malformed member, is not a domain error', () async {
    expect((await _error(404, {'code': 'not_found', 'message': 'no'})).domainError, isNull);
    expect((await _error(410, _errorBody(member: 'nope'))).domainError, isNull);
    expect(
      (await _error(410, _errorBody(member: {'status': 410, 'code': 'x', 'contentType': 'a/b'})))
          .domainError,
      isNull,
    );
  });
}
