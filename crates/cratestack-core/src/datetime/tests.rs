//! The text, the parse rules, the Unix accessors and the arithmetic of
//! `DateTime`. The expected texts are what `chrono` 0.4.45 wrote for the same
//! instants (its `AutoSi` rule, read from its source; chrono is no longer in
//! the graph to compare against at run time).

use std::time::Duration;

use jiff::SignedDuration;

use super::DateTime;

/// `(seconds, nanos, chrono's serde text)`.
pub(super) const AUTO_SI: [(i64, u32, &str); 9] = [
    (1_767_323_045, 0, "2026-01-02T03:04:05Z"),
    (1_767_323_045, 120_000_000, "2026-01-02T03:04:05.120Z"),
    (1_767_323_045, 100_000_000, "2026-01-02T03:04:05.100Z"),
    (1_767_323_045, 123_000_000, "2026-01-02T03:04:05.123Z"),
    (1_767_323_045, 123_456_000, "2026-01-02T03:04:05.123456Z"),
    (1_767_323_045, 123_456_700, "2026-01-02T03:04:05.123456700Z"),
    (1_767_323_045, 123_456_789, "2026-01-02T03:04:05.123456789Z"),
    (-1, 500_000_000, "1969-12-31T23:59:59.500Z"),
    (0, 0, "1970-01-01T00:00:00Z"),
];

fn at(seconds: i64, nanos: u32) -> DateTime {
    DateTime::from_unix(seconds, nanos).unwrap()
}

#[test]
fn display_writes_chronos_auto_si_text() {
    for (seconds, nanos, text) in AUTO_SI {
        let value = at(seconds, nanos);
        assert_eq!(value.to_string(), text);
        assert_eq!(value.to_rfc3339(), text);
        assert_eq!(format!("{value:?}"), text);
    }
}

#[test]
fn the_offset_form_is_chronos_to_rfc3339() {
    assert_eq!(
        at(1_767_323_045, 120_000_000).to_rfc3339_utc_offset(),
        "2026-01-02T03:04:05.120+00:00"
    );
    assert_eq!(
        at(0, 0).to_rfc3339_utc_offset(),
        "1970-01-01T00:00:00+00:00"
    );
}

#[test]
fn the_storage_text_has_six_truncated_digits() {
    assert_eq!(
        at(1_767_323_045, 0).to_rfc3339_micros(),
        "2026-01-02T03:04:05.000000Z"
    );
    assert_eq!(
        at(1_767_323_045, 123_456_789).to_rfc3339_micros(),
        "2026-01-02T03:04:05.123456Z"
    );
    assert_eq!(
        at(-1, 999_999_999).to_rfc3339_micros(),
        "1969-12-31T23:59:59.999999Z"
    );
}

#[test]
fn the_ends_of_the_range_print() {
    assert_eq!(DateTime::MAX.to_rfc3339().get(..4), Some("9999"));
    assert!(DateTime::MIN.to_rfc3339().starts_with("-9999-"));
}

#[test]
fn every_written_text_parses_back_to_the_same_instant() {
    for (seconds, nanos, text) in AUTO_SI {
        assert_eq!(
            text.parse::<DateTime>().unwrap(),
            at(seconds, nanos),
            "{text}"
        );
    }
}

#[test]
fn parsing_accepts_what_chrono_accepted() {
    let expected = at(1_767_323_045, 120_000_000);
    for text in [
        "2026-01-02T03:04:05.12Z",
        "2026-01-02T03:04:05.120000Z",
        "2026-01-02t03:04:05.120z",
        "2026-01-02 03:04:05.120Z",
        "2026-01-02T03:04:05.120+00:00",
        "2026-01-02T05:04:05.120+02:00",
        "2026-01-01T22:04:05.120-05:00",
        "2026-01-02T03:04:05.120000000999Z",
        "2026-01-02T03:04:05.12-00:00",
    ] {
        assert_eq!(DateTime::parse_rfc3339(text).unwrap(), expected, "{text}");
    }
}

