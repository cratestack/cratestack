//! `DateTime`, the schema's `DateTime` scalar: one instant on the UTC time line.
//!
//! It is a `Copy` newtype over a [`jiff::civil::DateTime`] read in UTC. It
//! replaced `chrono::DateTime<chrono::Utc>`, which RUSTSEC-2026-0543 marks
//! unmaintained.
//! Generated code names it `::cratestack::DateTime`, so a model field, a
//! procedure argument and a `type` field all have this one type.
//!
//! # Wire form
//!
//! On every codec the value is an RFC 3339 text string in UTC, with a `Z`
//! offset, written exactly as `chrono` wrote it: no fraction when the
//! nanoseconds are zero, else 3 digits when they are whole milliseconds, else 6
//! when they are whole microseconds, else 9 (`chrono`'s `SecondsFormat::AutoSi`).
//! `jiff`'s own serde trims every trailing zero (`.120` becomes `.12`), so
//! `DateTime` writes the text itself and the bytes on the wire did not change
//! with the engine. In CBOR it is a text string (major type 3), never a tag.
//!
//! [`Deserialize`](serde::Deserialize) and [`FromStr`] take RFC 3339 with any
//! offset under 24 hours, `T`, `t` or a space between date and time, and any
//! number of fraction digits (past the 9th they are dropped, as `chrono`
//! did), and convert to UTC. A text without an
//! offset is refused: it names no instant.
//!
//! # Range
//!
//! `-9999-01-01T00:00:00Z` to `9999-12-31T23:59:59.999999999Z`, both
//! included: every UTC value with a 4-digit year, the only year form
//! `chrono`'s RFC 3339 parser read. So `9999-12-31T23:59:59Z`, the usual
//! "no end" stand-in, round-trips. The engine is a civil date-time, not a
//! [`jiff::Timestamp`]: a `Timestamp` stops at `9999-12-30T22:00:00.999999999Z`
//! so that any offset still lands in year 9999, which would refuse the last
//! 26 hours of the range (and the first ones of year -9999).
//!
//! A text `chrono` read but this refuses: one whose UTC instant leaves the
//! range, as `9999-12-31T23:30:00-01:00` (`+10000-01-01T00:30:00Z`). `chrono`
//! held it but wrote it as `+10000-…`, which its own parser refused, so it
//! never round-tripped. Postgres `timestamptz` goes further than the range; a
//! stored value outside it is a decode error, not a clamp.
//!
//! # Arithmetic
//!
//! `+` and `-` with a [`jiff::SignedDuration`] or a [`std::time::Duration`]
//! saturate at [`DateTime::MIN`] and [`DateTime::MAX`]; the `checked_*`
//! methods return `None` instead. `a - b` is the [`jiff::SignedDuration`]
//! between them. There is no `Deref`: reach `jiff`'s API through
//! [`DateTime::to_civil_utc`] (always) or [`DateTime::to_timestamp`] (all but
//! the edge hours above).
//!
//! # Database support
//!
//! The `sqlx-postgres` feature adds the driver impls (`Type`, `Encode`,
//! `Decode`, `PgHasArrayType`) for `TIMESTAMPTZ`, the column type the
//! framework has always used; sqlx has no `jiff` support of its own. The
//! `rusqlite` feature stores RFC 3339 text with 6 fraction digits, the form the
//! embedded backend has always written. Neither is on by default.

mod arith;
mod format;
mod parse;
mod serde_impl;
mod unix;

#[cfg(feature = "rusqlite")]
mod rusqlite_impl;
#[cfg(feature = "sqlx-postgres")]
mod sqlx_impl;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_codecs;
#[cfg(test)]
mod tests_edges;
#[cfg(all(test, feature = "rusqlite"))]
mod tests_rusqlite;
#[cfg(all(test, feature = "sqlx-postgres"))]
mod tests_sqlx;

use core::fmt;
use core::str::FromStr;

/// An instant in UTC, with nanosecond precision. See the
/// [module documentation](self) for the wire form and the range.
///
/// The field is the UTC wall-clock reading; in UTC that order is time order,
/// so the derived `Ord` and `Hash` are the instant's.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DateTime(jiff::civil::DateTime);

/// A text that is not an RFC 3339 date-time with an offset, or is out of range.
#[derive(Debug, Clone)]
pub struct ParseDateTimeError(String);

impl fmt::Display for ParseDateTimeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid RFC 3339 date-time: {}", self.0)
    }
}

impl std::error::Error for ParseDateTimeError {}

