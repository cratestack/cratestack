//! cratestack#1448: a `@identity` or `@generated` column is filled by the
//! database, so no generated `Create<M>Input` or `Update<M>Input` carries
//! it, on the plain and the SWR client; the model interface still does.

use cratestack_client_typescript::{TypeScriptGeneratorConfig, generate_package};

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

fn interface(files: &str, name: &str) -> String {
    let start = files
        .find(&format!("export interface {name} "))
        .unwrap_or_else(|| panic!("no `{name}` in:\n{files}"));
    let rest = &files[start..];
    rest[..rest.find("\n}").expect("interface closes")].to_owned()
}

#[test]
fn create_and_update_inputs_leave_out_the_database_filled_columns() {
    let schema = cratestack_parser::parse_schema(SCHEMA).expect("fixture parses");
    for swr in [false, true] {
        let config = TypeScriptGeneratorConfig {
            package_name: "@example/job-client".to_owned(),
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
        let job = interface(&files, "Job");
        assert!(
            job.contains("total") && job.contains("id"),
            "swr={swr}: {job}"
        );
        for input in ["CreateJobInput", "UpdateJobInput"] {
            let body = interface(&files, input);
            assert!(body.contains("attempts"), "swr={swr} {input}: {body}");
            assert!(
                !body.contains("total") && !body.contains("id"),
                "swr={swr} {input} must not carry a database-filled column: {body}"
            );
        }
    }
}
