// An application's own error (a server-side `DomainError`) over REST: the
// answer is the application's body, raw, marked by the
// `cratestack-domain-error` header, read through
// `CratestackRestException.domainError`. Run by `just verify-dart` against
// the generated `ci_rest` package.

import 'dart:convert';

import 'package:dart_verify_ci_rest/dart_verify_ci_rest.dart';
import 'package:flutter_test/flutter_test.dart';

const _body = '{"error":{"message":"Re-engagement window closed","code":131047}}';

/// Answers the one request with [status], [headers] and [body].
class _Answer implements CratestackHttpTransport {
  _Answer(this.status, this.headers, this.body);

  final int status;
  final Map<String, String> headers;
  final List<int> body;

  @override
  Future<CratestackHttpResponse> send(CratestackHttpRequest request) async =>
      CratestackHttpResponse.buffered(status: status, headers: headers, body: body);
}

Future<CratestackRestException> _error(_Answer answer) async {
  try {
    await CratestackHttpAdapter(
      answer,
      baseUri: Uri.parse('http://127.0.0.1:9'),
      format: CratestackWireFormat.json,
    ).execute(const CratestackRequest(method: 'POST', path: '/x'));
  } on CratestackRestException catch (error) {
    return error;
  }
  fail('expected a CratestackRestException');
}

void main() {
  test('a marked answer is the domain error, its body byte for byte', () async {
    final error = await _error(_Answer(
      410,
      {'Content-Type': 'application/json', 'Cratestack-Domain-Error': 'window_closed'},
      utf8.encode(_body),
    ));
    final domain = error.domainError!;
    expect(domain.status, 410);
    expect(domain.code, 'window_closed');
    expect(domain.contentType, 'application/json');
    expect(domain.body, _body);
    expect(error.toString(), isNot(contains('Re-engagement')));
    expect(domain.toString(), isNot(contains('Re-engagement')));
  });

  test('a text body is read as text', () async {
    final error = await _error(_Answer(
      502,
      {'content-type': 'text/plain', 'cratestack-domain-error': 'upstream'},
      utf8.encode('upstream down'),
    ));
    expect(error.domainError!.body, 'upstream down');
    expect(error.domainError!.contentType, 'text/plain');
  });

  test('an envelope with the member reads the same', () async {
    final envelope = {
      'code': 'DOMAIN_ERROR',
      'message': 'Gone',
      'domainError': {
        'status': 410,
        'code': 'window_closed',
        'contentType': 'application/json',
        'body': _body,
      },
    };
    final error = await _error(_Answer(
      410,
      {'content-type': 'application/json'},
      utf8.encode(jsonEncode(envelope)),
    ));
    expect(error.domainError!.body, _body);
  });

  test('an ordinary error, or a malformed member, is not a domain error', () async {
    final plain = await _error(_Answer(
      404,
      {'content-type': 'application/json'},
      utf8.encode(jsonEncode({'code': 'NOT_FOUND', 'message': 'no'})),
    ));
    expect(plain.domainError, isNull);
    final malformed = await _error(_Answer(
      410,
      {'content-type': 'application/json'},
      utf8.encode(jsonEncode({
        'code': 'DOMAIN_ERROR',
        'domainError': {'status': 200, 'code': 'x', 'contentType': 'a/b', 'body': ''},
      })),
    ));
    expect(malformed.domainError, isNull);
  });
}
