//! Compile-fail UI tests for the packed switch. The parser and `cratestack
//! check` know `transport rpc packed`, but nothing serves packed yet, so each
//! macro that would serve or call it refuses a schema that has the switch with
//! one plain sentence (`include/parse.rs`, `Schema::refuse_packed`). The
//! refusal goes when the serving slice lands. Fixture staging follows
//! `ui_mcp.rs`.

use std::fs;
use std::path::{Path, PathBuf};

const FIXTURE_STAGING_DIR: &str = "/tmp/cratestack-macros-ui-packed-switch";

#[test]
fn packed_switch_is_refused_by_every_macro() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let generated_dir = manifest_dir.join("tests/ui/generated");
    fs::create_dir_all(&generated_dir).expect("create tests/ui/generated");

    let staging_dir = Path::new(FIXTURE_STAGING_DIR);
    fs::create_dir_all(staging_dir).expect("create fixture staging dir");

    let t = trybuild::TestCases::new();
    let cases = [
        (
            "packed_refused_on_server.rs",
            "tests/fixtures/packed_switch.cstack",
            "include_server_schema!({staged}, db = None)",
        ),
        (
            "packed_refused_on_client.rs",
            "tests/fixtures/packed_switch.cstack",
            "include_client_schema!({staged})",
        ),
        (
            "packed_refused_on_embedded.rs",
            "tests/fixtures/packed_switch_sqlite.cstack",
            "include_embedded_schema!({staged})",
        ),
    ];
    for (file_name, fixture, call) in cases {
        let staged = stage_fixture(&manifest_dir, staging_dir, fixture);
        let call = call.replace("{staged}", &path_str(&staged));
        let source = format!("cratestack_macros::{call};\n\nfn main() {{}}\n");
        fs::write(generated_dir.join(file_name), source).expect("write generated fixture");
        t.compile_fail(generated_dir.join(file_name));
    }
}

fn path_str(path: &Path) -> String {
    format!(
        "{:?}",
        path.to_str().expect("staging path should be valid UTF-8")
    )
}

fn stage_fixture(manifest_dir: &Path, staging_dir: &Path, relative_schema_path: &str) -> PathBuf {
    let source = manifest_dir.join(relative_schema_path);
    let file_name = source
        .file_name()
        .expect("fixture schema path should have a file name");
    let staged = staging_dir.join(file_name);
    fs::copy(&source, &staged).unwrap_or_else(|error| {
        panic!(
            "copy fixture {} to {}: {error}",
            source.display(),
            staged.display()
        )
    });
    staged
}
