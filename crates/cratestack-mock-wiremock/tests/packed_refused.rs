//! Nothing serves packed yet, so the public `generate_package` refuses a schema
//! that switches it on, with one sentence, whoever calls it (the CLI, a build
//! script, a test). `Schema::refuse_packed`.

use cratestack_mock_wiremock::{WireMockGeneratorConfig, generate_package};

#[test]
fn a_schema_with_the_packed_switch_is_refused_by_the_library_itself() {
    let schema = cratestack_parser::parse_schema("transport rpc packed\n").expect("parses");
    assert!(schema.packed);
    let error = generate_package(
        &schema,
        &WireMockGeneratorConfig {
            base_path: "/api".to_owned(),
        },
    )
    .expect_err("refused");
    assert!(
        error
            .to_string()
            .contains("packed is not served by this version yet"),
        "{error}"
    );
}

#[test]
fn the_same_schema_without_the_switch_still_generates() {
    let schema = cratestack_parser::parse_schema("transport rpc\n").expect("parses");
    generate_package(
        &schema,
        &WireMockGeneratorConfig {
            base_path: "/api".to_owned(),
        },
    )
    .expect("generates");
}
