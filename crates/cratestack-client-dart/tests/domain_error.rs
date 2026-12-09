//! An application's own error (a server-side `DomainError`): both exceptions
//! and the subscription exception read it, the body exactly as sent.
//!
//! Structural coverage (source-level). The behavioural proof is
//! `tests/fixtures/domain_error_{rest,rpc}_test.dart`, run by
//! `just verify-dart` against the generated `ci_rest` / `ci_rpc` packages.

use cratestack_client_dart::{
    DartGeneratorConfig, DartPreset, GeneratedDartPackage, generate_package,
};

fn generate(path: &str, preset: DartPreset) -> GeneratedDartPackage {
    let schema = cratestack_parser::parse_schema_file(path)
        .unwrap_or_else(|error| panic!("fixture {path:?} should parse: {error}"));
    generate_package(
        &schema,
        &DartGeneratorConfig {
            library_name: "domain_client".to_owned(),
            preset,
            ..DartGeneratorConfig::default()
        },
    )
    .unwrap_or_else(|error| panic!("{path}: generation should succeed: {error}"))
}

fn runtime(package: &GeneratedDartPackage) -> &str {
    package
        .files
        .iter()
        .find(|file| file.file_name == "lib/src/runtime.dart")
        .expect("a runtime.dart")
        .contents
        .as_str()
}

fn assert_has(label: &str, source: &str, needles: &[&str]) {
    for needle in needles {
        assert!(
            source.contains(needle),
            "{label}: runtime.dart lacks `{needle}`"
        );
    }
}

const COMMON: &[&str] = &[
    "const String cratestackDomainErrorHeader = 'cratestack-domain-error';",
    "class CratestackDomainError {",
    "String toString() => 'CratestackDomainError(status=$status, code=$code)';",
    "CratestackDomainError? _cratestackDomainMember(Object? body) {",
    "final member = body['domainError'];",
];

#[test]
fn rest_reads_the_marked_raw_body_then_the_envelope_member() {
    for preset in [DartPreset::Default, DartPreset::Riverpod] {
        let package = generate("tests/fixtures/tiny_rest.cstack", preset);
        let source = runtime(&package);
        assert_has(&format!("tiny_rest/{preset:?}"), source, COMMON);
        assert_has(
            &format!("tiny_rest/{preset:?}"),
            source,
            &[
                "final List<int>? rawBody;",
                "CratestackDomainError? get domainError {",
                "final code = headers[cratestackDomainErrorHeader];",
                "body: utf8.decode(raw),",
                "return _cratestackDomainMember(body);",
                "domainError=${domain.code})'",
                "rawBody: bytes,",
            ],
        );
    }
}

#[test]
fn rpc_reads_the_member_on_unary_batch_and_stream_errors() {
    for preset in [DartPreset::Default, DartPreset::Riverpod] {
        let package = generate("tests/fixtures/tiny_rpc.cstack", preset);
        let source = runtime(&package);
        assert_has(&format!("tiny_rpc/{preset:?}"), source, COMMON);
        assert_has(
            &format!("tiny_rpc/{preset:?}"),
            source,
            &[
                "CratestackDomainError? get domainError => _cratestackDomainMember(extra);",
                "CratestackDomainError? get domainError => body.domainError;",
            ],
        );
    }
}

#[test]
fn a_subscription_error_carries_the_domain_error() {
    let package = generate(
        "tests/fixtures/subscriptions_rpc.cstack",
        DartPreset::Default,
    );
    let source = runtime(&package);
    assert_has(
        "subscriptions_rpc",
        source,
        &[
            "final CratestackDomainError? domainError;",
            "factory CratestackSubscriptionException.fromBody(",
            "domainError: _cratestackDomainMember(map),",
            "final domainCode = response.headers[cratestackDomainErrorHeader];",
            "CratestackSubscriptionException.fromBody(error);",
        ],
    );
    let sockets = package
        .files
        .iter()
        .find(|file| file.file_name == "lib/src/subscription_sockets.dart")
        .expect("a subscription_sockets.dart");
    assert!(
        sockets
            .contents
            .contains("CratestackSubscriptionException.fromBody(err);")
    );
}
