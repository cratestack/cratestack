//! Real, Node-driven proof of the generated RPC client's `batchSeq()`
//! (cratestack#1000): one CBOR item per `RpcRequest` up under
//! `application/cbor-seq`, answers read as they arrive, an in-band error
//! after the frames before it, a refusal, a truncated answer, and the
//! buffered `batch()` unchanged. Runs against a real HTTP server and the
//! published `@cratestack/cbor`. The `--swr` layout runs the same script over
//! its own copy of the runtime.
//!
//! Skips (printed) when `node`/`npm` aren't on `PATH`; CI runs it.

use std::process::Command;

use cratestack_client_typescript::{TypeScriptGeneratorConfig, generate_package};

mod support;
use support::{command_report, node_toolchain_available, tsx_command};

const FIXTURE: &str = "tests/fixtures/ci_rpc.cstack";
const JS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/js/rpc_batch_seq");

#[test]
fn a_cbor_seq_batch_round_trips_against_a_real_server() {
    run("a_cbor_seq_batch_round_trips_against_a_real_server", false);
}

#[test]
fn the_swr_layout_sends_a_cbor_seq_batch_too() {
    run("the_swr_layout_sends_a_cbor_seq_batch_too", true);
}

fn run(test_name: &str, swr: bool) {
    if !node_toolchain_available() {
        eprintln!("skipping {test_name}: `node`/`npm` not on `PATH`; CI runs this");
        return;
    }
    let schema = cratestack_parser::parse_schema_file(FIXTURE)
        .unwrap_or_else(|error| panic!("fixture {FIXTURE:?} should parse: {error}"));
    let package = generate_package(
        &schema,
        &TypeScriptGeneratorConfig {
            package_name: "rpc-batch-seq-check".to_owned(),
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

    let mut install = Command::new("npm");
    install
        .args(["install", "--no-audit", "--no-fund"])
        .current_dir(dir.path());
    let installed = install.output().expect("run npm install");
    assert!(
        installed.status.success(),
        "npm install failed (this installs the REAL @cratestack/cbor, not a stub):\n{}",
        command_report(&install, &installed)
    );

    let mut tsx = tsx_command(dir.path(), "round-trip.mts");
    if swr {
        tsx.env("LAYOUT", "swr");
    }
    let output = tsx.output().expect("run tsx");
    assert!(
        output.status.success(),
        "round-trip.mts failed against the generated RPC client:\n{}",
        command_report(&tsx, &output)
    );
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("RPC_BATCH_SEQ_OK"),
        "round-trip.mts did not print its success marker:\n{}",
        command_report(&tsx, &output)
    );
}
