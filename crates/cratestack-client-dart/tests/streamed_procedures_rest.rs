//! cratestack#998: a list-returning REST procedure gets a streamed sibling in
//! the generated Dart client, which asks for `application/cbor-seq` and
//! decodes item by item. The running proof (incremental delivery, the
//! mid-stream error sentinel) is `fixtures/streamed_procedures_rest_test.dart`
//! under `just verify-dart`; this pins what the generator emits, that the
//! sequence decoder is the RPC runtime's one (no second copy), and that a
//! schema without a list-returning procedure emits none of it.

use cratestack_client_dart::{DartGeneratorConfig, generate_package};

fn runtime_and_apis(fixture: &str) -> (String, String) {
    let schema = cratestack_parser::parse_schema_file(fixture).expect("fixture should parse");
    let package = generate_package(&schema, &DartGeneratorConfig::default())
        .expect("default template should render");
    let file = |name: &str| {
        package
            .files
            .iter()
            .find(|file| file.file_name == name)
            .unwrap_or_else(|| panic!("{name} generated"))
            .contents
            .clone()
    };
    (file("lib/src/runtime.dart"), file("lib/src/apis.dart"))
}

#[test]
fn a_list_procedure_gets_a_streamed_sibling() {
    let (runtime, apis) = runtime_and_apis("tests/fixtures/ci_rest.cstack");
    assert!(apis.contains("Future<List<Post>> searchPosts("), "{apis}");
    assert!(apis.contains("Stream<Post> searchPostsStreamed("), "{apis}");
    assert!(apis.contains(".executeStream("), "{apis}");
    assert!(apis.contains("Stream<Object?> executeStream("), "{apis}");
    // A scalar or a `Page` return has no list to stream.
    assert!(!apis.contains("currentStatusStreamed"), "{apis}");
    assert!(
        runtime.contains("Stream<Object?> executeStream("),
        "{runtime}"
    );
    assert!(runtime.contains("final CborSeqDecoderHandle Function()? cborSeqDecoder;"));
    assert!(runtime.contains("'application/cbor-seq, application/cbor, application/json;q=0.9'"));
    assert!(runtime.contains("tag.$1 == cratestackRpcStreamErrorTag"));
    assert!(runtime.contains("throw CratestackRestException("));
}

#[test]
fn the_sequence_decoder_is_written_once() {
    let (runtime, _) = runtime_and_apis("tests/fixtures/ci_rest.cstack");
    for shared in [
        "abstract interface class CborSeqDecoderHandle",
        "class CborSeqStreamTransformer",
        "class CratestackCborSeqScanner implements CborSeqDecoderHandle",
        "bool _isCborSeqContentType(",
        "const int cratestackRpcStreamErrorTag = 48900;",
    ] {
        assert_eq!(runtime.matches(shared).count(), 1, "{shared}");
    }
}

#[test]
fn a_schema_without_a_list_procedure_emits_none_of_it() {
    let (runtime, apis) = runtime_and_apis("tests/fixtures/procedures_only_rest.cstack");
    assert!(!apis.contains("Streamed("), "{apis}");
    assert!(!apis.contains("executeStream"), "{apis}");
    assert!(!runtime.contains("executeStream"), "{runtime}");
    assert!(!runtime.contains("CborSeqDecoderHandle"), "{runtime}");
    assert!(!runtime.contains("CratestackCborSeqScanner"), "{runtime}");
}
