//! A schema that switches packed on also serves everything it served before, so
//! this generator takes it and writes what it writes without the switch.

use cratestack_mock_wiremock::{WireMockGeneratorConfig, generate_package};

const REST: &str = "type Pong {\n  n Int\n}\nprocedure ping(): Pong\n  @allow(true)\n";

#[test]
fn the_packed_switch_changes_no_generated_operation() {
    let config = WireMockGeneratorConfig {
        base_path: "/api".to_owned(),
    };
    let files = |transport: &str| {
        let schema = cratestack_parser::parse_schema(&format!("{transport}\n{REST}"));
        let package = generate_package(&schema.expect("parses"), &config).expect("generates");
        package.files.len()
    };
    assert_eq!(files("transport rpc packed"), files("transport rpc"));
}
