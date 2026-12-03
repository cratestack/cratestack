//! Reading the text of a [`DateTime`](super::DateTime): RFC 3339 with an
//! offset, read by `jiff`'s parser, then held to what `chrono` took.
//!
//! A signed 4-digit year (`-0001`, as `chrono` and this crate write a year
//! before 0) is read too, so every written value parses back.
//!
//! `jiff` reads more than RFC 3339: an offset up to ±25:59:59, a date with no
//! time, an RFC 9557 time-zone annotation (`[Europe/Paris]`). `chrono` refused
//! all three, and so does this (an offset must be under 24 hours, as RFC 3339's
//! `time-hour` is 00 to 23). What both accept: `T`, `t` or a space between date
//! and time, `Z` or `z`, any number of fraction digits (past the 9th they are
//! dropped, as `chrono` dropped them).

use jiff::fmt::temporal::Pieces;

const SECONDS_PER_DAY: i32 = 86_400;

/// A year before 0 is written `-0001` (`chrono`'s form, and
/// [`DateTime::MIN`](super::DateTime::MIN)'s `-9999`); `jiff` reads a signed
/// year only with 6 digits (ISO 8601's expanded form), so widen it to
/// `-000001`. `None` when `text` has no such year.
fn widen_signed_year(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let signed_4_digit = bytes.len() > 5
        && matches!(bytes[0], b'-' | b'+')
        && bytes[1..5].iter().all(u8::is_ascii_digit)
        && bytes[5] == b'-';
    signed_4_digit.then(|| format!("{}00{}", &text[..1], &text[1..]))
}

/// `chrono` read any number of fraction digits and kept the first 9
/// (*verified 2026-12-03*, `chrono-0.4.45/src/format/scan.rs`, `nanosecond`);
/// `jiff` stops at 9 and refuses the rest. Drop the digits past the 9th, so
/// `.123456789012` reads as `.123456789`. A date has no `.`, so the first one
/// starts the fraction. `None` when nothing is dropped.
fn drop_digits_past_nanoseconds(text: &str) -> Option<String> {
    let start = text.find('.')? + 1;
    let digits = text[start..].bytes().take_while(u8::is_ascii_digit).count();
    (digits > 9).then(|| format!("{}{}", &text[..start + 9], &text[start + digits..]))
}

/// The UTC wall-clock reading of `text`.
pub(super) fn parse_rfc3339(text: &str) -> Result<jiff::civil::DateTime, String> {
    let widened = widen_signed_year(text);
    let text = widened.as_deref().unwrap_or(text);
    let trimmed = drop_digits_past_nanoseconds(text);
    let pieces =
        Pieces::parse(trimmed.as_deref().unwrap_or(text)).map_err(|error| error.to_string())?;
    if pieces.time_zone_annotation().is_some() {
        return Err("a time-zone annotation is not RFC 3339".to_owned());
    }
    let time = pieces
        .time()
        .ok_or_else(|| "a date-time needs a time of day".to_owned())?;
    let offset = pieces
        .to_numeric_offset()
        .ok_or_else(|| "a date-time needs an offset (`Z` or `±HH:MM`)".to_owned())?;
    if offset.seconds().abs() >= SECONDS_PER_DAY {
        return Err(format!("offset {offset} is not under 24 hours"));
    }
    // Subtract the offset on the civil time line, not through a
    // `jiff::Timestamp`, whose range stops short of 9999-12-31 in UTC.
    let local = pieces.date().to_datetime(time);
    local
        .checked_sub(jiff::SignedDuration::from_secs(i64::from(offset.seconds())))
        .map_err(|_| "the instant in UTC is outside years -9999 to 9999".to_owned())
}
