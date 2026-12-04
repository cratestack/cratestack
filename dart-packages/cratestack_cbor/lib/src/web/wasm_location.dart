// Where the web backend looks for its vendored wasm-bindgen pair
// (`cratestack_cbor_wasm.js` and `cratestack_cbor_wasm_bg.wasm`).
import 'package:web/web.dart' as web;

/// The `<meta>` a page names the folder of the vendored pair with:
///
/// ```html
/// <meta name="cratestack-cbor-wasm-base" content="v/1a2b3c4/assets/packages/cratestack_cbor/lib/src/web/wasm-pkg/">
/// ```
///
/// The content is resolved against the page's base URL ([Uri.base]), and a
/// missing trailing `/` is added. A page needs it when the files are not
/// where a plain build puts them: a release moved into its own folder (a
/// Flutter `assetBase`, which this package cannot read: it depends on no
/// Flutter library), or a copy hosted elsewhere. When the page names a
/// folder, only that folder is tried, so a wrong value fails with its own
/// URL in the error instead of loading a copy from somewhere else. An empty
/// content counts as no `<meta>`, so a page can carry the tag with an empty
/// value until a release step fills it in.
const wasmBaseMetaName = 'cratestack-cbor-wasm-base';

/// The folders tried when the page names none, relative to [Uri.base], in
/// order. Two serving conventions exist and neither subsumes the other:
///
/// - `packages/cratestack_cbor/...`: the "package: URL" convention that
///   `dart test -p chrome` and `flutter run -d chrome`'s dev server serve
///   directly from the package's `lib/` tree.
/// - `assets/packages/cratestack_cbor/...`: where a release `flutter build
///   web` puts the package assets this package declares in `pubspec.yaml`.
///   It keeps the full declared path, including the `lib/` segment the
///   dev-server URL strips (checked against a real release build).
const _defaultBases = [
  'packages/cratestack_cbor/src/web/wasm-pkg/',
  'assets/packages/cratestack_cbor/lib/src/web/wasm-pkg/',
];

/// The folders to try, in order: the page's [wasmBaseMetaName] alone when
/// it names one, else the two defaults.
List<Uri> wasmBaseCandidates() {
  final named = web.document
      .querySelector('meta[name="$wasmBaseMetaName"]')
      ?.getAttribute('content')
      ?.trim();
  if (named != null && named.isNotEmpty) {
    return [Uri.base.resolve(named.endsWith('/') ? named : '$named/')];
  }
  return [for (final base in _defaultBases) Uri.base.resolve(base)];
}