impl DateTime {
    /// 1970-01-01T00:00:00Z, also the [`Default`].
    pub const UNIX_EPOCH: DateTime = DateTime(jiff::civil::datetime(1970, 1, 1, 0, 0, 0, 0));
    /// The earliest instant, `-9999-01-01T00:00:00Z`.
    pub const MIN: DateTime = DateTime(jiff::civil::DateTime::MIN);
    /// The latest instant, `9999-12-31T23:59:59.999999999Z`.
    pub const MAX: DateTime = DateTime(jiff::civil::DateTime::MAX);

    /// The current time from the system clock (the browser clock on
    /// `wasm32-unknown-unknown`).
    #[must_use]
    pub fn now() -> Self {
        Self::from_jiff(jiff::Timestamp::now())
    }

    /// The instant of a [`jiff::Timestamp`]; every one is in range.
    #[must_use]
    pub fn from_jiff(timestamp: jiff::Timestamp) -> Self {
        Self(jiff::tz::Offset::UTC.to_datetime(timestamp))
    }

    /// The instant whose UTC wall-clock reading is `civil`.
    #[must_use]
    pub const fn from_civil_utc(civil: jiff::civil::DateTime) -> Self {
        Self(civil)
    }

    /// The UTC wall-clock reading, for `jiff`'s calendar API (`strftime`,
    /// `date()`, rounding). Exact for every value.
    #[must_use]
    pub const fn to_civil_utc(self) -> jiff::civil::DateTime {
        self.0
    }

    /// The same instant as a [`jiff::Timestamp`], or `None` within about
    /// 26 hours of [`DateTime::MIN`] or [`DateTime::MAX`], where `Timestamp`'s
    /// range stops (see the [module documentation](self)).
    #[must_use]
    pub fn to_timestamp(self) -> Option<jiff::Timestamp> {
        jiff::tz::Offset::UTC.to_timestamp(self.0).ok()
    }

    /// Parse RFC 3339 with an offset; the same rule as [`FromStr`].
    pub fn parse_rfc3339(text: &str) -> Result<Self, ParseDateTimeError> {
        parse::parse_rfc3339(text)
            .map(Self)
            .map_err(ParseDateTimeError)
    }

    /// The wire form: RFC 3339, `Z`, 0, 3, 6 or 9 fraction digits.
    #[must_use]
    pub fn to_rfc3339(self) -> String {
        self.to_string()
    }

    /// The wire form with `+00:00` in place of `Z`: the text `chrono`'s
    /// `to_rfc3339()` returned, for a value that was stored or shown in that
    /// form (a replay-nonce record, `auth.session.requestTimestamp`).
    #[must_use]
    pub fn to_rfc3339_utc_offset(self) -> String {
        let mut text = self.to_string();
        text.pop();
        text.push_str("+00:00");
        text
    }

    /// RFC 3339 with exactly 6 fraction digits (truncated) and `Z`, the text
    /// the embedded (SQLite) backend stores.
    #[must_use]
    pub fn to_rfc3339_micros(self) -> String {
        let mut text = String::with_capacity(27);
        format::write_rfc3339(&mut text, self.0, format::Fraction::Micros)
            .expect("writing to a String cannot fail");
        text
    }
}

/// The wire form, as [`DateTime::to_rfc3339`].
impl fmt::Display for DateTime {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        format::write_rfc3339(formatter, self.0, format::Fraction::Auto)
    }
}

/// The wire form, as `chrono`'s `Debug` printed it.
impl fmt::Debug for DateTime {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, formatter)
    }
}

impl FromStr for DateTime {
    type Err = ParseDateTimeError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::parse_rfc3339(text)
    }
}

/// 1970-01-01T00:00:00Z, as `chrono`'s `Default` was.
impl Default for DateTime {
    fn default() -> Self {
        Self::UNIX_EPOCH
    }
}

impl From<jiff::Timestamp> for DateTime {
    fn from(timestamp: jiff::Timestamp) -> Self {
        Self::from_jiff(timestamp)
    }
}

/// A value within about 26 hours of [`DateTime::MIN`] or [`DateTime::MAX`] has
/// no `jiff::Timestamp`; see [`DateTime::to_timestamp`].
impl TryFrom<DateTime> for jiff::Timestamp {
    type Error = OutOfTimestampRange;

    fn try_from(value: DateTime) -> Result<Self, Self::Error> {
        value.to_timestamp().ok_or(OutOfTimestampRange(value))
    }
}

/// A [`DateTime`] that a [`jiff::Timestamp`] cannot hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutOfTimestampRange(pub DateTime);

impl fmt::Display for OutOfTimestampRange {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} is outside jiff::Timestamp's range", self.0)
    }
}

impl std::error::Error for OutOfTimestampRange {}
