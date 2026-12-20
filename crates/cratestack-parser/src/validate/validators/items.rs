//! `@items(max: n)`: the most items a list field may hold (the issue that
//! asked for it proposed `@length` on a list; `@length` counts the characters
//! or bytes of one value, so a list gets its own name, and the refusal of
//! `@length` on a list points here).
//!
//! Only `max` exists. A minimum would be a different promise (an empty list
//! is a normal "nothing chosen" value on a `type`, and nothing asked for one),
//! so `min` is refused with the valid form instead of being read and ignored.

use std::collections::BTreeSet;

use cratestack_core::{Field, TypeArity};

use crate::diagnostics::{SchemaError, span_error};
use crate::validate::validator_args::parse_items_args;

pub(super) fn check_items(
    model_name: &str,
    field: &Field,
    raw: &str,
    has_args: bool,
    repeated: bool,
) -> Result<(), SchemaError> {
    let at = format!("{model_name}.{}", field.name);
    let refuse = |message: String| Err(span_error(message, field.span));
    if repeated {
        return refuse(format!(
            "field `{at}` declares @items more than once: a list has one limit, so keep one \
             @items(max: n)"
        ));
    }
    if !has_args {
        return refuse(format!(
            "field `{at}` @items requires `max`, like @items(max: 200)"
        ));
    }
    if field.ty.arity != TypeArity::List {
        return refuse(format!(
            "@items on `{at}` is only valid on a list field (`{}[]`): it limits how many items \
             the list holds, and this field is not a list. To limit the length of a String or \
             Bytes value use @length",
            field.ty.name,
        ));
    }
    parse_items_args(raw)
        .map_err(|message| span_error(format!("field `{at}`: {message}"), field.span))?;
    Ok(())
}

/// A to-many relation is a list of another model's rows. The client never
/// sends it in a create or update input, so a limit on it would check
/// nothing and is refused (an attribute either does something or fails
/// `check`).
pub(in crate::validate) fn reject_items_on_relation(
    model_name: &str,
    field: &Field,
    model_names: &BTreeSet<&str>,
) -> Result<(), SchemaError> {
    let Some(attribute) = field
        .attributes
        .iter()
        .find(|attribute| attribute.raw == "@items" || attribute.raw.starts_with("@items("))
    else {
        return Ok(());
    };
    if field.ty.arity != TypeArity::List || !model_names.contains(field.ty.name.as_str()) {
        return Ok(());
    }
    Err(span_error(
        format!(
            "@items on `{model_name}.{}` is on a to-many relation (`{}[]`): the rows of a \
             relation are not sent in the model's create or update input, so no limit would \
             ever be checked. Remove @items",
            field.name, field.ty.name,
        ),
        attribute.span,
    ))
}
