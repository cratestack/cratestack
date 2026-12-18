use serde::Serialize;

pub(crate) use crate::preset_view::PresetView;

#[derive(Debug, Clone, Serialize)]
pub(crate) struct TemplateContext {
    pub(crate) package_name: String,
    pub(crate) client_class_name: String,
    pub(crate) provider_prefix: String,
    pub(crate) base_path_literal: String,
    /// Escaped Dart string-literal body (no quotes) of the schema's SHA-256,
    /// or `None` when none was given (issue #178): `constants.dart` then
    /// renders `cratestackSchemaSha256` as `null` and runtimes omit the header.
    pub(crate) schema_sha256: Option<String>,
    /// `[escaped op key, hex]` per op: `bound_contracts` (cratestack#1123).
    pub(crate) op_contracts: Vec<[String; 2]>,
    pub(crate) client_contract_sha256: String,
    /// Base64 of `cratestack_core::compact::KeyTables::to_bytes`: the compact
    /// wire key tables for every op, emitted as `cratestackKeyTables`.
    pub(crate) key_tables_b64: String,
    pub(crate) enum_types: Vec<EnumView>,
    pub(crate) data_classes: Vec<DataClassView>,
    pub(crate) selection_groups: Vec<SelectionGroupView>,
    pub(crate) selection_models: Vec<SelectionModelView>,
    pub(crate) model_accessors: Vec<ModelAccessorView>,
    pub(crate) model_apis: Vec<ModelApiView>,
    pub(crate) procedures: Vec<ProcedureView>,
    pub(crate) query_procedures: Vec<ProcedureView>,
    pub(crate) mutation_procedures: Vec<ProcedureView>,
    /// `subscription procedure`s (slice S6): a `Stream` method each.
    pub(crate) subscription_procedures: Vec<ProcedureView>,
    /// Any subscription op: gates the runtime's subscription half and its
    /// imports, so every other package renders exactly as before.
    pub(crate) has_subscriptions: bool,
    /// `transport rpc cbor_only` (cratestack#1380): subscriptions open over
    /// `cborSeq` alone, never SSE or a JSON socket.
    pub(crate) cbor_only: bool,
    /// Any list-returning procedure: gates the REST runtime's cbor-seq half.
    pub(crate) has_streamed_procedures: bool,
    pub(crate) sample_model: Option<SampleModelView>,
    /// Which preset is rendering (`is_riverpod_preset`, `is_fespalier_preset`,
    /// `fespalier_ref`), flattened into the template context.
    #[serde(flatten)]
    pub(crate) preset: PresetView,
    /// RPC schema (#1204): the shared README names the RPC adapter.
    pub(crate) is_rpc: bool,
    /// Always `true`. The pure-Dart `package:cbor` codec mode is gone and
    /// every package uses `cratestack_cbor`; the variable stays in the
    /// context so a custom `--template-dir` template that still tests
    /// `{% if native_cbor %}` keeps rendering the `cratestack_cbor` branch
    /// rather than silently falling to its `else`.
    pub(crate) native_cbor: bool,
    /// `cratestack_cbor: {{ cratestack_cbor_version_requirement }}` in
    /// `pubspec.yaml`.
    ///
    /// cratestack#779: this is `crate::package_floors::
    /// CRATESTACK_CBOR_FLOOR`, an API-compatibility floor, on the same
    /// terms as the two `cratestack_annotations`/`cratestack_builder`
    /// floors below. It used to be `^{CARGO_PKG_VERSION}` — the lockstep
    /// convention — under which a committed example client pinning the
    /// workspace version drifted on every `just bump` and could not
    /// resolve during the release window, because the version is not on
    /// pub.dev until the release the bump is preparing publishes it.
    pub(crate) cratestack_cbor_version_requirement: String,
    /// Whether any entry in `model_apis` has a `computed_params_class_name`
    /// — gates `models.dart.j2`'s `import 'dart:convert';`, needed by
    /// `<Model>ComputedParams.operator ==`/`hashCode`
    /// (`computed_params_class.dart.j2`, wire-equality via
    /// `jsonEncode(toWire())`). Unlike the riverpod preset's per-model
    /// files (which only import what that one model uses), this preset's
    /// `models.dart` is a single file for every model, so the import is
    /// gated on "does *any* model need it", not per-model.
    pub(crate) has_computed_params_class: bool,
    /// `cratestack_annotations: {{ cratestack_annotations_version_requirement }}`
    /// in `pubspec.yaml`'s `dependencies:` (issue #668 phase 2).
    ///
    /// cratestack#754: this is `crate::package_floors::
    /// CRATESTACK_ANNOTATIONS_FLOOR`, an API-compatibility floor —
    /// **not** `^{CARGO_PKG_VERSION}`. Deriving it from the release
    /// version made every generated client name a version pub.dev could
    /// not serve until the release tag was pushed, which took down `Prepare Release` for 0.8.14; see
    /// `crate::package_floors`' module doc for the full mechanism and for
    /// why a constant (rather than a "minor floor") is what actually
    /// closes the window.
    ///
    /// Never empty — every generated package carries the
    /// `@CratestackBuilder` annotation on every data class, unconditionally.
    pub(crate) cratestack_annotations_version_requirement: String,
    /// `cratestack_builder: {{ cratestack_builder_version_requirement }}`
    /// in `pubspec.yaml`'s `dev_dependencies:`, alongside `build_runner` —
    /// `crate::package_floors::CRATESTACK_BUILDER_FLOOR`. See
    /// `cratestack_annotations_version_requirement`'s doc directly above;
    /// the reasoning is identical.
    pub(crate) cratestack_builder_version_requirement: String,
}

