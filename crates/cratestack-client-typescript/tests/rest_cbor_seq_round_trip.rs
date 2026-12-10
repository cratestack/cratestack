//! Real, Node-driven proof of the generated REST client's streamed lists
//! (cratestack#997): against a real HTTP server and the published
//! `@cratestack/cbor`, `<procedure>Stream` yields the first item before the
//! server has sent the last, survives chunk boundaries inside an item, throws
//! typed errors for an in-band error item, a refusal, a truncated body and
//! garbage, replays a buffered answer, and stops cleanly. The `--swr` layout
//! runs the same script over its own copy of the runtime.
//!
//! Skips (printed) when `node`/`npm` aren't on `PATH`; CI runs it.

use std::process::Command;

use cratestack_client_typescript::{TypeScriptGeneratorConfig, generate_package};

mod support;
use support::{command_report, node_toolchain_available, tsx_command};

const FIXTURE: &str = "tests/fixtures/rest_streamed.cstack";
const JS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/js/rest_cbor_seq");

#[test]
fn streamed_lists_round_trip_against_a_real_server() {
    run("streamed_lists_round_trip_against_a_real_server", false);
}

#[test]
fn the_swr_layout_streams_too() {
    run("the_swr_layout_streams_too", true);
}

fn run(test_name: &str, swr: bool) {
    if !node_toolchain_available() {
        eprintln!(
            "skipping {test_name}: `node`/`npm` not on PATH (expected only where Node is absent, \
             e.g. a local Rust-only checkout; CI runs this)"
        );
        return;
    }
    let schema = cratestack_parser::parse_schema_file(FIXTURE)
        .unwrap_or_else(|error| panic!("fixture {FIXTURE:?} should parse: {error}"));
    let package = generate_package(
        &schema,
        &TypeScriptGeneratorConfig {
            package_name: "rest-cbor-seq-check".to_owned(),
            swr,
            ..TypeScriptGeneratorConfig::default()
        },
    )
    .unwrap_or_else(|error| panic!("default template should render: {error}"));

    let dir = tempfile::tempdir().expect("tempdir");
    for file in &package.files {
        let path = dir.path().join(&file.file_name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create parent dir");
        }
        std::fs::write(&path, &file.contents).expect("write generated file");
    }
    std::fs::copy(
        format!("{JS_DIR}/round-trip.mts"),
        dir.path().join("round-trip.mts"),
    )
    .expect("copy round-trip.mts into the generated package");

    // `@cratestack/cbor` is an optional peer of a REST package: add the floor
    // the generated manifest declares, as a client that streams must.
    for args in [
        vec!["install", "--no-audit", "--no-fund"],
        vec![
            "install",
            "--no-audit",
            "--no-fund",
            "--no-save",
            "--save-prod",
            "@cratestack/cbor@^0.8.15",
        ],
    ] {
        let mut install = Command::new("npm");
        install.args(&args).current_dir(dir.path());
        let installed = install.output().expect("run npm install");
        assert!(
            installed.status.success(),
            "npm {args:?} failed (this installs the REAL @cratestack/cbor, not a stub):\n{}",
            command_report(&install, &installed)
        );
    }

    let mut tsx = tsx_command(dir.path(), "round-trip.mts");
    if swr {
        tsx.env("LAYOUT", "swr");
    }
    let output = tsx.output().expect("run tsx");
    assert!(
        output.status.success(),
        "round-trip.mts failed against the generated REST client:\n{}",
        command_report(&tsx, &output)
    );
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("REST_CBOR_SEQ_OK"),
        "round-trip.mts did not print its success marker:\n{}",
        command_report(&tsx, &output)
    );
}
