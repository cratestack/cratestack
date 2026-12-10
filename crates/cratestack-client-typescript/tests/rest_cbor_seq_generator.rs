//! cratestack#997: a list-returning procedure on a REST schema gets a
//! `<name>Stream` sibling, in every preset that has a natural place for one:
//! the plain client (and so TanStack, RTK and refine, which add no streaming
//! API of their own) and the `--swr` layout's plain functions. The behaviour
//! itself is `tests/rest_cbor_seq_round_trip.rs`; the types are checked by
//! `tests/rest_cbor_seq_typecheck.rs`.

use cratestack_client_typescript::{
    GeneratedTypeScriptPackage, TypeScriptGeneratorConfig, generate_package,
};

fn generate(config: TypeScriptGeneratorConfig) -> GeneratedTypeScriptPackage {
    let schema = cratestack_parser::parse_schema_file("tests/fixtures/rest_streamed.cstack")
        .expect("fixture parses");
    generate_package(&schema, &config).expect("renders")
}

fn file<'a>(package: &'a GeneratedTypeScriptPackage, name: &str) -> &'a str {
    &package
        .files
        .iter()
        .find(|file| file.file_name == name)
        .unwrap_or_else(|| panic!("{name} is generated"))
        .contents
}

fn has(package: &GeneratedTypeScriptPackage, name: &str) -> bool {
    package.files.iter().any(|file| file.file_name == name)
}

fn presets() -> Vec<(&'static str, TypeScriptGeneratorConfig)> {
    let base = TypeScriptGeneratorConfig::default;
    vec![
        ("plain", base()),
        (
            "swr",
            TypeScriptGeneratorConfig {
                swr: true,
                ..base()
            },
        ),
        (
            "tanstack",
            TypeScriptGeneratorConfig {
                tanstack: true,
                ..base()
            },
        ),
        (
            "rtk",
            TypeScriptGeneratorConfig {
                rtk: true,
                ..base()
            },
        ),
        (
            "refine",
            TypeScriptGeneratorConfig {
                refine: true,
                ..base()
            },
        ),
    ]
}

#[test]
fn every_preset_gets_a_stream_method_on_the_client_for_list_procedures_only() {
    for (label, config) in presets() {
        let package = generate(config);
        let client = file(&package, "src/client.ts");
        for name in ["ticksStream", "listItemsStream", "blobsStream"] {
            assert!(
                client.contains(&format!("async *{name}(args: ")),
                "{label}: client lacks `{name}`:\n{client}"
            );
        }
        assert!(
            !client.contains("oneStream"),
            "{label}: a single-value procedure has no stream sibling"
        );
        assert!(
            client.contains("AsyncIterable<Item>")
                && client.contains("this.runtime.stream<unknown>(\"POST\", "),
            "{label}: the stream method reads through the runtime"
        );
        // The buffered call is still there, unchanged.
        assert!(client.contains(
            "ticks(args: TicksArgs, options: CratestackRequestConfig = {}): Promise<Item[]>"
        ));
        // Items are revived one by one.
        assert!(
            client.contains("reviveWireFields(item, 'Item') as Item"),
            "{label}"
        );
        assert!(
            client.contains("reviveWireScalar(item, \"bytes\") as Uint8Array"),
            "{label}"
        );
    }
}

#[test]
fn every_rest_package_carries_the_runtime_stream_and_the_scanner_it_reuses() {
    for (label, config) in presets() {
        let package = generate(config);
        for name in [
            "src/stream.ts",
            "src/cbor-seq.ts",
            "src/cbor-item.ts",
            "src/cbor-argument.ts",
        ] {
            assert!(has(&package, name), "{label}: {name} is generated");
        }
        let runtime = file(&package, "src/runtime.ts");
        for needle in [
            "async *stream<T = unknown>(",
            "headers.set(\"Accept\", CBOR_SEQ_CONTENT_TYPE);",
            "export class CratestackRestStreamError extends Error {",
            "readCborSeqFrames<T>(response.body, decoder)",
        ] {
            assert!(
                runtime.contains(needle),
                "{label}: runtime lacks `{needle}`"
            );
        }
        let stream = file(&package, "src/stream.ts");
        assert!(
            stream.contains("new CborSeqBoundaryScanner()"),
            "{label}: reuses the scanner"
        );
        assert!(
            stream.contains("scanner.pendingLength > 0"),
            "{label}: a truncated body is an error"
        );
        // The scanner serves a REST package without the RPC runtime types.
        let seq = file(&package, "src/cbor-seq.ts");
        assert!(
            !seq.contains("./runtime.js") && !seq.contains("./links.js"),
            "{label}"
        );
    }
}