// `EnumView`/`EnumVariantView` live in `crate::enum_view`, split out and
// re-exported the same way as the two below.
pub(crate) use crate::enum_view::{EnumVariantView, EnumView};

// `DataClassView`/`DataClassKind` live in `crate::data_class_view` (split
// out per the repo's 200-LoC file convention) and are re-exported here so
// every existing `use crate::views::{..., DataClassView, DataClassKind}`
// call site keeps working unchanged.
pub(crate) use crate::data_class_view::{DataClassKind, DataClassView};

// `FieldView` lives in `crate::field_view` (split out per the repo's
// 200-LoC file convention) and is re-exported here so every existing
// `use crate::views::{..., FieldView}` call site keeps working unchanged.
pub(crate) use crate::field_view::FieldView;

#[derive(Debug, Clone, Serialize)]
pub(crate) struct SelectionGroupView {
    pub(crate) field_group_name: String,
    pub(crate) fields: Vec<ConstantView>,
    pub(crate) include_group_name: String,
    pub(crate) includes: Vec<ConstantView>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ConstantView {
    pub(crate) const_name: String,
    pub(crate) value: String,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ModelAccessorView {
    pub(crate) accessor: String,
    pub(crate) api_class_name: String,
    pub(crate) provider_name: String,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct SampleModelView {
    pub(crate) model_name: String,
    pub(crate) accessor: String,
    pub(crate) field_group_name: String,
    pub(crate) include_group_name: String,
    pub(crate) first_field: Option<ConstantView>,
    pub(crate) first_include: Option<ConstantView>,
}

// `ModelApiView`/`ComputedParamsFieldView` live in
// `crate::computed_params_view` (split out per the repo's 200-LoC file
// convention, same reasoning as `FieldView`'s split above) and are
// re-exported here so every existing `use crate::views::{...,
// ModelApiView, ...}` call site keeps working unchanged.
pub(crate) use crate::computed_params_view::{ComputedParamsFieldView, ModelApiView};

#[derive(Debug, Clone, Serialize)]
pub(crate) struct SelectionModelView {
    pub(crate) model_name: String,
    pub(crate) selection_class_name: String,
    pub(crate) include_selection_class_name: String,
    pub(crate) projected_class_name: String,
    pub(crate) scalar_fields: Vec<SelectedFieldAccessorView>,
    pub(crate) relations: Vec<SelectedRelationAccessorView>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct SelectedFieldAccessorView {
    pub(crate) identifier: String,
    pub(crate) wire_name: String,
    pub(crate) dart_type: String,
    pub(crate) decode_expr: String,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct SelectedRelationAccessorView {
    pub(crate) identifier: String,
    pub(crate) wire_name: String,
    pub(crate) target_selection_class_name: String,
    pub(crate) target_include_selection_class_name: String,
    pub(crate) target_projected_class_name: String,
    pub(crate) is_list: bool,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ProcedureView {
    /// Raw schema procedure name (e.g. `publishPost`). Used to build
    /// the server-side op id `procedure.<name>` in RPC mode and to
    /// build the REST URL `/$procs/<name>` in REST mode.
    pub(crate) name: String,
    /// `procedure.<name>`, from `cratestack_core::op_list`.
    pub(crate) op_id: String,
    pub(crate) method_name: String,
    pub(crate) args_name: String,
    pub(crate) return_type: String,
    pub(crate) route: String,
    pub(crate) return_decode_expr: String,
    pub(crate) kind: &'static str,
    /// A subscription procedure's `@frames` mode (`"unsigned"`), which makes a
    /// signed open possible (cratestack#1378); `None` for every other.
    pub(crate) frames: Option<&'static str>,
    /// A list-returning procedure's streamed REST sibling (cratestack#998):
    /// the Dart type of one item, `None` for any other procedure.
    pub(crate) streamed_item_type: Option<String>,
    /// The expression decoding one streamed item from `item`.
    pub(crate) streamed_item_decode_expr: Option<String>,
}