#[test]
fn parsing_refuses_what_chrono_refused() {
    for text in [
        "2026-01-02T03:04:05",
        "2026-01-02",
        "yesterday",
        "",
        "1767323045",
        "2026-01-02Z",
        "2026-01-02T03:04:05+24:00",
        "2026-01-02T03:04:05-25:00",
        "2026-01-02T03:04:05+02:60",
        "2026-01-02T03:04:05Z[Europe/Paris]",
        "2026-02-30T03:04:05Z",
        "2026-01-02T25:04:05Z",
    ] {
        assert!(DateTime::parse_rfc3339(text).is_err(), "{text}");
    }
}

#[test]
fn unix_accessors_round_toward_the_past_like_chrono() {
    let before_epoch = at(-1, 500_000_000);
    assert_eq!(before_epoch.unix_seconds(), -1);
    assert_eq!(before_epoch.unix_millis(), -500);
    assert_eq!(before_epoch.unix_micros(), -500_000);
    assert_eq!(before_epoch.subsec_nanos(), 500_000_000);

    let tiny = at(-1, 999_999_999);
    assert_eq!(tiny.unix_millis(), -1);
    assert_eq!(tiny.unix_micros(), -1);

    let after = at(1_767_323_045, 123_456_789);
    assert_eq!(after.unix_seconds(), 1_767_323_045);
    assert_eq!(after.unix_millis(), 1_767_323_045_123);
    assert_eq!(after.subsec_nanos(), 123_456_789);
}

#[test]
fn constructors_refuse_out_of_range_input() {
    assert!(DateTime::from_unix(0, 1_000_000_000).is_none());
    assert!(DateTime::from_unix(i64::MAX, 0).is_none());
    assert!(DateTime::from_unix_seconds(i64::MIN).is_none());
    assert_eq!(DateTime::from_unix_millis(1_500), Some(at(1, 500_000_000)));
    assert_eq!(DateTime::from_unix_micros(-1), Some(at(-1, 999_999_000)));
}

#[test]
fn operators_add_subtract_and_saturate() {
    let start = at(100, 0);
    assert_eq!(start + SignedDuration::from_secs(60), at(160, 0));
    assert_eq!(start - SignedDuration::from_secs(60), at(40, 0));
    assert_eq!(start + Duration::from_millis(1_500), at(101, 500_000_000));
    assert_eq!(start - Duration::from_secs(101), at(-1, 0));
    assert_eq!(at(160, 0) - start, SignedDuration::from_secs(60));
    assert_eq!(start - at(160, 0), SignedDuration::from_secs(-60));

    assert_eq!(DateTime::MAX + SignedDuration::from_secs(1), DateTime::MAX);
    assert_eq!(DateTime::MIN - Duration::from_secs(1), DateTime::MIN);
    assert_eq!(DateTime::MAX - SignedDuration::from_secs(-1), DateTime::MAX);
    assert!(
        DateTime::MAX
            .checked_add(SignedDuration::from_secs(1))
            .is_none()
    );

    let mut moving = start;
    moving += Duration::from_secs(1);
    moving -= SignedDuration::from_secs(2);
    assert_eq!(moving, at(99, 0));
}

#[test]
fn order_default_and_jiff_conversions() {
    assert!(at(1, 0) < at(1, 1));
    assert_eq!(DateTime::default(), DateTime::UNIX_EPOCH);
    let timestamp = jiff::Timestamp::try_from(at(5, 0)).unwrap();
    assert_eq!(DateTime::from(timestamp), at(5, 0));
    assert_eq!(
        DateTime::from_jiff(timestamp).to_timestamp(),
        Some(timestamp)
    );
    let civil = at(5, 0).to_civil_utc();
    assert_eq!(civil.to_string(), "1970-01-01T00:00:05");
    assert_eq!(DateTime::from_civil_utc(civil), at(5, 0));
}

#[test]
fn system_time_converts_both_ways() {
    use std::time::SystemTime;
    for value in [
        at(1_767_323_045, 123_456_789),
        at(-1, 500_000_000),
        at(0, 0),
    ] {
        let system: SystemTime = value.into();
        assert_eq!(DateTime::from(system), value);
    }
    let far = SystemTime::UNIX_EPOCH + Duration::from_secs(400_000_000_000);
    assert_eq!(DateTime::from(far), DateTime::MAX);
}
