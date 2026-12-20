use cratestack_core::Schema;
use minijinja::value::Serde;

use crate::config::{
    DartGeneratorConfig, DartGeneratorError, DartPreset, GeneratedDartFile, GeneratedDartPackage,
};
use crate::context::build_template_context;
use crate::templates::{build_environment, template_specs_for};

/// Entry point for both presets. `DartPreset::Default` renders the
/// original fixed template set below — untouched by issue #301, so its
/// output stays byte-identical (enforced by `tests/snapshot.rs`).
/// `DartPreset::Riverpod` renders that same set for the files it still
/// reuses verbatim (pubspec, README, runtime, constants, example/test)
/// and replaces the rest (models/apis/queries/library entrypoint) with
/// the fan-out, per-model layout — see `crate::riverpod`.
pub fn generate_package(
    schema: &Schema,
    config: &DartGeneratorConfig,
) -> Result<GeneratedDartPackage, DartGeneratorError> {
    if let Err(message) = schema.refuse_packed() {
        return Err(DartGeneratorError::PackedNotServed(message.to_owned()));
    }
    // Composite `@@id([...])` PKs: refuse with the same message the macro
    // path uses, BEFORE either preset builds a view. Every model builder
    // calls `primary_key_field(model).expect(...)`, so without this the
    // command aborts with a panic and a false claim about what the parser
    // guarantees. Placed on the shared entry point rather than per-preset
    // so `riverpod` cannot regain the panic by a later refactor. See
    // `cratestack_core::composite_id`.
    if let Some(model) = ::cratestack_core::composite_id::find_composite_id_model(schema) {
        return Err(DartGeneratorError::CompositePrimaryKeyUnsupported(
            ::cratestack_core::composite_id::composite_id_unsupported_message(&model.name),
        ));
    }
    match config.preset {
        DartPreset::Default => generate_default_package(schema, config),
        DartPreset::Riverpod => crate::riverpod::generate_package(schema, config),
        DartPreset::Fespalier => {
            validate_fespalier_ref(&config.fespalier_ref)?;
            if crate::fespalier_device_auth::applies(schema, config)
                && !is_release_tag(&config.fespalier_ref)
            {
                return Err(DartGeneratorError::FespalierRefNotATag(
                    config.fespalier_ref.clone(),
                ));
            }
            crate::riverpod::generate_package(schema, config)
        }
    }
}

/// A git ref has no whitespace or control characters and is not empty; this
/// is the only validation the pubspec's `ref:` line needs (the value is
/// quoted when rendered).
fn validate_fespalier_ref(git_ref: &str) -> Result<(), DartGeneratorError> {
    if git_ref.is_empty() || git_ref.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(DartGeneratorError::InvalidFespalierRef(git_ref.to_owned()));
    }
    Ok(())
}

/// `vMAJOR.MINOR.PATCH`, the only refs `fespalier_sign_keypair`'s own
/// sibling pins resolve against.
fn is_release_tag(git_ref: &str) -> bool {
    let Some(version) = git_ref.strip_prefix('v') else {
        return false;
    };
    let parts: Vec<&str> = version.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

pub(crate) fn generate_default_package(
    schema: &Schema,
    config: &DartGeneratorConfig,
) -> Result<GeneratedDartPackage, DartGeneratorError> {
    let mut specs = template_specs_for(schema.transport, config.preset);
    if crate::subscription_specs::has_subscriptions(schema) {
        specs.extend_from_slice(crate::subscription_specs::SUBSCRIPTION_TEMPLATE_SPECS);
    }
    let environment = build_environment(config.template_dir.as_deref(), &specs)?;
    let context = build_template_context(schema, config)?;
    let files = specs
        .iter()
        .map(|spec| {
            let template = environment
                .get_template(spec.template_name)
                .map_err(|error| DartGeneratorError::TemplateRender(spec.template_name, error))?;
            let contents = template
                .render(Serde(&context))
                .map_err(|error| DartGeneratorError::TemplateRender(spec.template_name, error))?;
            Ok(GeneratedDartFile {
                file_name: spec
                    .output_path
                    .replace("{{ package_name }}", &context.package_name),
                contents,
            })
        })
        .collect::<Result<Vec<_>, DartGeneratorError>>()?;

    Ok(GeneratedDartPackage { files })
}
