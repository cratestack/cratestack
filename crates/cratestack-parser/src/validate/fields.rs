use crate::diagnostics::{SchemaError, span_error};
use crate::validate::reserved_idents::validate_reserved_identifier;

// `ComputedFieldSupport`/`validate_computed_field_attribute` moved to
// `super::computed_attribute` (200-LoC file-ceiling split) — call sites
// (`models`, `mixins_types`, `views`) import from there directly now.

/// Reject `@readonly` / `@server_only` declared on the primary-key field —
/// PKs are server-controlled anyway and the combination is a likely typo.
pub(super) fn validate_field_policy_attributes(
    model_name: &str,
    field: &cratestack_core::Field,
) -> Result<(), SchemaError> {
    let is_id = field.is_primary_key();
    let has_readonly = field.attributes.iter().any(|a| a.raw == "@readonly");
    let has_server_only = field.attributes.iter().any(|a| a.raw == "@server_only");

    if is_id && (has_readonly || has_server_only) {
        let attr = if has_readonly {
            "@readonly"
        } else {
            "@server_only"
        };
        return Err(span_error(
            format!(
                "field `{}.{}` is the primary key and must not declare {attr}",
                model_name, field.name,
            ),
            field.span,
        ));
    }
    if has_readonly && has_server_only {
        return Err(span_error(
            format!(
                "field `{}.{}` declares both @readonly and @server_only; use @server_only alone",
                model_name, field.name,
            ),
            field.span,
        ));
    }
    Ok(())
}

/// Reject a field named after a Rust keyword with no valid identifier
/// spelling at all — `self`, `Self`, `super`, `crate`. Every other Rust
/// keyword (`match`, `type`, `ref`, `move`, `impl`, `fn`, `let`, `loop`,
/// `box`, ...) is escaped as a raw identifier (`r#type`) at codegen time by
/// `cratestack_macros::shared::ident` and needs no rejection here — see
/// cratestack#398. These four are different: `r#self`/`r#Self`/`r#super`/
/// `r#crate` are not valid Rust at all (rustc rejects them outright), so
/// there is no escape hatch, and the field must be renamed.
///
/// Thin, field-shaped wrapper over the general
/// [`crate::validate::reserved_idents::validate_reserved_identifier`],
/// which also covers every other ident site the codegen `ident()` helper
/// touches (model/mixin/type/view/procedure names, enum names/variants,
/// procedure argument names).
pub(super) fn validate_field_reserved_identifier(
    field: &cratestack_core::Field,
    owner_kind: &str,
    owner_name: &str,
) -> Result<(), SchemaError> {
    validate_reserved_identifier(
        &field.name,
        field.span,
        &format!("field `{}` on {owner_kind} `{owner_name}`", field.name),
    )
}
