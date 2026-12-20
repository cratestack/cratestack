//! Field-level validators.
//!
//! Standalone helpers invoked from generated `validate` methods on
//! Create / Update input structs, and from the [`ValidateFields`] impls
//! generated for `type` and `model` structs and procedure `Args`. Each
//! returns `Ok(())` on success or a redacted [`CratestackError::Validation`]
//! whose public message names the field but never echoes the rejected value
//! (so PII does not leak via 422 bodies). `field` is anything that displays
//! as the name: a `&str` for a model input's field, or a [`FieldPath`] for a
//! field of a nested value, which writes the dotted path from the request
//! body (`args.items[2].name`) only when the validator fails.

use core::fmt::Display;

use crate::decimal::DecimalValue;
use crate::error::CratestackError;

mod fields;
mod path;
#[cfg(test)]
mod tests;

pub use fields::ValidateFields;
pub use path::FieldPath;

pub fn validate_length(
    field: &(impl Display + ?Sized),
    value: &str,
    min: Option<usize>,
    max: Option<usize>,
) -> Result<(), CratestackError> {
    let len = value.chars().count();
    if let Some(min) = min
        && len < min
    {
        return Err(CratestackError::Validation(format!(
            "field '{field}' length {len} is below minimum {min}",
        )));
    }
    if let Some(max) = max
        && len > max
    {
        return Err(CratestackError::Validation(format!(
            "field '{field}' length {len} exceeds maximum {max}",
        )));
    }
    Ok(())
}

/// `@length` on a `Bytes` field (cratestack#572). `Bytes` generates as
/// `Vec<u8>`, which has no character encoding to count against, so
/// "length" here is unambiguously the byte count -- unlike
/// [`validate_length`], which counts `char`s (Unicode scalar values, not
/// UTF-8 code units) because `String` genuinely has more than one
/// plausible notion of "length". A `Vec<u8>` doesn't have that ambiguity,
/// which is why this is a separate function dispatched by scalar type
/// (`cratestack-macros/src/validators/emit.rs::emit_length`) rather than a
/// shared generic: fixed-width digest/hash columns are the motivating use
/// case (`digest Bytes @length(min: 32, max: 32)`).
pub fn validate_length_bytes(
    field: &(impl Display + ?Sized),
    value: &[u8],
    min: Option<usize>,
    max: Option<usize>,
) -> Result<(), CratestackError> {
    let len = value.len();
    if let Some(min) = min
        && len < min
    {
        return Err(CratestackError::Validation(format!(
            "field '{field}' length {len} is below minimum {min}",
        )));
    }
    if let Some(max) = max
        && len > max
    {
        return Err(CratestackError::Validation(format!(
            "field '{field}' length {len} exceeds maximum {max}",
        )));
    }
    Ok(())
}

/// `@items(max: n)` on a list field: the item count against the limit. The
/// message has the shape of the too-long text one (`length 9 exceeds maximum
/// 8`), names the field and never echoes an item. Called with `value.len()`,
/// so no item is looked at: the list is already decoded when this runs, and
/// the check is one comparison.
pub fn validate_items(
    field: &(impl Display + ?Sized),
    count: usize,
    max: usize,
) -> Result<(), CratestackError> {
    if count > max {
        return Err(CratestackError::Validation(format!(
            "field '{field}' item count {count} exceeds maximum {max}",
        )));
    }
    Ok(())
}

pub fn validate_range_i64(
    field: &(impl Display + ?Sized),
    value: i64,
    min: Option<i64>,
    max: Option<i64>,
) -> Result<(), CratestackError> {
    if let Some(min) = min
        && value < min
    {
        return Err(CratestackError::Validation(format!(
            "field '{field}' is below minimum {min}",
        )));
    }
    if let Some(max) = max
        && value > max
    {
        return Err(CratestackError::Validation(format!(
            "field '{field}' exceeds maximum {max}",
        )));
    }
    Ok(())
}

/// Decimal-typed `@range` enforcement. The parser accepts integer
/// bounds (`@range(min: 0, max: 100)`) on both Int and Decimal
/// fields; the i64 bounds are promoted to Decimal here so monetary
/// fields can declare the same shape as integer counters. Banks
/// routinely write things like `amount Decimal @range(min: 0)` to
/// forbid negative amounts at the framework layer — without this,
/// the validator silently no-ops and out-of-range values reach the
/// database.
///
/// Generic over [`DecimalValue`] (cratestack#505 Direction 2) rather than
/// the crate's single `Decimal` alias, so this function is unconditional —
/// no `#[cfg]` gate, no dependency on either backend feature — and works
/// identically for `RustDecimal`, `BigDecimal`, or any other type
/// satisfying the bound. Generated code calls this with `value` already
/// typed as the field's own concrete decimal type, so `D` is inferred at
/// the call site; no turbofish needed.
pub fn validate_range_decimal<D: DecimalValue>(
    field: &(impl Display + ?Sized),
    value: &D,
    min: Option<i64>,
    max: Option<i64>,
) -> Result<(), CratestackError> {
    if let Some(min) = min {
        let bound = D::from(min);
        if *value < bound {
            return Err(CratestackError::Validation(format!(
                "field '{field}' is below minimum {min}",
            )));
        }
    }
    if let Some(max) = max {
        let bound = D::from(max);
        if *value > bound {
            return Err(CratestackError::Validation(format!(
                "field '{field}' exceeds maximum {max}",
            )));
        }
    }
    Ok(())
}

/// Pragmatic email check: requires exactly one `@`, non-empty local
/// and domain parts, at least one `.` in the domain, and no
/// whitespace. Not a full RFC 5322 grammar — that grammar admits
/// forms (quoted local parts, IP literals) banks rarely accept
/// anyway. Reject early; let real KYC flows do deeper validation.
pub fn validate_email(field: &(impl Display + ?Sized), value: &str) -> Result<(), CratestackError> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.chars().any(char::is_whitespace)
        || trimmed.chars().filter(|c| *c == '@').count() != 1
    {
        return Err(CratestackError::Validation(format!(
            "field '{field}' is not a valid email address",
        )));
    }
    let (local, domain) = trimmed.split_once('@').unwrap();
    if local.is_empty() || domain.is_empty() || !domain.contains('.') {
        return Err(CratestackError::Validation(format!(
            "field '{field}' is not a valid email address",
        )));
    }
    Ok(())
}

pub fn validate_uri(field: &(impl Display + ?Sized), value: &str) -> Result<(), CratestackError> {
    if url::Url::parse(value).is_err() {
        return Err(CratestackError::Validation(format!(
            "field '{field}' is not a valid URI",
        )));
    }
    Ok(())
}

/// ISO 4217 currency codes are 3 ASCII uppercase letters. We do not
/// enforce the registered set here — that table churns and is
/// downstream policy. Banks typically pin allowed currencies via a
/// separate allow-list anyway.
pub fn validate_iso4217(
    field: &(impl Display + ?Sized),
    value: &str,
) -> Result<(), CratestackError> {
    if value.len() != 3 || !value.chars().all(|c| c.is_ascii_uppercase()) {
        return Err(CratestackError::Validation(format!(
            "field '{field}' must be a 3-letter uppercase ISO 4217 code",
        )));
    }
    Ok(())
}
