// A page that serves the vendored wasm from its own folder names it in a
// `<meta name="cratestack-cbor-wasm-base">` (a Flutter release moved under
// `v/<id>/`, whose `assetBase` this package cannot read). Its own file, as
// `web_cbor_repeat_init_test.dart` is: what is under test is the first load
// in the page, so no other test may have loaded the module already.
//
// Run with `dart test -p chrome test/web_cbor_wasm_base_test.dart`.
@TestOn('browser')
library;

import 'package:cratestack_cbor/cratestack_cbor.dart';
import 'package:test/test.dart';
import 'package:web/web.dart' as web;

web.HTMLMetaElement _meta(String content) {
  final meta = web.document.createElement('meta') as web.HTMLMetaElement
    ..name = 'cratestack-cbor-wasm-base'
    ..content = content;
  web.document.head!.appendChild(meta);
  return meta;
}

void main() {
  test('the named folder is the only one tried', () async {
    final meta = _meta('no-such-folder/');
    addTearDown(() => meta.remove());

    await expectLater(
      createCborCodec(),
      throwsA(
        isA<StateError>()
            .having((e) => e.message, 'message', contains('no-such-folder/'))
            // the two default folders would have loaded: they must not be tried
            .having((e) => e.message, 'message', isNot(contains('wasm-pkg/'))),
      ),
    );
    expect(isCborRuntimeInitialized, isFalse);
  });

  test('the module loads from the named folder, with or without its "/"',
      () async {
    // where `dart test -p chrome` serves the package's lib/
    final meta = _meta('packages/cratestack_cbor/src/web/wasm-pkg');
    addTearDown(() => meta.remove());

    final codec = await createCborCodec();

    expect(isCborRuntimeInitialized, isTrue);
    expect(codec.decodeJson(codec.encodeJson('{"a":1}')), '{"a":1}');
  });
}
