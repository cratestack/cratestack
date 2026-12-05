//! `--refine` (issue #571): the `@cratestack/refine` `ResourceMap` this
//! generator emits from the schema instead of asking consumers to
//! hand-write it.
//!
//! These are source-level assertions — they check that the right facts
//! reach the emitted file, and that the flag stays additive. The
//! complementary proof that the emitted file *type-checks* against
//! `@cratestack/refine`'s real `ResourceConfig` lives on the JS side,
//! where the real package is: `packages/cratestack-refine`'s
//! `tsconfig.typecheck.json`, run by its own `test` script in CI's
//! `js (@cratestack/refine)` job. Neither substitutes for the other —
//! a substring assertion cannot tell "satisfies the interface" from
//! "contains the right words".

use cratestack_client_typescript::{
    GeneratedTypeScriptPackage, TypeScriptGeneratorConfig, TypeScriptGeneratorError,
    generate_package,
};

const REFINE_SCHEMA: &str = r#"
datasource db {
  provider = "postgresql"
  url = env("DATABASE_URL")
}

auth Operator {
  id Int
}

model Widget {
  id Int @id
  name String
  @@allow("read", auth() != null)
}

model Ledger {
  id Int @id
  label String
  revision Int @version
  @@paged
  @@allow("read", auth() != null)
}

model Product {
  sku String @id
  name String
  @@allow("read", auth() != null)
}
"#;

#[test]
fn refine_flag_emits_the_resource_map_with_the_schemas_own_facts() {
    let package = generate(REFINE_SCHEMA, true);
    let refine = file(&package, "src/refine.ts");

    // Widget: `@id` is `id`, no `@@paged`, no `@version`.
    assert!(
        refine.contains(
            "\"widgets\": {\n      api: client.widgets,\n      primaryKey: \"id\",\n      paged: false,\n    },"
        ),
        "widgets entry is wrong:\n{refine}"
    );
    // Ledger: `@@paged`, and a `@version` field that is NOT called
    // `version` — a hardcoded field name would pass a laxer assertion.
    assert!(
        refine.contains(
            "\"ledgers\": {\n      api: client.ledgers,\n      primaryKey: \"id\",\n      paged: true,\n      versionField: \"revision\",\n    },"
        ),
        "ledgers entry is wrong:\n{refine}"
    );
    // Product: `@id` is `sku`. refine assumes `id`, so getting this from
    // the schema rather than defaulting is the whole point.
    assert!(
        refine.contains("primaryKey: \"sku\","),
        "products entry should carry the non-`id` primary key:\n{refine}"
    );
}

/// Regression test for a real incident: `refine.ts.j2` used to render
/// `paged: {{ resource.paged }}` — a bare interpolation of the Rust
/// `bool` `RefineResourceView::paged`. minijinja's `Display` for
/// `Value::Bool` follows Jinja2/Python's `str(bool)` convention
/// ("True"/"False", capitalized), not Rust's or JS's lowercase
/// "true"/"false" — confirmed to differ between minijinja 2.20 (renders
/// lowercase, via `bool::fmt`) and 2.24 (renders "True"/"False"
/// explicitly). `minijinja = "2"` in this workspace's `Cargo.toml` is an
/// unpinned floating range, so a routine in-range dependency bump
/// silently flipped which behavior a build got, and the emitted
/// `src/refine.ts` stopped being valid TypeScript
/// (`TS2304: Cannot find name 'True'`) with no schema or generator-flag
/// change at all — reported downstream in `vaam-store/frontends`.
///
/// This assertion is deliberately independent of the *other* assertions
/// in this file (which already pin the exact lowercase literal, but only
/// catch a regression if the currently-locked minijinja version happens
/// to render it wrong): it greps the whole file for the Python-style
/// literal regardless of which field produced it, so a *different* field
/// hitting the same trap in the future still fails this test even before
/// anyone bumps minijinja far enough to observe it locally.
#[test]
fn emitted_output_never_contains_a_python_style_bool_literal() {
    let package = generate(REFINE_SCHEMA, true);
    let refine = file(&package, "src/refine.ts");
    assert!(
        !refine.contains("True") && !refine.contains("False"),
        "src/refine.ts must never contain minijinja's Python-style bool \
         Display output — every bool must be rendered through an \
         explicit {{% if %}}true{{% else %}}false{{% endif %}}, not a bare \
         {{{{ some_bool }}}}:\n{refine}"
    );
}

