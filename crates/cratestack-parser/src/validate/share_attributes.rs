//! `@no_share` and `@@no_share`: what the parser says about where they may stand
//! (packed wire format, ADR 0027, "The state today").
//!
//! An attribute does something or is refused. For `@no_share` "does something"
//! means this: it changes the wire shape (the `apart` node that
//! `cratestack contract shape` prints). Like every attribute it is also part of the
//! schema's own digest (`SCHEMA_SHA256`), so adding one moves that digest. It changes
//! no byte of any body until packed bodies are served, and it is no check, no policy
//! and no validator. So it stands where a shape holds it:
//!
//! | Attribute | Where | Reader |
//! |-----------|-------|--------|
//! | `@no_share` | a field of a model, a type or a mixin | `cratestack-core/src/wire_shape/build.rs` (`kept`) |
//! | `@no_share` | a procedure, a mutation, a subscription procedure | `cratestack-core/src/wire_shape/procedure.rs` |
//! | `@@no_share` | a model | `cratestack-core/src/wire_shape/build.rs` (`kept`) |
//!
//! It is accepted on a procedure that returns no list too: it then wraps the whole
//! answer in `apart`, which is the safe side and stays right when a list comes later.
//! `@share` (a procedure) and `@@share` (a model) are the other answer, read only by
//! the packed check (`super::share_demand`) and accepted with or without the switch.
//!
//! The lists themselves are in `super::field_attribute_tables`,
//! `super::block_attributes`, `super::procedure_attributes` and
//! `super::subscriptions`; this module adds what a refusal says and the one
//! place where the attribute would be accepted by a list and still do nothing.

use cratestack_core::Field;

use crate::diagnostics::{SchemaError, span_error};

/// What a refusal of one of the share attributes adds to the closed-list message.
pub(crate) fn share_hint(written: &str) -> Option<String> {
    match written {
        "@no_share" | "@@no_share" => Some(
            " `@no_share` may stand on a field of a model, a type or a mixin, on a procedure \
             (also a mutation or a subscription procedure), and as `@@no_share` on a model. It \
             shows in the wire shape (the `apart` node that `cratestack contract shape` prints) \
             and in the schema's own digest, and it changes no byte of any body and no check, so \
             it is refused where no shape holds it: a view, an auth block, a query, or a `@@` \
             line of anything but a model"
                .to_owned(),
        ),
        "@share" | "@@share" => Some(
            " `@share` may stand on a procedure (also a mutation or a subscription procedure), \
             and as `@@share` on a model; it is not a field attribute (`@no_share` is). It says \
             whether the packed answers of a service with `transport rpc packed` may write a \
             value once for many rows, it changes no other body and no check, and like any attribute it is part of the schema's own digest, so it is \
             refused where nothing reads it: a field, a view, an auth block, a query"
                .to_owned(),
        ),
        _ => None,
    }
}

/// A `@server_only` field is on no wire, so nothing of it could be `apart`.
pub(super) fn validate_no_share_field(model_name: &str, field: &Field) -> Result<(), SchemaError> {
    let has = |raw: &str| field.attributes.iter().find(|a| a.raw == raw);
    let (Some(attribute), Some(_)) = (has("@no_share"), has("@server_only")) else {
        return Ok(());
    };
    Err(span_error(
        format!(
            "field `{model_name}.{}` declares `@no_share` and `@server_only`: a `@server_only` \
             field is on no wire, so nothing of it is ever `apart` and `@no_share` would change \
             no shape. It is refused. Remove `@no_share`",
            field.name
        ),
        attribute.span,
    ))
}
