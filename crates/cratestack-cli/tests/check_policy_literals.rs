//! cratestack#1392: `cratestack check` refuses every policy string literal the
//! macros refuse, with the macros' message, instead of printing `schema OK`.
//! These run the real binary.

use std::process::{Command, Output};

const HEAD: &str = "datasource db {\n  provider = \"postgresql\"\n  url = env(\"DATABASE_URL\")\n}\n\
                    auth User {\n  id Int\n}\n";

fn schema_with(model_attribute: &str, procedure_attribute: &str) -> tempfile::TempDir {
    let source = format!(
        "{HEAD}model Post {{\n  id Int @id\n  label String\n  published Boolean\n  \
         {model_attribute}\n}}\n\
         procedure ping(): Int\n{procedure_attribute}\n"
    );
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("s.cstack"), source).unwrap();
    dir
}

fn check(dir: &tempfile::TempDir, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cratestack"))
        .env("RUST_BACKTRACE", "0")
        .arg("check")
        .arg("--schema")
        .arg(dir.path().join("s.cstack"))
        .args(extra)
        .output()
        .expect("the cratestack binary runs")
}

const ACCEPTED: &str = r#"@@allow("read", label == "a, b" || published)"#;
const REFUSED: &str = r#"@@allow("read", label == "a && b")"#;

#[test]
fn a_refused_literal_fails_human_check() {
    let out = check(&schema_with(REFUSED, ""), &[]);
    assert!(!out.status.success());
    assert!(!String::from_utf8_lossy(&out.stdout).contains("schema OK"));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("is ambiguous"), "got: {stderr}");
    assert!(stderr.contains("`&&`"), "got: {stderr}");
}

#[test]
fn a_refused_literal_fails_json_check() {
    let out = check(&schema_with(REFUSED, ""), &["--format", "json"]);
    assert_eq!(out.status.code(), Some(1));
    let payload: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(payload["ok"], false);
    let message = payload["diagnostics"][0]["message"].as_str().unwrap();
    assert!(message.contains("label == \"a && b\""), "got: {message}");
    assert!(message.contains("`&&`"), "got: {message}");
    assert_eq!(payload["diagnostics"][0]["line"], 12);
}

#[test]
fn an_unclosed_literal_and_a_procedure_rule_are_refused() {
    let unclosed = check(&schema_with(r#"@@deny("read", label == "x)"#, ""), &[]);
    assert!(!unclosed.status.success());
    let procedure = check(
        &schema_with(ACCEPTED, r#"@allow(auth().role == "a(b")"#),
        &["--format", "json"],
    );
    assert_eq!(procedure.status.code(), Some(1));
    let payload: serde_json::Value = serde_json::from_slice(&procedure.stdout).unwrap();
    let message = payload["diagnostics"][0]["message"].as_str().unwrap();
    assert!(message.contains("`(`"), "got: {message}");
}

#[test]
fn an_accepted_literal_passes_both_formats() {
    let dir = schema_with(ACCEPTED, "");
    let human = check(&dir, &[]);
    assert!(human.status.success(), "{human:?}");
    assert!(String::from_utf8_lossy(&human.stdout).contains("schema OK"));
    let json = check(&dir, &["--format", "json"]);
    assert!(json.status.success());
    let payload: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(payload["ok"], true);
}
