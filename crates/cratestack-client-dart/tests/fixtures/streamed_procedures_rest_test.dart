// cratestack#998: the streamed sibling of a list-returning REST procedure
// (`searchPostsStreamed`) asks for `application/cbor-seq` and yields each item
// as its bytes arrive. Driven through a scripted `CratestackHttpTransport`, so
// the chunks are exactly what the test hands over, with the package's own
// codec (native `cratestack_cbor`, or pure Dart, as the package was generated).
//
// Covers: the `Accept` and route, the first item arriving before the body
// ends (incremental delivery), items split across tiny chunks, a mid-stream
// `Tag(48900)` error item surfacing as the typed `CratestackRestException`
// and not as a decode failure, a non-2xx answer throwing before any item, a
// server that answers with one buffered array, a plugged-in scanner, and an
// adapter that cannot stream. Run by `just verify-dart` against the generated
// `ci_rest` package (library name `dart_verify_ci_rest`).

import 'dart:async';
import 'dart:typed_data';

import 'package:cbor/simple.dart' as cbor;
import 'package:dart_verify_ci_rest/dart_verify_ci_rest.dart';
import 'package:flutter_test/flutter_test.dart';

class _Script implements CratestackHttpTransport {
  _Script(this.respond);

  final CratestackHttpResponse Function(CratestackHttpRequest) respond;
  final List<CratestackHttpRequest> requests = [];

  @override
  Future<CratestackHttpResponse> send(CratestackHttpRequest request) async {
    requests.add(request);
    return respond(request);
  }
}

CratestackHttpResponse _seq(Stream<Uint8List> body, {int status = 200}) =>
    CratestackHttpResponse(
      status: status,
      headers: {'Content-Type': 'application/cbor-seq'},
      body: body,
    );

DartVerifyCiRestCratestackClient _client(
  CratestackHttpTransport transport, {
  CborSeqDecoderHandle Function()? decoder,
}) => DartVerifyCiRestCratestackClient(
  CratestackHttpAdapter(
    transport,
    baseUri: Uri.parse('http://127.0.0.1:9'),
    cborSeqDecoder: decoder,
  ),
  basePath: '',
);

Map<String, Object?> _post(int id, String title) => {
  'id': id,
  'title': title,
  'status': 'published',
  'published': true,
  'authorId': 1,
  'viewCount': '9223372036854775807',
};

/// One cbor-seq item per value.
Uint8List _items(Iterable<Object?> values) {
  final out = BytesBuilder();
  for (final value in values) {
    out.add(cbor.cbor.encode(value));
  }
  return out.takeBytes();
}

/// `Tag(48900, body)`: the in-band error item (`RPC_STREAM_ERROR_TAG`).
Uint8List _errorItem(Map<String, Object?> body) =>
    Uint8List.fromList([0xd9, 0xbf, 0x04, ...cbor.cbor.encode(body)]);

