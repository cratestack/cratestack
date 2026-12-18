//! `transport rpc cbor_only` (cratestack#1380): the generated package never
//! opens a subscription over SSE, and `"auto"` is `"cbor-seq"`. A package for
//! the same schema without the option is what it was.

use cratestack_client_typescript::{TypeScriptGeneratorConfig, generate_package};

const BODY: &str = "\n\nmodel Note {\n  id Int @id\n  body String\n\n  @@allow(\"read\", true)\n  @@emit(created)\n  @@subscribe\n}\n";

fn subscriptions_ts(transport: &str) -> String {
    let schema = cratestack_parser::parse_schema(&format!("{transport}{BODY}")).expect("parses");
    generate_package(&schema, &TypeScriptGeneratorConfig::default())
        .expect("renders")
        .files
        .into_iter()
        .find(|file| file.file_name == "src/subscriptions.ts")
        .expect("a schema with a subscription gets src/subscriptions.ts")
        .contents
}

#[test]
fn a_cbor_only_package_pins_every_subscription_to_cbor_seq() {
    let source = subscriptions_ts("transport rpc cbor_only");
    assert!(
        source.contains("`transport rpc cbor_only`"),
        "the pin is documented in the file"
    );
    assert!(
        source.contains(
            "if (transport === \"sse\" || transport === \"websocket\" || transport === \"webtransport\")"
        ),
        "a pinned SSE or socket is refused"
    );
    assert!(
        source.contains("return yield* openCborSeq(host, target, headers, options.signal);\n}\n"),
        "`auto` is cbor-seq, and nothing after it can fall back"
    );
    assert!(
        !source.contains("yield* openSse("),
        "no path of `open` reaches SSE:\n{source}"
    );
    assert!(!source.contains("yield* openSocketSubscription("));
}

#[test]
fn the_same_schema_without_the_option_keeps_its_fallback_chain() {
    let source = subscriptions_ts("transport rpc");
    assert!(source.contains("yield* openSse(host, target, headers, options.signal);"));
    assert!(!source.contains("cbor_only"));
}

/// The package's own `tsc`, strict, over the pinned `open`.
#[test]
fn a_cbor_only_package_typechecks() {
    use std::process::Command;
    if !["node", "npm"].iter().all(|bin| {
        Command::new(bin)
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success())
    }) {
        eprintln!("skipping: `node`/`npm` not on PATH (CI runs this)");
        return;
    }
    let schema =
        cratestack_parser::parse_schema(&format!("transport rpc cbor_only{BODY}")).expect("parses");
    let package = generate_package(
        &schema,
        &TypeScriptGeneratorConfig {
            package_name: "cbor-only-typecheck".to_owned(),
            ..TypeScriptGeneratorConfig::default()
        },
    )
    .expect("renders");
    let dir = tempfile::tempdir().expect("tempdir");
    for file in &package.files {
        let path = dir.path().join(&file.file_name);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("create dir");
        std::fs::write(&path, &file.contents).expect("write");
    }
    for args in [
        vec!["install", "--no-audit", "--no-fund"],
        vec!["run", "build"],
    ] {
        let output = Command::new("npm")
            .args(&args)
            .current_dir(dir.path())
            .output()
            .expect("run npm");
        assert!(
            output.status.success(),
            "npm {args:?} failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
