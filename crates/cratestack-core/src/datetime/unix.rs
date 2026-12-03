//! [`DateTime`] to and from Unix time and [`SystemTime`].
//!
//! The accessors round toward the past, before 1970 too, as `chrono`'s
//! `timestamp*()` did; `jiff`'s own `as_millisecond` and friends round toward
//! zero, which differs for an instant before 1970 with a fraction.

use std::time::{Duration, SystemTime};

use jiff::SignedDuration;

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
        // `nanos` is under 10^9, so it fits an i32 and never carries.
        let nanos = i32::try_from(nanos).ok()?;
        Self::after_epoch(SignedDuration::new(seconds, nanos))
    }

    /// Whole seconds since the Unix epoch; `None` out of range.
    #[must_use]
    pub fn from_unix_seconds(seconds: i64) -> Option<Self> {
        Self::after_epoch(SignedDuration::from_secs(seconds))
    }

    /// Milliseconds since the Unix epoch; `None` out of range.
    #[must_use]
    pub fn from_unix_millis(millis: i64) -> Option<Self> {
        Self::after_epoch(SignedDuration::from_millis(millis))
    }

    /// Microseconds since the Unix epoch; `None` out of range.
    #[must_use]
    pub fn from_unix_micros(micros: i64) -> Option<Self> {
        Self::after_epoch(SignedDuration::from_micros(micros))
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
        let nanos = self.unix_nanos().rem_euclid(NANOS_PER_SECOND);
        u32::try_from(nanos).unwrap_or_default()
    }

    /// Nanoseconds since the Unix epoch, negative before 1970. Exact for every
    /// value: the range is about ±3.2e20 ns.
    #[must_use]
    pub fn unix_nanos(self) -> i128 {
        self.0.duration_since(Self::UNIX_EPOCH.0).as_nanos()
    }

    fn after_epoch(duration: SignedDuration) -> Option<Self> {
        Self::UNIX_EPOCH.0.checked_add(duration).ok().map(Self)
    }

    fn floor_div(self, divisor: i128) -> i64 {
        // The range is about ±3.2e20 ns, so every quotient fits an i64.
        i64::try_from(self.unix_nanos().div_euclid(divisor)).unwrap_or_default()
    }
}

/// Saturates at [`DateTime::MIN`] / [`DateTime::MAX`] for a `SystemTime`
/// outside `DateTime`'s range (`chrono`'s conversion panicked there).
impl From<SystemTime> for DateTime {
    fn from(time: SystemTime) -> Self {
        let converted = match time.duration_since(SystemTime::UNIX_EPOCH) {
            Ok(after) => DateTime::UNIX_EPOCH.0.checked_add(after),
            Err(before) => DateTime::UNIX_EPOCH.0.checked_sub(before.duration()),
        };
        match (converted, time >= SystemTime::UNIX_EPOCH) {
            (Ok(civil), _) => DateTime(civil),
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
        let nanos = value.unix_nanos();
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
