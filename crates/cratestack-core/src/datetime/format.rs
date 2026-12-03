//! The RFC 3339 text of a [`DateTime`](super::DateTime), byte for byte the
//! text `chrono` 0.4 wrote for a `DateTime<Utc>`.
//!
//! `chrono`'s serde and `Debug` used `SecondsFormat::AutoSi` with `Z`
//! (*verified 2026-12-03*, `chrono-0.4.45/src/datetime/serde.rs` and
//! `src/naive/time/mod.rs`, `impl Debug for NaiveTime`): no fraction when the
//! nanoseconds are zero, 3 digits when they divide by 1,000,000, 6 when they
//! divide by 1,000, else 9. The embedded backend stored
//! `SecondsFormat::Micros`: always 6 digits, truncated. A year in `0..=9999` is
//! 4 digits; any other year is signed and zero-padded to 4 digits (`-0001`).

use core::fmt::{self, Write};

/// How many fraction digits to write.
#[derive(Clone, Copy)]
pub(super) enum Fraction {
    /// `chrono`'s `AutoSi`: 0, 3, 6 or 9.
    Auto,
    /// Always 6, truncated.
    Micros,
}

pub(super) fn write_rfc3339<W: Write>(
    out: &mut W,
    timestamp: jiff::Timestamp,
    fraction: Fraction,
) -> fmt::Result {
    let civil = jiff::tz::Offset::UTC.to_datetime(timestamp);
    let year = civil.year();
    if (0..=9999).contains(&year) {
        write!(out, "{year:04}")?;
    } else {
        write!(out, "{year:+05}")?;
    }
    write!(
        out,
        "-{:02}-{:02}T{:02}:{:02}:{:02}",
        civil.month(),
        civil.day(),
        civil.hour(),
        civil.minute(),
        civil.second(),
    )?;
    // A civil time's sub-second part is never negative.
    let nanos = civil.subsec_nanosecond();
    match fraction {
        Fraction::Micros => write!(out, ".{:06}", nanos / 1_000)?,
        Fraction::Auto if nanos == 0 => {}
        Fraction::Auto if nanos % 1_000_000 == 0 => write!(out, ".{:03}", nanos / 1_000_000)?,
        Fraction::Auto if nanos % 1_000 == 0 => write!(out, ".{:06}", nanos / 1_000)?,
        Fraction::Auto => write!(out, ".{nanos:09}")?,
    }
    out.write_char('Z')
}