#[test]
fn the_swr_layout_gets_plain_stream_functions_and_no_hook() {
    let package = generate(TypeScriptGeneratorConfig {
        swr: true,
        ..TypeScriptGeneratorConfig::default()
    });
    for name in [
        "src/swr/stream.ts",
        "src/swr/cbor-seq.ts",
        "src/swr/cbor-item.ts",
        "src/swr/cbor-argument.ts",
    ] {
        assert!(has(&package, name), "{name} is generated");
    }
    let procedures = file(&package, "src/swr/procedures.ts");
    assert!(procedures.contains("export async function* ticksStream("));
    assert!(procedures.contains("runtime.stream<unknown>(\"POST\", "));
    assert!(!procedures.contains("oneStream"));
    let hooks = file(&package, "src/swr/procedures.hooks.ts");
    assert!(
        !hooks.contains("Stream"),
        "a cache entry holds one value, not a sequence"
    );
}

#[test]
fn presets_without_a_streaming_api_say_so() {
    for (label, config, name) in [
        (
            "tanstack",
            TypeScriptGeneratorConfig {
                tanstack: true,
                ..TypeScriptGeneratorConfig::default()
            },
            "src/react-query.ts",
        ),
        (
            "rtk",
            TypeScriptGeneratorConfig {
                rtk: true,
                ..TypeScriptGeneratorConfig::default()
            },
            "src/rtk-api.ts",
        ),
        (
            "refine",
            TypeScriptGeneratorConfig {
                refine: true,
                ..TypeScriptGeneratorConfig::default()
            },
            "src/refine.ts",
        ),
    ] {
        let package = generate(config);
        let source = file(&package, name);
        assert!(
            source.contains("`<name>Stream` method on the client's"),
            "{label}: {name} should point at the client's stream method"
        );
        assert!(
            !source.contains("ticksStream"),
            "{label}: no hook or endpoint is generated"
        );
    }
}

#[test]
fn an_rpc_package_is_unchanged() {
    let schema = cratestack_parser::parse_schema(
        "transport rpc\n\ntype Item {\n  id Int\n}\n\nprocedure ticks(count: Int): Item[]\n  @allow(true)\n  @stream\n",
    )
    .expect("parses");
    let package =
        generate_package(&schema, &TypeScriptGeneratorConfig::default()).expect("renders");
    assert!(!has(&package, "src/stream.ts"));
    assert!(!file(&package, "src/client.ts").contains("ticksStream"));
}

#[test]
fn a_rest_schema_without_a_list_procedure_renders_none_of_it() {
    let schema = cratestack_parser::parse_schema_file("tests/fixtures/tiny_rest.cstack")
        .expect("fixture parses");
    for swr in [false, true] {
        let package = generate_package(
            &schema,
            &TypeScriptGeneratorConfig {
                swr,
                ..TypeScriptGeneratorConfig::default()
            },
        )
        .expect("renders");
        for generated in &package.files {
            assert!(
                !generated.file_name.ends_with("stream.ts"),
                "{}",
                generated.file_name
            );
            assert!(
                !generated.file_name.ends_with("cbor-seq.ts"),
                "{}",
                generated.file_name
            );
            assert!(
                !generated.contents.contains("CratestackRestStreamError"),
                "{}",
                generated.file_name
            );
            assert!(
                !generated.contents.contains("Stream("),
                "{}",
                generated.file_name
            );
        }
    }
}
