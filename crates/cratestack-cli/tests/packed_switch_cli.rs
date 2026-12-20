//! The packed switch through the real binary. `check` knows it and names every
//! operation that has not answered in one run; the tools that read a schema
//! (`contract shape`, `print-ir`) go on working; the generators of clients and
//! mocks refuse it, as the macros do, with one sentence, because nothing serves
//! packed yet.

use std::process::{Command, Output};

fn schema(head: &str, answers: bool) -> (tempfile::TempDir, String) {
    let (a, b) = if answers {
        ("  @no_share\n", "  @share\n")
    } else {
        ("", "")
    };
    let source = format!(
        "{head}\ntype Row {{\n  id Int\n}}\n\n\
         procedure rows(): Row[]\n  @allow(true)\n{a}\n\
         procedure more(): Page<Row>\n  @allow(true)\n{b}"
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.cstack");
    std::fs::write(&path, source).unwrap();
    let path = path.to_string_lossy().into_owned();
    (dir, path)
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cratestack"))
        .env("RUST_BACKTRACE", "0")
        .args(args)
        .output()
        .expect("the cratestack binary runs")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn check_names_every_operation_that_has_not_answered_in_one_run_human_and_json() {
    let (_d, path) = schema("transport rpc packed", false);
    let human = run(&["check", "--schema", &path]);
    assert_eq!(human.status.code(), Some(1));
    let err = text(&human.stderr);
    assert!(err.contains("`rows`") && err.contains("`more`"), "{err}");
    let json = run(&["check", "--schema", &path, "--format", "json"]);
    assert_eq!(json.status.code(), Some(1));
    let payload: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(payload["ok"], false);
    let diagnostics = payload["diagnostics"].as_array().unwrap();
    assert!(diagnostics.len() >= 2, "{payload}");
    let all = payload.to_string();
    assert!(all.contains("`rows`") && all.contains("`more`"), "{all}");
}

#[test]
fn answered_or_not_switched_check_is_ok() {
    let (_a, answered) = schema("transport rpc packed", true);
    assert!(run(&["check", "--schema", &answered]).status.success());
    let (_b, plain) = schema("transport rpc", false);
    assert!(run(&["check", "--schema", &plain]).status.success());
}

#[test]
fn the_tools_that_only_read_a_schema_go_on_working() {
    let (_d, path) = schema("transport rpc packed", true);
    for args in [
        vec!["contract", "shape", "--schema", &path],
        vec!["print-ir", "--schema", &path],
        vec!["contract", "digest", "--schema", &path],
    ] {
        let out = run(&args);
        assert!(out.status.success(), "{args:?}: {}", text(&out.stderr));
    }
}

#[test]
fn every_generator_refuses_it_with_one_sentence_and_works_without_the_switch() {
    let (_d, path) = schema("transport rpc packed", true);
    let (_p, plain) = schema("transport rpc", true);
    let out_dir = tempfile::tempdir().unwrap();
    let out = out_dir.path().join("out");
    let out = out.to_string_lossy().into_owned();
    for generator in ["generate-typescript", "generate-dart", "generate-wiremock"] {
        let refused = run(&[generator, "--schema", &path, "--out", &out]);
        assert!(!refused.status.success(), "{generator}");
        assert!(
            text(&refused.stderr).contains("packed is not served by this version yet"),
            "{generator}: {}",
            text(&refused.stderr)
        );
        let ok = run(&[generator, "--schema", &plain, "--out", &out]);
        assert!(ok.status.success(), "{generator}: {}", text(&ok.stderr));
    }
}
