//! The Postgres codec of `DateTime`. The compile-time half proves `Option`,
//! `Vec` and slices bind and decode; the rest pins the microsecond arithmetic
//! and the text format. The round trip through a real server is in
//! `cratestack-sqlx`'s PG tests.

use sqlx_core::decode::Decode;
use sqlx_core::encode::Encode;
use sqlx_core::types::Type;
use sqlx_postgres::types::Oid;
use sqlx_postgres::{PgHasArrayType, Postgres};

use super::DateTime;
use super::sqlx_impl::{from_postgres_micros, parse_postgres_text, to_postgres_micros};

fn assert_pg_scalar<T>()
where
    T: Type<Postgres> + for<'q> Encode<'q, Postgres> + for<'r> Decode<'r, Postgres>,
{
}

fn assert_pg_bindable<T>()
where
    T: Type<Postgres> + for<'q> Encode<'q, Postgres>,
{
}

#[test]
fn a_date_time_is_a_postgres_scalar_option_vec_and_slice() {
    assert_pg_scalar::<DateTime>();
    assert_pg_scalar::<Option<DateTime>>();
    assert_pg_scalar::<Vec<DateTime>>();
    assert_pg_bindable::<&DateTime>();
    assert_pg_bindable::<&[DateTime]>();
}

#[test]
fn the_postgres_type_is_timestamptz_and_its_array() {
    assert_eq!(
        <DateTime as Type<Postgres>>::type_info().oid(),
        Some(Oid(1184))
    );
    assert_eq!(
        <DateTime as PgHasArrayType>::array_type_info().oid(),
        Some(Oid(1185))
    );
    assert!(<DateTime as Type<Postgres>>::compatible(
        &sqlx_postgres::PgTypeInfo::with_oid(Oid(1184))
    ));
    assert!(!<DateTime as Type<Postgres>>::compatible(
        &sqlx_postgres::PgTypeInfo::with_oid(Oid(1114))
    ));
}

#[test]
fn the_binary_value_counts_microseconds_from_2000() {
    let epoch_2000 = DateTime::parse_rfc3339("2000-01-01T00:00:00Z").unwrap();
    assert_eq!(to_postgres_micros(epoch_2000), Some(0));
    assert_eq!(
        to_postgres_micros(DateTime::UNIX_EPOCH),
        Some(-946_684_800_000_000)
    );
    // Sub-microsecond nanoseconds go toward the past, as chrono's did.
    let late = DateTime::from_unix(946_684_800, 1_999).unwrap();
    assert_eq!(to_postgres_micros(late), Some(1));
    let early = DateTime::from_unix(946_684_799, 999_999_999).unwrap();
    assert_eq!(to_postgres_micros(early), Some(-1));

    for micros in [0, 1, -1, 820_000_000_123_456, -946_684_800_000_000] {
        let value = from_postgres_micros(micros).unwrap();
        assert_eq!(to_postgres_micros(value), Some(micros));
    }
    assert!(from_postgres_micros(i64::MAX).is_none());
}

#[test]
fn the_text_format_is_read_with_every_offset_shape() {
    let expected = DateTime::parse_rfc3339("2026-01-02T03:04:05.678Z").unwrap();
    for text in [
        "2026-01-02 03:04:05.678+00",
        "2026-01-02 03:04:05.678+00:00",
        "2026-01-02 05:34:05.678+02:30",
        "2026-01-02 05:34:05.678+02:30:00",
    ] {
        assert_eq!(parse_postgres_text(text).unwrap(), expected, "{text}");
    }
    assert!(parse_postgres_text("infinity").is_err());
}
