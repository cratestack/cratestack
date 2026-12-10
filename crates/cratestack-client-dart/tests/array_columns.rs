//! cratestack#1448: a list-valued model field (a Postgres array column)
//! reaches the generated Dart client as a `List`, on the model and on the
//! create and update inputs, in the default and the Riverpod preset. The
//! typed `where` leaves list fields out: `eq`/`in`/`lt` there would
//! compare a whole array.

use cratestack_client_dart::{DartGeneratorConfig, DartPreset, generate_package};
use cratestack_parser::parse_schema;

const SCHEMA: &str = r#"
datasource db {
  provider = "postgresql"
  url = env("DATABASE_URL")
}

model Bag {
  id Int @id
  tags String[]
  refs Uuid[]
  counts Int[]
  bigs BigInt[]
  flags Boolean[]
  ratios Float[]
  stamps DateTime[]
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
fn list_fields_are_lists_on_the_model_and_the_inputs_but_not_in_the_where() {
    let schema = parse_schema(SCHEMA).expect("fixture parses");
    for preset in [DartPreset::Default, DartPreset::Riverpod] {
        let config = DartGeneratorConfig {
            library_name: "bag_client".to_owned(),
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
        for name in ["Bag", "CreateBagInput", "UpdateBagInput"] {
            let body = class(&files, name);
            for (ty, field) in [
                ("List<String>", "tags"),
                ("List<String>", "refs"),
                ("List<int>", "counts"),
                ("List<bool>", "flags"),
                ("List<double>", "ratios"),
            ] {
                let required = format!("{ty} {field}");
                let optional = format!("{ty}? {field}");
                assert!(
                    body.contains(&required) || body.contains(&optional),
                    "{preset:?} {name}: want `{ty} {field}` in {body}"
                );
            }
        }
        let filter = class(&files, "BagWhere");
        assert!(filter.contains("label"), "{preset:?}: {filter}");
        for field in [
            "tags", "refs", "counts", "bigs", "flags", "ratios", "stamps",
        ] {
            assert!(
                !filter.contains(field),
                "{preset:?}: a list field is not in the typed where: {filter}"
            );
        }
    }
}
