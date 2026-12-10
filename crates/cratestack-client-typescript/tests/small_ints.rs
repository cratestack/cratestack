//! cratestack#1448: an `Int @db.SmallInt` / `Int @db.Integer` model field
//! reaches the generated TypeScript client as a plain `number`: on the model,
//! on the create input (required) and on the update input (optional), and it
//! stays filterable in the typed `where`. A 16- or 32-bit integer needs no
//! `bigint`, unlike a `BigInt`.

use cratestack_client_typescript::{TypeScriptGeneratorConfig, generate_package};

const SCHEMA: &str = r#"
datasource db {
  provider = "postgresql"
  url = env("DATABASE_URL")
}

model Reading {
  id Int @id
  kind Int @db.SmallInt
  seq Int @db.Integer
  note Int? @db.SmallInt
  big Int
  label String

  @@allow("read", auth() != null)
  @@allow("create", auth() != null)
  @@allow("update", auth() != null)
}
"#;

fn interface(files: &str, name: &str) -> String {
    let start = files
        .find(&format!("export interface {name} "))
        .unwrap_or_else(|| panic!("no `{name}` in:\n{files}"));
    let rest = &files[start..];
    rest[..rest.find("\n}").expect("interface closes")].to_owned()
}

#[test]
fn narrow_integers_are_numbers_on_the_model_the_inputs_and_the_where() {
    let schema = cratestack_parser::parse_schema(SCHEMA).expect("fixture parses");
    for swr in [false, true] {
        let config = TypeScriptGeneratorConfig {
            package_name: "@example/reading-client".to_owned(),
            base_path: "/api".to_owned(),
            swr,
            schema_sha256: "deadbeef".to_owned(),
            ..Default::default()
        };
        let package = generate_package(&schema, &config).expect("template renders");
        let files = package
            .files
            .iter()
            .map(|file| file.contents.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        for name in ["Reading", "CreateReadingInput", "UpdateReadingInput"] {
            let body = interface(&files, name);
            for field in ["kind", "seq", "big"] {
                let required = format!("{field}: number");
                let optional = format!("{field}?: number");
                assert!(
                    body.contains(&required) || body.contains(&optional),
                    "swr={swr} {name}: want `{field}` as a number in {body}"
                );
                assert!(!body.contains("bigint"), "swr={swr} {name}: {body}");
            }
            assert!(body.contains("note"), "swr={swr} {name}: {body}");
        }
        let filter = interface(&files, "ReadingWhere");
        for field in ["kind", "seq", "note", "big"] {
            assert!(filter.contains(field), "swr={swr}: {field} in {filter}");
        }
    }
}