/// `versionField` must be *absent*, not `undefined`. `ResourceConfig` is
/// consumed under `exactOptionalPropertyTypes`, where an explicit
/// `versionField: undefined` is a type error rather than an omission.
#[test]
fn a_model_without_version_omits_the_key_entirely() {
    let package = generate(REFINE_SCHEMA, true);
    let refine = file(&package, "src/refine.ts");
    let widgets = refine
        .split("\"widgets\": {")
        .nth(1)
        .and_then(|rest| rest.split("},").next())
        .expect("widgets entry should be present");
    assert!(
        !widgets.contains("versionField"),
        "widgets has no @version, so it must not mention versionField at all:\n{widgets}"
    );
    assert_eq!(
        refine.matches("versionField").count(),
        1,
        "exactly one of the three models declares @version:\n{refine}"
    );
}

#[test]
fn the_flag_is_additive_every_other_file_is_byte_identical() {
    let plain = generate(REFINE_SCHEMA, false);
    let with_refine = generate(REFINE_SCHEMA, true);

    assert!(
        !plain.files.iter().any(|f| f.file_name == "src/refine.ts"),
        "src/refine.ts must not be emitted without the flag"
    );

    for file in &plain.files {
        let counterpart = with_refine
            .files
            .iter()
            .find(|candidate| candidate.file_name == file.file_name)
            .unwrap_or_else(|| panic!("--refine dropped {}", file.file_name));
        // `package.json` and `src/index.ts` legitimately differ (the peer
        // dependency and the re-export); nothing else may.
        if matches!(file.file_name.as_str(), "package.json" | "src/index.ts") {
            continue;
        }
        assert_eq!(
            file.contents, counterpart.contents,
            "--refine changed {} — it must only ADD a file",
            file.file_name
        );
    }
}

#[test]
fn the_flag_declares_the_dependency_and_re_exports_the_module() {
    let with_refine = generate(REFINE_SCHEMA, true);
    let package_json = file(&with_refine, "package.json");
    // Both halves matter: the peer declares the consumer's obligation,
    // the dev dep is what makes `npm install && tsc` work in the
    // generated package on its own.
    assert_eq!(
        package_json.matches("\"@cratestack/refine\"").count(),
        2,
        "expected @cratestack/refine in both peerDependencies and devDependencies:\n{package_json}"
    );
    // The generated refine.ts only imports a *type* from
    // @cratestack/refine, but that type's declaration file imports
    // @refinedev/core — so without this, the generated package cannot
    // type-check on a clean install.
    assert!(
        package_json.contains("\"@refinedev/core\""),
        "@cratestack/refine's own .d.ts imports @refinedev/core:\n{package_json}"
    );
    assert!(
        file(&with_refine, "src/index.ts").contains("export * from \"./refine.js\";"),
        "index.ts should re-export the generated manifest"
    );
}

/// Issue #591: `--preset swr` used to make `--refine` outright reject the
/// combination (`RefineUnsupportedPreset`) because the swr layout
/// *replaced* the default one, leaving no client class for a
/// `ResourceConfig` to bind to. `--swr` is additive now — the default
/// layout (and its client class) is always emitted regardless — so the
/// two compose freely: `--refine --swr` succeeds and emits both
/// `src/refine.ts` (bound to the always-present client class) and the
/// `src/swr/**` subtree.
#[test]
fn refine_and_swr_compose_without_conflict() {
    let package =
        try_generate(REFINE_SCHEMA, true, true).expect("--refine --swr should compose cleanly");
    assert!(
        file_named(&package, "src/refine.ts").is_some(),
        "--refine should still emit src/refine.ts alongside --swr"
    );
    assert!(
        file_named(&package, "src/swr/index.ts").is_some(),
        "--swr should still emit its subtree alongside --refine"
    );
}

// --- RPC coverage: issue #571's follow-up lifts `RefineRequiresRest` to
// `RefineRequiresRestOrRpc`, so RPC schemas now get a manifest too. The
// four per-resource facts are transport-agnostic (`crate::refine`'s module
// doc); what has to change per transport is the `@cratestack/refine` type
// `cratestackRefineResources()` is typed to return.

