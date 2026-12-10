//! cratestack#1454: a procedure returning a model (directly, as a list or
//! `Page` item, or nested in a type) must not write the model's
//! `@server_only` fields into the stub body, as the real server's serde
//! skip never does.

use cratestack_mock_wiremock::{WireMockGeneratorConfig, generate_package};

const PG_DATASOURCE: &str = "datasource db {
  provider = \"postgresql\"
  url = env(\"DATABASE_URL\")
}
";

#[test]
fn procedure_returning_a_model_omits_server_only_fields_at_every_depth() {
    let schema = cratestack_parser::parse_schema(&format!(
        "{PG_DATASOURCE}
model ApiKey {{
  id        String @id
  keyHash   String @server_only
  keyPrefix String
}}

type Holder {{
  key  ApiKey
  keys ApiKey[]
}}

mutation procedure revokeApiKey(): ApiKey
procedure allKeys(): ApiKey[]
procedure pagedKeys(): Page<ApiKey>
procedure holder(): Holder
"
    ))
    .expect("schema should parse");
    let package = generate_package(&schema, &WireMockGeneratorConfig::default())
        .expect("generation should succeed");
    for file in &package.files {
        assert!(
            !file.contents.contains("keyHash"),
            "{} leaks a @server_only field:\n{}",
            file.file_name,
            file.contents
        );
        assert!(file.contents.contains("keyPrefix"), "{}", file.file_name);
    }
}
