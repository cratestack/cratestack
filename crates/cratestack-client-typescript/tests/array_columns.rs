//! cratestack#1448: a list-valued model field (a Postgres array column)
//! reaches the generated TypeScript client as an array: on the model, on
//! the create input (required) and on the update input (optional, a given
//! list replaces the column). The typed `where` leaves list fields out:
//! `eq`/`in`/`lt` there would compare a whole array.

use cratestack_client_typescript::{TypeScriptGeneratorConfig, generate_package};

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

fn interface(files: &str, name: &str) -> String {
    let start = files
        .find(&format!("export interface {name} "))
        .unwrap_or_else(|| panic!("no `{name}` in:\n{files}"));
    let rest = &files[start..];
    rest[..rest.find("\n}").expect("interface closes")].to_owned()
}

#[test]
fn list_fields_are_arrays_on_the_model_and_the_inputs_but_not_in_the_where() {
    let schema = cratestack_parser::parse_schema(SCHEMA).expect("fixture parses");
    for swr in [false, true] {
        let config = TypeScriptGeneratorConfig {
            package_name: "@example/bag-client".to_owned(),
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
        for name in ["Bag", "CreateBagInput", "UpdateBagInput"] {
            let body = interface(&files, name);
            for (field, ty) in [
                ("tags", "string[]"),
                ("refs", "string[]"),
                ("counts", "number[]"),
                ("bigs", "bigint[]"),
                ("flags", "boolean[]"),
                ("ratios", "number[]"),
            ] {
                let required = format!("{field}: {ty}");
                let optional = format!("{field}?: {ty}");
                assert!(
                    body.contains(&required) || body.contains(&optional),
                    "swr={swr} {name}: want `{field}` as `{ty}` in {body}"
                );
            }
        }
        let filter = interface(&files, "BagWhere");
        assert!(filter.contains("label"), "swr={swr}: {filter}");
        for field in [
            "tags", "refs", "counts", "bigs", "flags", "ratios", "stamps",
        ] {
            assert!(
                !filter.contains(field),
                "swr={swr}: a list field is not in the typed where: {filter}"
            );
        }
    }
}