#[test]
fn refine_supports_rpc_schemas_with_the_same_per_resource_facts_as_rest() {
    let package = generate(&rpc_schema(), true);
    let refine = file(&package, "src/refine.ts");

    assert!(
        refine.contains(
            "\"widgets\": {\n      api: client.widgets,\n      primaryKey: \"id\",\n      paged: false,\n    },"
        ),
        "widgets entry is wrong for an RPC schema:\n{refine}"
    );
    assert!(
        refine.contains(
            "\"ledgers\": {\n      api: client.ledgers,\n      primaryKey: \"id\",\n      paged: true,\n      versionField: \"revision\",\n    },"
        ),
        "ledgers entry is wrong for an RPC schema:\n{refine}"
    );
    assert!(
        refine.contains("primaryKey: \"sku\","),
        "products entry should carry the non-`id` primary key for an RPC schema too:\n{refine}"
    );
}

/// The contract with `@cratestack/refine`'s RPC provider (added alongside
/// this change): the emitted function is named identically across
/// transports (`cratestackRefineResources`) so consumer code doesn't
/// change when a schema switches transport — only the return *type*
/// switches, to `RpcResourceMap`.
#[test]
fn refine_types_an_rpc_schemas_manifest_as_rpc_resource_map() {
    let rpc_package = generate(&rpc_schema(), true);
    let rpc_refine = file(&rpc_package, "src/refine.ts");
    assert!(
        rpc_refine.contains("import type { RpcResourceMap } from \"@cratestack/refine\";"),
        "RPC refine.ts must import RpcResourceMap, not ResourceMap:\n{rpc_refine}"
    );
    assert!(
        rpc_refine.contains(
            "export function cratestackRefineResources(client: RefineTestClientClient): RpcResourceMap {"
        ),
        "RPC refine.ts's cratestackRefineResources() must return RpcResourceMap:\n{rpc_refine}"
    );
    assert!(
        !rpc_refine.contains("): ResourceMap {"),
        "RPC refine.ts must not fall back to the REST ResourceMap type:\n{rpc_refine}"
    );

    // …and REST keeps the plain `ResourceMap` it always had — the RPC
    // branch must be additive to the type name, not a global rename.
    let rest_package = generate(REFINE_SCHEMA, true);
    let rest_refine = file(&rest_package, "src/refine.ts");
    assert!(
        rest_refine.contains("import type { ResourceMap } from \"@cratestack/refine\";"),
        "REST refine.ts must still import the plain ResourceMap:\n{rest_refine}"
    );
    assert!(
        !rest_refine.contains("RpcResourceMap"),
        "REST refine.ts must not mention RpcResourceMap at all:\n{rest_refine}"
    );
}

#[test]
fn refine_flag_is_additive_for_rpc_schemas_too() {
    let source = rpc_schema();
    let plain = generate(&source, false);
    let with_refine = generate(&source, true);

    assert!(
        !plain.files.iter().any(|f| f.file_name == "src/refine.ts"),
        "src/refine.ts must not be emitted for an RPC schema without the flag"
    );

    for file in &plain.files {
        let counterpart = with_refine
            .files
            .iter()
            .find(|candidate| candidate.file_name == file.file_name)
            .unwrap_or_else(|| panic!("--refine dropped {} for an RPC schema", file.file_name));
        if matches!(file.file_name.as_str(), "package.json" | "src/index.ts") {
            continue;
        }
        assert_eq!(
            file.contents, counterpart.contents,
            "--refine changed {} for an RPC schema — it must only ADD a file",
            file.file_name
        );
    }
}

#[test]
fn refine_flag_re_exports_from_rpc_index_too() {
    let with_refine = generate(&rpc_schema(), true);
    assert!(
        file(&with_refine, "src/index.ts").contains("export * from \"./refine.js\";"),
        "RPC src/index.ts should re-export the generated manifest"
    );

    let without_refine = generate(&rpc_schema(), false);
    assert!(
        !file(&without_refine, "src/index.ts").contains("refine"),
        "RPC src/index.ts must not mention refine at all without the flag"
    );
}

