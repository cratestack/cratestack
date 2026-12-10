//! Real, Node-driven proof of the generated REST runtime's `codec` option
//! (cratestack#996): against a real HTTP server and the actually-published
//! `@cratestack/cbor`, `codec: "cbor"` round-trips a model with a `Bytes`
//! field, decodes a CBOR error body, honours a custom codec object, and the
//! default runtime still speaks JSON. A second script proves that the option
//! fails clearly (and retries) when the optional peer is not installed.
//!
//! Skips (printed) when `node`/`npm` aren't on `PATH`; CI runs it.

use std::process::Command;

use cratestack_client_typescript::{TypeScriptGeneratorConfig, generate_package};

mod support;
use support::{command_report, node_toolchain_available, tsx_command};

const FIXTURE: &str = "tests/fixtures/rest_cbor.cstack";
const JS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/js/rest_cbor");

#[test]
fn rest_cbor_round_trips_against_a_real_server_and_default_stays_json() {
    run(
        "rest_cbor_round_trips_against_a_real_server_and_default_stays_json",
        "round-trip.mts",
        "REST_CBOR_ROUND_TRIP_OK",
        false,
        false,
    );
}

#[test]
fn the_swr_layout_speaks_cbor_too() {
    run(
        "the_swr_layout_speaks_cbor_too",
        "round-trip.mts",
        "REST_CBOR_ROUND_TRIP_OK",
        true,
        false,
    );
}

#[test]
fn cbor_codec_without_the_optional_peer_fails_clearly() {
    run(
        "cbor_codec_without_the_optional_peer_fails_clearly",
        "absent.mts",
        "REST_CBOR_ABSENT_OK",
        false,
        true,
    );
}

/// `swr` generates the `--swr` layout and runs its own `src/swr/runtime.ts`;
/// `without_cbor` leaves the optional peer uninstalled.
fn run(test_name: &str, script: &str, marker: &str, swr: bool, without_cbor: bool) {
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
            package_name: "rest-cbor-check".to_owned(),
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
    std::fs::copy(format!("{JS_DIR}/{script}"), dir.path().join(script))
        .unwrap_or_else(|error| panic!("copy {script} into the generated package: {error}"));

    // `@cratestack/cbor` is an OPTIONAL peer of a REST package, so a plain
    // install leaves it out (what `cbor_codec_without_the_optional_peer_...`
    // wants); the others add the floor the generated manifest declares.
    let mut installs = vec![vec!["install", "--no-audit", "--no-fund"]];
    if !without_cbor {
        installs.push(vec![
            "install",
            "--no-audit",
            "--no-fund",
            "--no-save",
            "--save-prod",
            "@cratestack/cbor@^0.8.15",
        ]);
    }
    for args in installs {
        let mut install = Command::new("npm");
        install.args(&args).current_dir(dir.path());
        let installed = install.output().expect("run npm install");
        assert!(
            installed.status.success(),
            "npm {args:?} failed (this installs the REAL @cratestack/cbor, not a stub):\n{}",
            command_report(&install, &installed)
        );
    }

    let mut tsx = tsx_command(dir.path(), script);
    if swr {
        tsx.env("RUNTIME", "./src/swr/runtime.js");
    }
    let output = tsx.output().expect("run tsx");
    assert!(
        output.status.success(),
        "{script} failed against the generated REST client:\n{}",
        command_report(&tsx, &output)
    );
    assert!(
        String::from_utf8_lossy(&output.stdout).contains(marker),
        "{script} did not print its success marker {marker}:\n{}",
        command_report(&tsx, &output)
    );
}
