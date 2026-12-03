//! [`DateTime`] to and from Unix time and [`SystemTime`].
//!
//! The accessors round toward the past, before 1970 too, as `chrono`'s
//! `timestamp*()` did; `jiff`'s own `as_millisecond` and friends round toward
//! zero, which differs for an instant before 1970 with a fraction.

use std::time::{Duration, SystemTime};

use super::DateTime;

const NANOS_PER_SECOND: i128 = 1_000_000_000;

impl DateTime {
    /// `seconds` since the Unix epoch plus `nanos` (`0..1_000_000_000`), as
    /// `chrono`'s `DateTime::from_timestamp` took them; `None` out of range.
    #[must_use]
    pub fn from_unix(seconds: i64, nanos: u32) -> Option<Self> {
        if i128::from(nanos) >= NANOS_PER_SECOND {
            return None;
        }
        let total = i128::from(seconds) * NANOS_PER_SECOND + i128::from(nanos);
        jiff::Timestamp::from_nanosecond(total).ok().map(Self)
    }

    /// Whole seconds since the Unix epoch; `None` out of range.
    #[must_use]
    pub fn from_unix_seconds(seconds: i64) -> Option<Self> {
        jiff::Timestamp::from_second(seconds).ok().map(Self)
    }

    /// Milliseconds since the Unix epoch; `None` out of range.
    #[must_use]
    pub fn from_unix_millis(millis: i64) -> Option<Self> {
        jiff::Timestamp::from_millisecond(millis).ok().map(Self)
    }

    /// Microseconds since the Unix epoch; `None` out of range.
    #[must_use]
    pub fn from_unix_micros(micros: i64) -> Option<Self> {
        jiff::Timestamp::from_microsecond(micros).ok().map(Self)
    }

    /// Seconds since the Unix epoch, rounded toward the past (before 1970 too),
    /// as `chrono`'s `timestamp()` was.
    #[must_use]
    pub fn unix_seconds(self) -> i64 {
        self.floor_div(NANOS_PER_SECOND)
    }

    /// Milliseconds since the Unix epoch, rounded toward the past, as
    /// `chrono`'s `timestamp_millis()` was.
    #[must_use]
    pub fn unix_millis(self) -> i64 {
        self.floor_div(1_000_000)
    }

    /// Microseconds since the Unix epoch, rounded toward the past, as
    /// `chrono`'s `timestamp_micros()` was.
    #[must_use]
    pub fn unix_micros(self) -> i64 {
        self.floor_div(1_000)
    }

    /// The nanoseconds past [`DateTime::unix_seconds`], always `0..1_000_000_000`.
    #[must_use]
    pub fn subsec_nanos(self) -> u32 {
        let nanos = self.0.as_nanosecond().rem_euclid(NANOS_PER_SECOND);
        u32::try_from(nanos).unwrap_or_default()
    }

    fn floor_div(self, divisor: i128) -> i64 {
        // jiff's range is about ±3.2e20 ns, so every quotient fits an i64.
        i64::try_from(self.0.as_nanosecond().div_euclid(divisor)).unwrap_or_default()
    }
}

/// Saturates at [`DateTime::MIN`] / [`DateTime::MAX`] for a `SystemTime`
/// outside `DateTime`'s range (`chrono`'s conversion panicked there).
impl From<SystemTime> for DateTime {
    fn from(time: SystemTime) -> Self {
        let converted = match time.duration_since(SystemTime::UNIX_EPOCH) {
            Ok(after) => DateTime::UNIX_EPOCH.to_jiff().checked_add(after),
            Err(before) => DateTime::UNIX_EPOCH
                .to_jiff()
                .checked_sub(before.duration()),
        };
        match (converted, time >= SystemTime::UNIX_EPOCH) {
            (Ok(timestamp), _) => DateTime(timestamp),
            (Err(_), true) => DateTime::MAX,
            (Err(_), false) => DateTime::MIN,
        }
    }
}

/// Exact wherever `SystemTime` spans `DateTime`'s whole range (Unix, macOS,
/// WASM). Where it does not (Windows begins in 1601), an instant it cannot
/// hold becomes the Unix epoch rather than a panic.
impl From<DateTime> for SystemTime {
    fn from(value: DateTime) -> Self {
        let nanos = value.0.as_nanosecond();
        let whole = NANOS_PER_SECOND.unsigned_abs();
        let magnitude = Duration::new(
            u64::try_from(nanos.unsigned_abs() / whole).unwrap_or(u64::MAX),
            u32::try_from(nanos.unsigned_abs() % whole).unwrap_or_default(),
        );
        let converted = if nanos >= 0 {
            SystemTime::UNIX_EPOCH.checked_add(magnitude)
        } else {
            SystemTime::UNIX_EPOCH.checked_sub(magnitude)
        };
        converted.unwrap_or(SystemTime::UNIX_EPOCH)
    }
}