/// A schema with two procedures and no model (the staff console's shape): the
/// generated `refine.ts` must carry a `procedures` map for refine's `custom`.
const PROCEDURES_ONLY_SCHEMA: &str = r#"
type GreetInput {
  name String
}

type Greeting {
  text String
}

procedure greet(args: GreetInput): Greeting
mutation procedure publishPost(args: GreetInput): Greeting
"#;

#[test]
fn refine_emits_a_typed_procedures_map_keyed_like_client_procedures() {
    for source in [
        PROCEDURES_ONLY_SCHEMA.to_owned(),
        format!("transport rpc\n{PROCEDURES_ONLY_SCHEMA}"),
    ] {
        let package = generate(&source, true);
        let refine = file(&package, "src/refine.ts");

        assert!(
            refine.contains(
                "export type CratestackRefineProcedureName =\n  | \"greet\"\n  | \"publishPost\";"
            ),
            "the name union is wrong:\n{refine}"
        );
        // Typed: each entry's own argument and result types come off the client's method.
        assert!(
            refine.contains("(args: Parameters<CratestackProceduresApi[Name]>[0]): ReturnType<CratestackProceduresApi[Name]>;"),
            "the typed signature is missing:\n{refine}"
        );
        // Assignable to `@cratestack/refine`'s `procedures` option.
        assert!(
            refine.contains("(args: unknown): Promise<unknown>;"),
            "the signature the provider's option needs is missing:\n{refine}"
        );
        assert!(
            refine.contains("export function cratestackRefineProcedures(client: ")
                && refine.contains("): CratestackRefineProcedures {"),
            "the builder function is missing:\n{refine}"
        );
        assert!(
            refine.contains("\"greet\": (args: unknown) =>\n      api.greet(args as Parameters<CratestackProceduresApi[\"greet\"]>[0]),"),
            "the greet entry is wrong:\n{refine}"
        );
        assert!(
            refine.contains("\"publishPost\": (args: unknown) =>"),
            "the mutation procedure is missing:\n{refine}"
        );
        // A schema with no model still gets its (empty) resource map.
        assert!(refine.contains("export type CratestackRefineResource = never;"));
    }
}

#[test]
fn a_schema_without_procedures_gets_an_empty_procedures_map() {
    let package = generate(REFINE_SCHEMA, true);
    let refine = file(&package, "src/refine.ts");
    assert!(
        refine.contains("export type CratestackRefineProcedureName = never;"),
        "{refine}"
    );
    assert!(refine.contains("export function cratestackRefineProcedures("));
}

#[test]
fn a_subscription_procedure_is_not_in_the_procedures_map() {
    let source = format!(
        "transport rpc\n{PROCEDURES_ONLY_SCHEMA}\nsubscription procedure ticks(args: GreetInput): Greeting\n"
    );
    let refine = file(&generate(&source, true), "src/refine.ts").to_owned();
    assert!(
        refine.contains("\"greet\"") && !refine.contains("\"ticks\""),
        "a subscription is a stream, not a call, so the map leaves it out:\n{refine}"
    );
}

fn rpc_schema() -> String {
    REFINE_SCHEMA.replace("datasource db {", "transport rpc\n\ndatasource db {")
}

fn generate(source: &str, refine: bool) -> GeneratedTypeScriptPackage {
    try_generate(source, refine, false).expect("fixture schema should generate")
}

fn try_generate(
    source: &str,
    refine: bool,
    swr: bool,
) -> Result<GeneratedTypeScriptPackage, TypeScriptGeneratorError> {
    let schema = cratestack_parser::parse_schema(source).expect("fixture schema should parse");
    generate_package(
        &schema,
        &TypeScriptGeneratorConfig {
            package_name: "refine-test-client".to_owned(),
            swr,
            refine,
            ..TypeScriptGeneratorConfig::default()
        },
    )
}

fn file<'a>(package: &'a GeneratedTypeScriptPackage, name: &str) -> &'a str {
    package
        .files
        .iter()
        .find(|file| file.file_name == name)
        .map(|file| file.contents.as_str())
        .unwrap_or_else(|| panic!("generated package should contain {name}"))
}

fn file_named<'a>(package: &'a GeneratedTypeScriptPackage, name: &str) -> Option<&'a str> {
    package
        .files
        .iter()
        .find(|file| file.file_name == name)
        .map(|file| file.contents.as_str())
}
