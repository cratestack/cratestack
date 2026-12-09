//! A server-side `DomainError` reaches both generated TypeScript clients
//! typed as `domain` (and `domainErrorOf`, which also reads a batch frame's
//! error body): its status, code, content type and body exactly as the
//! application wrote it, never re-serialized. A subscription error carries it
//! too (`frameError`).
//!
//! The structural test always runs; the Node-driven one runs the generated
//! clients over a scripted `fetch` (skips, printed, when `node`/`npm` are not
//! on `PATH`, like `step_up.rs`).

use cratestack_client_typescript::{
    GeneratedTypeScriptPackage, TypeScriptGeneratorConfig, generate_package,
};

mod support;
use support::{command_report, node_toolchain_available, tsx_command};

fn generate(fixture: &str, package_name: &str) -> GeneratedTypeScriptPackage {
    let path = format!("tests/fixtures/{fixture}.cstack");
    let schema = cratestack_parser::parse_schema_file(&path)
        .unwrap_or_else(|error| panic!("fixture {path:?} should parse: {error}"));
    generate_package(
        &schema,
        &TypeScriptGeneratorConfig {
            package_name: package_name.to_owned(),
            base_path: "/api".to_owned(),
            template_dir: None,
            swr: false,
            full_selection: false,
            refine: false,
            tanstack: false,
            schema_sha256: String::new(),
            rtk: false,
        },
    )
    .expect("default template should render")
}

fn file<'a>(package: &'a GeneratedTypeScriptPackage, name: &str) -> &'a str {
    package
        .files
        .iter()
        .find(|file| file.file_name == name)
        .unwrap_or_else(|| panic!("{name}"))
        .contents
        .as_str()
}

#[test]
fn both_runtimes_and_the_subscriptions_export_the_domain_surface() {
    for (fixture, name) in [
        ("tiny_rest", "tiny-rest-client"),
        ("tiny_rpc", "tiny-rpc-client"),
    ] {
        let package = generate(fixture, name);
        let runtime = file(&package, "src/runtime.ts");
        for needle in [
            "export const DOMAIN_ERROR_HEADER = \"cratestack-domain-error\";",
            "export interface CratestackDomainError {",
            "readonly domain: CratestackDomainError | undefined;",
            "export function domainErrorOf(error: unknown): CratestackDomainError | undefined {",
        ] {
            assert!(
                runtime.contains(needle),
                "{fixture} runtime lacks `{needle}`"
            );
        }
    }
    let package = generate("subscription_cbor_seq_rest", "subscriptions-rest-client");
    let subscriptions = file(&package, "src/subscriptions.ts");
    assert!(subscriptions.contains(
        "readonly domain?: { readonly status: number; readonly code: string; readonly contentType: string; readonly body: string },"
    ));
    // The subscription modules compile on their own (`just
    // test-ts-webtransport-browser` builds just these two), so they must not
    // import the runtime and its codec, not even for a type.
    assert!(!subscriptions.contains("from \"./runtime.js\""));
    assert!(subscriptions.contains("export function frameError("));
    let open = file(&package, "src/subscription-open.ts");
    assert!(open.contains("response.headers.get(\"cratestack-domain-error\")"));
}

/// The application body every case expects back byte for byte: member order
/// and spacing a `JSON.stringify` round trip would change, and a non-ASCII
/// character.
const BODY: &str = r#"{"error": {"code":"customer_service_window_closed","retryable":false,"graph":{"code":131047,"details":"…"}}}"#;

