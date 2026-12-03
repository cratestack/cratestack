//! Postgres driver impls for [`DateTime`], behind the `sqlx-postgres` feature.
//!
//! sqlx 0.9 has a `chrono` and a `time` feature but no `jiff` one
//! (*verified 2026-12-03*, `sqlx-postgres-0.9.0/Cargo.toml`, `[features]`), so
//! the codec is written here, the way sqlx's own `chrono` codec does it
//! (`sqlx-postgres-0.9.0/src/types/chrono/datetime.rs`): a `TIMESTAMPTZ` is an
//! `i64` of microseconds since 2000-01-01T00:00:00Z in the binary format, and
//! `2026-01-02 03:04:05.678+00` in the text format. The column type and the
//! bytes are the ones `chrono::DateTime<Utc>` bound, so existing tables keep
//! working. Nanoseconds below a microsecond are dropped toward the past, as
//! `chrono`'s `num_microseconds` did.
//!
//! They live here, not in `cratestack-sqlx`, because of the orphan rule (the
//! same reason as `BigInt`'s).

use sqlx_core::decode::Decode;
use sqlx_core::encode::{Encode, IsNull};
use sqlx_core::error::BoxDynError;
use sqlx_core::types::Type;
use sqlx_postgres::types::Oid;
use sqlx_postgres::{
    PgArgumentBuffer, PgHasArrayType, PgTypeInfo, PgValueFormat, PgValueRef, Postgres,
};

use super::DateTime;

/// `timestamptz` and `_timestamptz` in `pg_type`. Builtin OIDs are fixed.
const TIMESTAMPTZ_OID: Oid = Oid(1184);
const TIMESTAMPTZ_ARRAY_OID: Oid = Oid(1185);

/// 2000-01-01T00:00:00Z, Postgres's epoch, in Unix microseconds.
const POSTGRES_EPOCH_UNIX_MICROS: i64 = 946_684_800_000_000;

impl Type<Postgres> for DateTime {
    fn type_info() -> PgTypeInfo {
        PgTypeInfo::with_oid(TIMESTAMPTZ_OID)
    }

    fn compatible(ty: &PgTypeInfo) -> bool {
        ty.oid() == Some(TIMESTAMPTZ_OID)
    }
}

impl PgHasArrayType for DateTime {
    fn array_type_info() -> PgTypeInfo {
        PgTypeInfo::with_oid(TIMESTAMPTZ_ARRAY_OID)
    }

    fn array_compatible(ty: &PgTypeInfo) -> bool {
        ty.oid() == Some(TIMESTAMPTZ_ARRAY_OID)
    }
}

impl Encode<'_, Postgres> for DateTime {
    fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
        let micros = to_postgres_micros(*self)
            .ok_or_else(|| format!("DateTime out of range for Postgres: {self}"))?;
        <i64 as Encode<'_, Postgres>>::encode_by_ref(&micros, buf)
    }

    fn size_hint(&self) -> usize {
        size_of::<i64>()
    }
}

impl Decode<'_, Postgres> for DateTime {
    fn decode(value: PgValueRef<'_>) -> Result<Self, BoxDynError> {
        match value.format() {
            PgValueFormat::Binary => {
                let micros = <i64 as Decode<'_, Postgres>>::decode(value)?;
                from_postgres_micros(micros).ok_or_else(|| {
                    format!("timestamptz out of DateTime's range: {micros} µs after 2000").into()
                })
            }
            PgValueFormat::Text => parse_postgres_text(value.as_str()?),
        }
    }
}

pub(super) fn to_postgres_micros(value: DateTime) -> Option<i64> {
    value.unix_micros().checked_sub(POSTGRES_EPOCH_UNIX_MICROS)
}

pub(super) fn from_postgres_micros(micros: i64) -> Option<DateTime> {
    DateTime::from_unix_micros(micros.checked_add(POSTGRES_EPOCH_UNIX_MICROS)?)
}

/// Postgres's text output in the ISO `DateStyle` sqlx sets: a space between
/// date and time, and an offset of `+HH`, `+HH:MM` or `+HH:MM:SS`. `jiff`
/// reads all three; `infinity` and BC dates are refused.
pub(super) fn parse_postgres_text(text: &str) -> Result<DateTime, BoxDynError> {
    DateTime::parse_rfc3339(text).map_err(Into::into)
}
