//! cratestack#1448: an `Int @db.SmallInt` / `Int @db.Integer` model field
//! reaches the generated Dart client as an `int` (Dart's `int` holds both
//! widths), on the model and on the create and update inputs, in the default
//! and the Riverpod preset, and stays filterable in the typed `where`.

use cratestack_client_dart::{DartGeneratorConfig, DartPreset, generate_package};
use cratestack_parser::parse_schema;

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

fn class(files: &str, name: &str) -> String {
    let start = files
        .find(&format!("class {name} "))
        .unwrap_or_else(|| panic!("no `{name}` in:\n{files}"));
    let rest = &files[start..];
    rest[..rest.find("\n}\n").expect("class closes")].to_owned()
}

#[test]
fn narrow_integers_are_ints_on_the_model_the_inputs_and_the_where() {
    let schema = parse_schema(SCHEMA).expect("fixture parses");
    for preset in [DartPreset::Default, DartPreset::Riverpod] {
        let config = DartGeneratorConfig {
            library_name: "reading_client".to_owned(),
            base_path: "/api".to_owned(),
            template_dir: None,
            preset,
            schema_sha256: "deadbeef".to_owned(),
            ..DartGeneratorConfig::default()
        };
        let package = generate_package(&schema, &config).expect("template renders");
        let files = package
            .files
            .iter()
            .map(|file| file.contents.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        for name in ["Reading", "CreateReadingInput", "UpdateReadingInput"] {
            let body = class(&files, name);
            for field in ["kind", "seq", "big"] {
                let required = format!("int {field}");
                let optional = format!("int? {field}");
                assert!(
                    body.contains(&required) || body.contains(&optional),
                    "{preset:?} {name}: want `int {field}` in {body}"
                );
            }
            assert!(body.contains("int? note"), "{preset:?} {name}: {body}");
        }
        let filter = class(&files, "ReadingWhere");
        for field in ["kind", "seq", "note", "big"] {
            assert!(filter.contains(field), "{preset:?}: {field} in {filter}");
        }
    }
}
