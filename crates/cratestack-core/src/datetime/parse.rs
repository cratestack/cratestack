//! Reading the text of a [`DateTime`](super::DateTime): RFC 3339 with an
//! offset, read by `jiff`'s parser, then held to what `chrono` took.
//!
//! `jiff` reads more than RFC 3339: an offset up to ±25:59:59, a date with no
//! time, an RFC 9557 time-zone annotation (`[Europe/Paris]`). `chrono` refused
//! all three, and so does this (an offset must be under 24 hours, as RFC 3339's
//! `time-hour` is 00 to 23). What both accept: `T`, `t` or a space between date
//! and time, `Z` or `z`, any fraction up to 9 digits.

use jiff::fmt::temporal::Pieces;

const SECONDS_PER_DAY: i32 = 86_400;

pub(super) fn parse_rfc3339(text: &str) -> Result<jiff::Timestamp, String> {
    let pieces = Pieces::parse(text).map_err(|error| error.to_string())?;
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
    offset
        .to_timestamp(pieces.date().to_datetime(time))
        .map_err(|error| error.to_string())
}
