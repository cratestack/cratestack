//! cratestack#1448: a `@identity` or `@generated` column is filled by the
//! database, so no generated `Create<M>Input` or `Update<M>Input` carries
//! it, on the default and the Riverpod preset; the model class still does.

use cratestack_client_dart::{DartGeneratorConfig, DartPreset, generate_package};
use cratestack_parser::parse_schema;

const SCHEMA: &str = r#"
model Job {
  id Int @id @identity
  attempts Int
  retries Int
  total Int @generated("attempts + retries")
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
fn create_and_update_inputs_leave_out_the_database_filled_columns() {
    let schema = parse_schema(SCHEMA).expect("fixture parses");
    for preset in [DartPreset::Default, DartPreset::Riverpod] {
        let config = DartGeneratorConfig {
            library_name: "job_client".to_owned(),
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
        let job = class(&files, "Job");
        assert!(
            job.contains("total") && job.contains(" id"),
            "{preset:?}: {job}"
        );
        for input in ["CreateJobInput", "UpdateJobInput"] {
            let body = class(&files, input);
            assert!(body.contains("attempts"), "{preset:?} {input}: {body}");
            assert!(
                !body.contains("total") && !body.contains(" id"),
                "{preset:?} {input} must not carry a database-filled column: {body}"
            );
        }
    }
}
