//! The `@range` validators (moved out of `validators.rs` for the file-length
//! ceiling; re-exported there, so the public paths are unchanged).

use core::fmt::Display;

use crate::decimal::DecimalValue;
use crate::error::CratestackError;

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