fn smoke(class: &str, rpc: bool) -> String {
    let (codec_import, codec_option) = if rpc {
        (", jsonRpcCodec", ", codec: jsonRpcCodec")
    } else {
        ("", "")
    };
    let answer = if rpc {
        // The RPC binding's error body: a status-derived code and the member.
        r#"{ status: 410, contentType: "application/json", text: JSON.stringify({ code: "not_found", message: "Gone", domainError: { status: 410, code: CODE, contentType: "application/json", body: BODY } }), marked: false }"#
    } else {
        // REST: the application's body, raw, marked with the header.
        r#"{ status: 410, contentType: "application/json", text: BODY, marked: true }"#
    };
    format!(
        r#"
import {{ {class}, domainErrorOf{codec_import} }} from "./src/index";

const BODY = {BODY:?};
const CODE = "customer_service_window_closed";
type Answer = {{ status: number; contentType: string; text: string; marked: boolean }};

function client(answers: Answer[]) {{
  let sent = 0;
  const fetch = async () => {{
    const {{ status, contentType, text, marked }} = answers[sent++]!;
    const headers: Record<string, string> = {{ "content-type": contentType }};
    if (marked) headers["cratestack-domain-error"] = CODE;
    return new Response(text, {{ status, headers }});
  }};
  return new {class}("http://127.0.0.1:9", {{ basePath: "/api", fetch: fetch as typeof globalThis.fetch{codec_option} }});
}}

async function failure(answer: Answer): Promise<any> {{
  try {{
    await client([answer]).procedures.echoName({{ name: "x" }});
  }} catch (error) {{
    return error;
  }}
  throw new Error("the call did not fail");
}}

const out = (name: string, value: unknown) => console.log("CASE " + name + " " + JSON.stringify(value));

const error = await failure({answer});
out("domain", error.domain);
out("exact", error.domain?.body === BODY);
out("of", domainErrorOf(error)?.code ?? null);
out("plain", (await failure({{ status: 410, contentType: "application/json", text: JSON.stringify({{ code: "NOT_FOUND", message: "no" }}), marked: false }})).domain ?? null);
out("frame", domainErrorOf({{ code: "not_found", message: "Gone", domainError: {{ status: 410, code: CODE, contentType: "text/plain", body: "x" }} }})?.contentType ?? null);
out("malformed", domainErrorOf({{ code: "not_found", message: "Gone", domainError: {{ status: 200, code: CODE, contentType: "text/plain", body: "x" }} }}) ?? null);
"#
    )
}

fn run(fixture: &str, package_name: &str, class: &str) {
    let package = generate(fixture, package_name);
    let dir = tempfile::tempdir().expect("tempdir");
    for generated in &package.files {
        let path = dir.path().join(&generated.file_name);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(&path, &generated.contents).expect("write");
    }
    let mut install = std::process::Command::new("npm");
    install
        .args(["install", "--no-audit", "--no-fund"])
        .current_dir(dir.path());
    let installed = install.output().expect("run npm install");
    assert!(
        installed.status.success(),
        "npm install failed:\n{}",
        command_report(&install, &installed)
    );
    let rpc = fixture == "tiny_rpc";
    std::fs::write(dir.path().join("smoke.ts"), smoke(class, rpc)).expect("write smoke");
    let mut tsx = tsx_command(dir.path(), "smoke.ts");
    let output = tsx.output().expect("run tsx");
    assert!(
        output.status.success(),
        "smoke script failed:\n{}",
        command_report(&tsx, &output)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let case = |name: &str| -> String {
        stdout
            .lines()
            .find_map(|line| line.strip_prefix(&format!("CASE {name} ")))
            .unwrap_or_else(|| panic!("no `{name}` line:\n{}", command_report(&tsx, &output)))
            .to_owned()
    };
    let expected = serde_json::json!({
        "status": 410,
        "code": "customer_service_window_closed",
        "contentType": "application/json",
        "body": BODY,
    });
    let domain: serde_json::Value = serde_json::from_str(&case("domain")).expect("json");
    assert_eq!(domain, expected, "{fixture}");
    assert_eq!(case("exact"), "true", "{fixture}");
    assert_eq!(
        case("of"),
        "\"customer_service_window_closed\"",
        "{fixture}"
    );
    assert_eq!(case("plain"), "null", "{fixture}");
    // The REST `domainErrorOf` reads a `CratestackHttpError` only.
    let frame = if rpc { "\"text/plain\"" } else { "null" };
    assert_eq!(case("frame"), frame, "{fixture}");
    assert_eq!(case("malformed"), "null", "{fixture}");
}

#[test]
fn a_domain_error_reaches_both_generated_clients_byte_for_byte() {
    if !node_toolchain_available() {
        eprintln!("skipping a domain-error smoke: `node`/`npm` not on PATH");
        return;
    }
    run("tiny_rest", "tiny-rest-client", "TinyRestClientClient");
    run("tiny_rpc", "tiny-rpc-client", "TinyRpcClientClient");
}
