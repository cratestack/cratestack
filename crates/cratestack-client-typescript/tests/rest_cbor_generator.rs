//! cratestack#996: the generated REST runtime takes a `codec` option shaped
//! like the RPC runtime's, in every preset the generator emits. JSON stays
//! the default and `@cratestack/cbor` stays an optional peer loaded by a
//! dynamic `import()`. The behaviour itself is `tests/rest_cbor_round_trip.rs`.

use cratestack_client_typescript::{
    GeneratedTypeScriptPackage, TypeScriptGeneratorConfig, generate_package,
};

fn generate(config: TypeScriptGeneratorConfig) -> GeneratedTypeScriptPackage {
    let schema = cratestack_parser::parse_schema_file("tests/fixtures/tiny_rest.cstack")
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

fn assert_codec_seam(label: &str, runtime: &str) {
    for needle in [
        "export interface CratestackRestCodec {",
        "export const jsonRestCodec: CratestackRestCodec = {",
        "export async function createCborRestCodec(): Promise<CratestackRestCodec> {",
        "codec?: CratestackRestCodec | \"json\" | \"cbor\";",
        "headers.set(\"Accept\", codec.contentType);",
        "headers.set(\"Content-Type\", codec.contentType);",
        "body = codec.encode(options.body);",
        "codec.decode(bytes)",
        "const codec = options.codec ?? \"json\";",
    ] {
        assert!(
            runtime.contains(needle),
            "{label}: runtime lacks `{needle}`:\n{runtime}"
        );
    }
    assert!(
        !runtime.contains("body = JSON.stringify(encodeBinaryAsJson(options.body));"),
        "{label}: the request body must go through the codec, not a hardcoded JSON.stringify"
    );
    assert!(
        !runtime.contains("from \"@cratestack/cbor\""),
        "{label}: the runtime must not import @cratestack/cbor statically (JSON is the default)"
    );
    assert!(
        runtime.contains("import(\"@cratestack/cbor\")"),
        "{label}: the CBOR codec is loaded by a dynamic import"
    );
}

#[test]
fn every_rest_preset_emits_the_codec_seam_with_json_default() {
    for (label, config) in presets() {
        let package = generate(config);
        assert_codec_seam(label, file(&package, "src/runtime.ts"));
        if label == "swr" {
            assert_codec_seam("swr layout", file(&package, "src/swr/runtime.ts"));
        }
    }
}

#[test]
fn rest_packages_keep_cbor_an_optional_peer_in_every_preset() {
    for (label, config) in presets() {
        let package = generate(config);
        let manifest: serde_json::Value =
            serde_json::from_str(file(&package, "package.json")).expect("package.json parses");
        assert!(
            manifest["dependencies"].get("@cratestack/cbor").is_none(),
            "{label}: JSON is the default, so @cratestack/cbor is not a dependency"
        );
        assert!(
            manifest["peerDependencies"]
                .get("@cratestack/cbor")
                .is_some(),
            "{label}: the floor is declared as a peer, for `codec: \"cbor\"`"
        );
        assert_eq!(
            manifest["peerDependenciesMeta"]["@cratestack/cbor"]["optional"],
            serde_json::Value::Bool(true),
            "{label}: and it is optional"
        );
    }
}

#[test]
fn no_rest_layer_hardcodes_a_json_wire_around_the_runtime() {
    // The swr / TanStack / RTK / refine layers all call through the runtime,
    // so the codec the runtime holds is the codec they use.
    for (label, config) in presets() {
        for generated in generate(config).files {
            // The runtime is the seam; `compact.ts` is JSON-only by design
            // and inert under a CBOR codec; `models.ts` is the shared types.
            let name = generated.file_name.as_str();
            if name.ends_with("runtime.ts")
                || name.ends_with("compact.ts")
                || name.ends_with("models.ts")
            {
                continue;
            }
            for banned in ["\"Accept\"", "application/json", "JSON.parse("] {
                assert!(
                    !generated.contents.contains(banned),
                    "{label}: {} hardcodes `{banned}` outside the runtime's codec seam",
                    generated.file_name
                );
            }
        }
    }
}
