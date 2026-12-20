//! The closed list of `procedure` attributes (GHSA-69g4-xvcm-vm2j).
//!
//! Every name below was derived from its reader (paths under `crates/`);
//! nothing else reads a procedure attribute, so any other name had no
//! effect at all, and a misspelled policy attribute left the procedure
//! more permissive than written.
//!
//! | Attribute         | Arguments | Reader |
//! |-------------------|-----------|--------|
//! | `@allow`          | required  | `cratestack-macros/src/policy/procedure.rs` (`parse_procedure_allow_expression`) |
//! | `@deny`           | required  | same (`parse_procedure_deny_expression`) |
//! | `@authorize`      | required  | `cratestack-macros/src/procedure/authorizer.rs` |
//! | `@api_version`    | required  | `cratestack-macros/src/axum/procedure/route_attrs.rs` (`procedure_api_version`) |
//! | `@status`         | required  | same (`procedure_success_status_tokens`) |
//! | `@deprecated`     | optional  | same (`procedure_deprecation_header_tokens`) |
//! | `@stream`         | optional  | `cratestack-macros/src/shared/procedure_attrs.rs` |
//! | `@no_idempotency` | none      | `cratestack-macros/src/transport/idempotency.rs` |
//! | `@no_rate_limit`  | none      | `cratestack-macros/src/transport/rate_limit.rs` |
//! | `@no_share`      | none      | `cratestack-core/src/wire_shape/procedure.rs`: the `apart` node around the answer; see `super::share_attributes` |
//! | `@share`         | none      | read by the packed check, `super::share_demand`; no byte of a body (see `super::share_attributes`) |
//! | `@isolation`      | required  | `super::procedures`; enforced by the generated dispatch (`cratestack-macros` `procedure/instrument/invoke_isolated.rs`) |
//! | `@mcp`            | required  | `crate::parse::mcp` (moved to `Procedure::mcp` while parsing) |
//! | `@authn`          | required  | `cratestack_core::parse_authn_attribute`; enforced by the generated authorize step (`cratestack-macros` `procedure/authn.rs`) |
//! | `@device_auth`    | required  | `cratestack_core::parse_device_auth_attribute`; read by `cratestack-client-dart`'s fespalier preset, which emits a `DeviceAuthServer` (cratestack#1303). The macros ignore it |
//!
//! `@frames` is not on this list: it belongs to a `subscription procedure`
//! (`super::subscriptions`), and a unary procedure refuses it.
//!
//! Runs after the per-attribute validators, so their more specific
//! messages (`@isolation requires a quoted level argument`, …) still win
//! where they apply.

use cratestack_core::Procedure;

use super::attribute_shape::{Arguments, Known, check_shape_hinted};
use crate::diagnostics::{SchemaError, span_error};

const PROCEDURE_ATTRIBUTES: &[Known] = &[
    ("@allow", Arguments::Required),
    ("@deny", Arguments::Required),
    ("@authorize", Arguments::Required),
    ("@api_version", Arguments::Required),
    ("@status", Arguments::Required),
    ("@deprecated", Arguments::Optional),
    ("@stream", Arguments::Optional),
    ("@no_idempotency", Arguments::None),
    ("@no_rate_limit", Arguments::None),
    ("@no_share", Arguments::None),
    ("@share", Arguments::None),
    ("@isolation", Arguments::Required),
    ("@mcp", Arguments::Required),
    ("@authn", Arguments::Required),
    ("@device_auth", Arguments::Required),
];

/// Attributes the language has but a unary `procedure` does not take: a typo
/// of one is still pointed at it (`@frames` is a `subscription procedure`'s).
const ELSEWHERE: &[&str] = &["@frames"];

/// The actions `@authorize(Model, action, args.path)` supports
/// (`generate_procedure_model_authorizer`).
const AUTHORIZE_ACTIONS: &[&str] = &["detail", "read", "update", "delete"];

pub(super) fn validate_procedure_attributes(procedure: &Procedure) -> Result<(), SchemaError> {
    let owner = format!("procedure `{}`", procedure.name);
    for attribute in &procedure.attributes {
        let (name, inner) = check_shape_hinted(
            attribute,
            PROCEDURE_ATTRIBUTES,
            ELSEWHERE,
            &owner,
            "procedure",
        )?;
        if name != "@authorize" {
            continue;
        }
        let parts = inner
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .collect::<Vec<_>>();
        let action = parts.get(1).map(|action| action.trim_matches(['"', '\'']));
        if parts.len() != 3 || parts.iter().any(|part| part.is_empty()) {
            return Err(span_error(
                format!(
                    "{owner} writes `{}`: `@authorize` takes exactly three arguments, \
                     `@authorize(Model, action, args.path)`",
                    attribute.raw
                ),
                attribute.span,
            ));
        }
        if let Some(action) = action.filter(|action| !AUTHORIZE_ACTIONS.contains(action)) {
            return Err(span_error(
                format!(
                    "{owner} writes `{}`: `@authorize` supports the actions {}, not `{action}`",
                    attribute.raw,
                    AUTHORIZE_ACTIONS.join(", ")
                ),
                attribute.span,
            ));
        }
    }
    Ok(())
}
