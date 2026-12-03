//! Both ends of the range, on every path a value takes: the text, the parser,
//! Unix time, JSON, CBOR, Postgres and SQLite. `chrono` read and wrote these
//! values, `9999-12-31T23:59:59Z` above all (the usual "no end" stand-in);
//! a `jiff::Timestamp` cannot hold them, which is why `DateTime` is a civil
//! date-time read in UTC.

use jiff::SignedDuration;

use super::DateTime;

/// `9999-12-31T23:59:59.999999999Z` in Unix seconds and nanoseconds.
const MAX_UNIX: (i64, u32) = (253_402_300_799, 999_999_999);
/// `-9999-01-01T00:00:00Z` in Unix seconds.
const MIN_UNIX: i64 = -377_705_116_800;

const MAX_TEXT: &str = "9999-12-31T23:59:59.999999999Z";
const MIN_TEXT: &str = "-9999-01-01T00:00:00Z";
const END_OF_TIME: &str = "9999-12-31T23:59:59Z";

#[test]
fn the_ends_are_the_last_and_first_4_digit_year_instants() {
    assert_eq!(DateTime::MAX.to_rfc3339(), MAX_TEXT);
    assert_eq!(DateTime::MIN.to_rfc3339(), MIN_TEXT);
    assert_eq!(
        DateTime::from_unix(MAX_UNIX.0, MAX_UNIX.1),
        Some(DateTime::MAX)
    );
    assert_eq!(DateTime::from_unix(MIN_UNIX, 0), Some(DateTime::MIN));
    assert_eq!(DateTime::MAX.unix_seconds(), MAX_UNIX.0);
    assert_eq!(DateTime::MAX.subsec_nanos(), MAX_UNIX.1);
    assert_eq!(DateTime::MIN.unix_seconds(), MIN_UNIX);
    assert_eq!(
        DateTime::MIN.unix_nanos(),
        i128::from(MIN_UNIX) * 1_000_000_000
    );
}

#[test]
fn one_step_past_either_end_is_refused() {
    assert!(DateTime::from_unix(MAX_UNIX.0 + 1, 0).is_none());
    assert!(DateTime::from_unix(MIN_UNIX - 1, 999_999_999).is_none());
    assert!(DateTime::from_unix_micros((MIN_UNIX - 1) * 1_000_000).is_none());
    assert!(
        DateTime::MAX
            .checked_add(SignedDuration::from_nanos(1))
            .is_none()
    );
    assert!(
        DateTime::MIN
            .checked_sub(SignedDuration::from_nanos(1))
            .is_none()
    );
}

#[test]
fn the_edge_texts_parse_back_with_any_offset_that_stays_in_range() {
    for (text, expected) in [
        (MAX_TEXT, DateTime::MAX),
        (MIN_TEXT, DateTime::MIN),
        ("9999-12-31T23:59:59.999999999+00:00", DateTime::MAX),
        ("9999-12-31 23:59:59.999999999z", DateTime::MAX),
        ("-9999-01-01T00:00:00+00:00", DateTime::MIN),
    ] {
        assert_eq!(DateTime::parse_rfc3339(text).unwrap(), expected, "{text}");
    }
    let end = DateTime::parse_rfc3339(END_OF_TIME).unwrap();
    assert_eq!(end.to_rfc3339(), END_OF_TIME);
    assert_eq!(end.unix_seconds(), MAX_UNIX.0);
}

#[test]
fn an_offset_that_leaves_the_range_is_refused() {
    // `+10000-01-01T00:30:00Z` and `-10000-12-31T23:30:00Z` in UTC.
    assert!(DateTime::parse_rfc3339("9999-12-31T23:30:00-01:00").is_err());
    assert!(DateTime::parse_rfc3339("-9999-01-01T00:30:00+01:00").is_err());
    // Year 0 moving back into year -1 stays in range, as it did for chrono.
    assert_eq!(
        DateTime::parse_rfc3339("0000-01-01T00:30:00+01:00")
            .unwrap()
            .to_rfc3339(),
        "-0001-12-31T23:30:00Z"
    );
}

#[test]
fn json_and_cbor_carry_both_ends() {
    for (value, text) in [(DateTime::MAX, MAX_TEXT), (DateTime::MIN, MIN_TEXT)] {
        let json = serde_json::to_string(&value).unwrap();
        assert_eq!(json, format!("\"{text}\""));
        assert_eq!(serde_json::from_str::<DateTime>(&json).unwrap(), value);

        let bytes = minicbor_serde::to_vec(value).unwrap();
        // Major type 3: 21 bytes fit the header (0x75); 30 take 0x78 and a length.
        let header: Vec<u8> = match u8::try_from(text.len()).unwrap() {
            short @ 0..=23 => vec![0x60 | short],
            long => vec![0x78, long],
        };
        assert_eq!(&bytes[..header.len()], header.as_slice(), "{text}");
        assert_eq!(&bytes[header.len()..], text.as_bytes());
        assert_eq!(
            minicbor_serde::from_slice::<DateTime>(&bytes).unwrap(),
            value
        );
    }
}

