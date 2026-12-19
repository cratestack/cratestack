//! The range of `DateTime` and the choice between its two forms (section 6).

/// Days from 1970-01-01 to a date of the proleptic Gregorian calendar, for any
/// year.
const fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `-9999-01-01T00:00:00Z`.
const MIN_SECONDS: i64 = days(-9999, 1, 1) * 86_400;
/// `9999-12-31T23:59:59Z`; the nanoseconds may go up to 999,999,999.
const MAX_SECONDS: i64 = days(9999, 12, 31) * 86_400 + 86_399;

/// The microseconds that stand for "twelve more bytes follow".
pub(crate) const ESCAPE: u64 = (1 << 56) - 1;

/// Years -9999 to 9999, with nanoseconds below one second.
pub(crate) fn in_range(seconds: i64, nanos: u32) -> bool {
    nanos < 1_000_000_000
        && (MIN_SECONDS, 0) <= (seconds, nanos)
        && (seconds, nanos) <= (MAX_SECONDS, 999_999_999)
}

/// The whole microseconds since 1970 when the 7-byte form holds the time:
/// not before 1970, no sub-microsecond part, and not the escape.
pub(crate) fn short_micros(seconds: i64, nanos: u32) -> Option<u64> {
    if seconds < 0 || !nanos.is_multiple_of(1000) {
        return None;
    }
    let micros = u64::try_from(seconds).ok()?.checked_mul(1_000_000)? + u64::from(nanos / 1000);
    (micros < ESCAPE).then_some(micros)
}