void main() {
  test('asks for application/cbor-seq on the procedure route', () async {
    final transport = _Script((_) => _seq(Stream.value(_items([_post(1, 'a')]))));
    final posts = await _client(transport)
        .procedures
        .searchPostsStreamed(const SearchPostsArgs())
        .toList();

    expect(posts.single.title, 'a');
    expect(posts.single.viewCount, BigInt.parse('9223372036854775807'));
    final request = transport.requests.single;
    expect(request.method, 'POST');
    expect(request.uri.path, '/\$procs/searchPosts');
    expect(request.headers['Accept'], startsWith('application/cbor-seq'));
  });

  test('the first item arrives before the body ends', () async {
    final body = StreamController<Uint8List>();
    final client = _client(_Script((_) => _seq(body.stream)));
    final items = StreamIterator(
      client.procedures.searchPostsStreamed(const SearchPostsArgs()),
    );

    final wire = _items([_post(1, 'first'), _post(2, 'a longer second item')]);
    // Item 1 whole and the first bytes of item 2.
    final split = _items([_post(1, 'first')]).length + 3;
    body.add(Uint8List.sublistView(wire, 0, split));

    expect(
      await items.moveNext().timeout(const Duration(seconds: 5)),
      isTrue,
      reason: 'the first item must not wait for the end of the body',
    );
    expect(items.current.title, 'first');

    body.add(Uint8List.sublistView(wire, split));
    // Not awaited: `close()` completes only once the paused iterator has
    // consumed the done event.
    unawaited(body.close());
    expect(await items.moveNext(), isTrue);
    expect(items.current.title, 'a longer second item');
    expect(await items.moveNext(), isFalse);
  });

  test('items split across tiny chunks still decode in order', () async {
    final wire = _items([_post(1, 'a'), _post(2, 'b'), _post(3, 'c')]);
    final chunks = [
      for (var i = 0; i < wire.length; i += 2)
        Uint8List.sublistView(wire, i, i + 2 > wire.length ? wire.length : i + 2),
    ];
    final posts = await _client(_Script((_) => _seq(Stream.fromIterable(chunks))))
        .procedures
        .searchPostsStreamed(const SearchPostsArgs())
        .toList();
    expect(posts.map((post) => post.title), ['a', 'b', 'c']);
  });

  test('a mid-stream Tag(48900) item is a CratestackRestException', () async {
    final wire = Uint8List.fromList([
      ..._items([_post(1, 'a')]),
      ..._errorItem({'code': 'INTERNAL', 'message': 'boom'}),
    ]);
    final stream = _client(_Script((_) => _seq(Stream.value(wire))))
        .procedures
        .searchPostsStreamed(const SearchPostsArgs());

    await expectLater(
      stream,
      emitsInOrder([
        isA<Post>().having((post) => post.title, 'title', 'a'),
        emitsError(
          isA<CratestackRestException>()
              .having((e) => e.code, 'code', 'INTERNAL')
              .having((e) => e.message, 'message', 'boom'),
        ),
        emitsDone,
      ]),
    );
  });

  test('a body that stops mid-item is an error, not a silent end', () async {
    final wire = _items([_post(1, 'a')]);
    final stream = _client(
      _Script((_) => _seq(Stream.value(Uint8List.sublistView(wire, 0, wire.length - 2)))),
    ).procedures.searchPostsStreamed(const SearchPostsArgs());
    await expectLater(stream, emitsError(isA<FormatException>()));
  });

  test('a non-2xx answer throws before any item', () async {
    final transport = _Script(
      (_) => CratestackHttpResponse.buffered(
        status: 403,
        headers: {'Content-Type': 'application/cbor'},
        body: cbor.cbor.encode({'code': 'FORBIDDEN', 'message': 'no'}),
      ),
    );
    final stream = _client(transport)
        .procedures
        .searchPostsStreamed(const SearchPostsArgs());
    await expectLater(
      stream,
      emitsError(
        isA<CratestackRestException>()
            .having((e) => e.status, 'status', 403)
            .having((e) => e.code, 'code', 'FORBIDDEN'),
      ),
    );
  });

  test('a buffered array answer is replayed item by item', () async {
    final transport = _Script(
      (_) => CratestackHttpResponse.buffered(
        status: 200,
        headers: {'Content-Type': 'application/cbor'},
        body: cbor.cbor.encode([_post(1, 'a'), _post(2, 'b')]),
      ),
    );
    final posts = await _client(transport)
        .procedures
        .searchPostsStreamed(const SearchPostsArgs())
        .toList();
    expect(posts.map((post) => post.title), ['a', 'b']);
  });

  test('the buffered call keeps working unchanged', () async {
    final transport = _Script(
      (_) => CratestackHttpResponse.buffered(
        status: 200,
        headers: {'Content-Type': 'application/cbor'},
        body: cbor.cbor.encode([_post(1, 'a')]),
      ),
    );
    final posts = await _client(transport)
        .procedures
        .searchPosts(const SearchPostsArgs());
    expect(posts.single.title, 'a');
    expect(transport.requests.single.headers['Accept'], isNot(contains('cbor-seq')));
  });

  test('cborSeqDecoder plugs in a scanner of the host\'s choosing', () async {
    var made = 0;
    final wire = _items([_post(1, 'a')]);
    final posts = await _client(
      _Script((_) => _seq(Stream.value(wire))),
      decoder: () {
        made += 1;
        return CratestackCborSeqScanner();
      },
    ).procedures.searchPostsStreamed(const SearchPostsArgs()).toList();
    expect(posts, hasLength(1));
    expect(made, 1);
  });

  test('an adapter that cannot stream is an UnsupportedError', () async {
    final client = DartVerifyCiRestCratestackClient(
      _NoStreamAdapter(),
      basePath: '',
    );
    await expectLater(
      client.procedures.searchPostsStreamed(const SearchPostsArgs()),
      emitsError(isA<UnsupportedError>()),
    );
  });
}

class _NoStreamAdapter implements CratestackClientAdapter {
  @override
  Future<Object?> execute(
    CratestackRequest request, {
    CratestackCallOptions? options,
  }) async => null;
}
