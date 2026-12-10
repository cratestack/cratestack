//! cratestack#997: the real compiler over a REST package with every preset on
//! at once (`--swr --tanstack --rtk --refine`) and streamed lists in the
//! schema. `npm install` runs from the generated manifest and `npm run build`
//! is `tsc`, so the `<name>Stream` methods and functions, the runtime's
//! `stream()` and the scanner types it shares with the RPC template all have
//! to compile together under the package's own strict `tsconfig.json`.
//!
//! Skips (printed) where `node`/`npm` are absent; CI runs it.

use std::fs;
use std::process::Command;

use cratestack_client_typescript::{TypeScriptGeneratorConfig, generate_package};

fn node_toolchain_available() -> bool {
    ["node", "npm"].iter().all(|bin| {
        Command::new(bin)
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success())
    })
}

#[test]
fn rest_streamed_lists_typecheck_in_every_preset() {
    if !node_toolchain_available() {
        eprintln!("skipping: `node`/`npm` not on PATH (CI runs this)");
        return;
    }
    let schema = cratestack_parser::parse_schema_file("tests/fixtures/rest_streamed.cstack")
        .expect("fixture parses");
    let package = generate_package(
        &schema,
        &TypeScriptGeneratorConfig {
            package_name: "rest-cbor-seq-typecheck".to_owned(),
            swr: true,
            tanstack: true,
            rtk: true,
            refine: true,
            ..TypeScriptGeneratorConfig::default()
        },
    )
    .expect("every preset renders together");

    let dir = tempfile::tempdir().expect("tempdir");
    for file in &package.files {
        let path = dir.path().join(&file.file_name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent dir");
        }
        fs::write(&path, &file.contents).expect("write generated file");
    }
    // A consumer reading the stream: the item type must flow through.
    fs::write(
        dir.path().join("src/consumer.ts"),
        "import type { ProceduresApi } from \"./client.js\";\n\
         import type { Item } from \"./models.js\";\n\
         export async function read(api: ProceduresApi): Promise<Item[]> {\n\
         \x20 const out: Item[] = [];\n\
         \x20 for await (const item of api.ticksStream({ count: 1 })) out.push(item);\n\
         \x20 return out;\n}\n",
    )
    .expect("write consumer");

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