#[test]
fn a_jiff_timestamp_stops_short_of_both_ends() {
    assert_eq!(DateTime::MAX.to_timestamp(), None);
    assert_eq!(DateTime::MIN.to_timestamp(), None);
    assert!(jiff::Timestamp::try_from(DateTime::MAX).is_err());
    let last = DateTime::from_jiff(jiff::Timestamp::MAX);
    assert_eq!(last.to_rfc3339(), "9999-12-30T22:00:00.999999999Z");
    assert_eq!(last.to_timestamp(), Some(jiff::Timestamp::MAX));
    let first = DateTime::from_jiff(jiff::Timestamp::MIN);
    assert_eq!(first.to_timestamp(), Some(jiff::Timestamp::MIN));
    assert!(DateTime::MIN < first && last < DateTime::MAX);
}

#[test]
fn order_default_and_jiff_conversions() {
    assert!(DateTime::from_unix(1, 0).unwrap() < DateTime::from_unix(1, 1).unwrap());
    assert_eq!(DateTime::default(), DateTime::UNIX_EPOCH);
    let timestamp = jiff::Timestamp::try_from(DateTime::from_unix(5, 0).unwrap()).unwrap();
    assert_eq!(
        DateTime::from(timestamp),
        DateTime::from_unix(5, 0).unwrap()
    );
    assert_eq!(
        DateTime::from_jiff(timestamp).to_timestamp(),
        Some(timestamp)
    );
    let civil = DateTime::from_unix(5, 0).unwrap().to_civil_utc();
    assert_eq!(civil.to_string(), "1970-01-01T00:00:05");
    assert_eq!(
        DateTime::from_civil_utc(civil),
        DateTime::from_unix(5, 0).unwrap()
    );
}

#[test]
fn system_time_reaches_the_end_of_time() {
    use std::time::{Duration, SystemTime};
    let end = DateTime::parse_rfc3339(END_OF_TIME).unwrap();
    let system: SystemTime = end.into();
    assert_eq!(
        system.duration_since(SystemTime::UNIX_EPOCH).unwrap(),
        Duration::from_secs(253_402_300_799)
    );
    assert_eq!(DateTime::from(system), end);
}

#[cfg(feature = "sqlx-postgres")]
#[test]
fn postgres_binary_and_text_carry_both_ends() {
    use super::sqlx_impl::{from_postgres_micros, parse_postgres_text, to_postgres_micros};

    // Postgres keeps microseconds; the last one of year 9999 and the first of
    // year -9999 (`10000 BC` in Postgres, so its text form is not ISO).
    let last = DateTime::parse_rfc3339("9999-12-31T23:59:59.999999Z").unwrap();
    let micros = to_postgres_micros(last).unwrap();
    assert_eq!(micros, (MAX_UNIX.0 - 946_684_800) * 1_000_000 + 999_999);
    assert_eq!(from_postgres_micros(micros), Some(last));
    assert_eq!(to_postgres_micros(DateTime::MAX), Some(micros));
    let first = to_postgres_micros(DateTime::MIN).unwrap();
    assert_eq!(from_postgres_micros(first), Some(DateTime::MIN));
    assert_eq!(from_postgres_micros(micros + 1), None);
    assert_eq!(from_postgres_micros(first - 1), None);

    assert_eq!(
        parse_postgres_text("9999-12-31 23:59:59.999999+00").unwrap(),
        last
    );
    assert_eq!(
        parse_postgres_text("9999-12-31 23:59:59+00").unwrap(),
        DateTime::parse_rfc3339(END_OF_TIME).unwrap()
    );
}

#[cfg(feature = "rusqlite")]
#[test]
fn sqlite_text_carries_both_ends() {
    let connection = rusqlite::Connection::open_in_memory().unwrap();
    for (value, stored) in [
        (DateTime::MAX, "9999-12-31T23:59:59.999999Z"),
        (DateTime::MIN, "-9999-01-01T00:00:00.000000Z"),
    ] {
        let (text, back): (String, DateTime) = connection
            .query_row("SELECT ?1, ?1", (value,), |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!(text, stored);
        assert_eq!(back.to_rfc3339_micros(), stored);
    }
}
