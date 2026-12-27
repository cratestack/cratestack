//! The scalars that are texts in named CBOR: to their values and back.

use cratestack_codec_packed::{Decimal, Value};
use cratestack_core::{CratestackError, DateTime};

use super::fail;

pub(super) fn date_time(text: &str) -> Result<Value, CratestackError> {
    let at = DateTime::parse_rfc3339(text).map_err(|_| fail("not an RFC 3339 DateTime"))?;
    Ok(Value::DateTime {
        seconds: at.unix_seconds(),
        nanos: at.subsec_nanos(),
    })
}

pub(super) fn date_time_text(seconds: i64, nanos: u32) -> Result<String, CratestackError> {
    DateTime::from_unix(seconds, nanos)
        .map(DateTime::to_rfc3339)
        .ok_or_else(|| fail("a DateTime out of range"))
}

/// Hyphenated or simple, as `uuid` reads it.
pub(super) fn uuid(text: &str) -> Result<[u8; 16], CratestackError> {
    let bad = || fail("not a Uuid");
    let digits: Vec<u8> = match text.len() {
        32 => text.bytes().collect(),
        36 if [8, 13, 18, 23].iter().all(|i| text.as_bytes()[*i] == b'-') => {
            text.bytes().filter(|b| *b != b'-').collect()
        }
        _ => return Err(bad()),
    };
    let mut out = [0; 16];
    if digits.len() != 32 {
        return Err(bad());
    }
    for (byte, pair) in out.iter_mut().zip(digits.as_chunks::<2>().0) {
        let nibble = |b: u8| (b as char).to_digit(16).ok_or_else(bad);
        *byte = (nibble(pair[0])? * 16 + nibble(pair[1])?) as u8;
    }
    Ok(out)
}

pub(super) fn uuid_text(id: [u8; 16]) -> String {
    let hex: String = id.iter().map(|b| format!("{b:02x}")).collect();
    [
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..],
    ]
    .join("-")
}

/// A decimal text, with or without an exponent. The digits after the point
/// are kept: `1.0` and `1.00` are two values.
pub(super) fn decimal(text: &str) -> Result<Decimal, CratestackError> {
    let bad = || fail("a Decimal that packed cannot hold");
    let (number, exponent) = match text.split_once(['e', 'E']) {
        Some((number, exponent)) => (number, exponent.parse::<i32>().map_err(|_| bad())?),
        None => (text, 0),
    };
    let (negative, number) = match number.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, number.strip_prefix('+').unwrap_or(number)),
    };
    let (whole, after) = number.split_once('.').unwrap_or((number, ""));
    let digits = [whole, after].concat();
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad());
    }
    let mut value: i128 = digits.parse().map_err(|_| bad())?;
    let mut scale = i32::try_from(after.len()).map_err(|_| bad())? - exponent.clamp(-64, 64);
    while scale < 0 {
        value = value.checked_mul(10).ok_or_else(bad)?;
        scale += 1;
    }
    Ok(Decimal {
        digits: if negative { -value } else { value },
        scale: u8::try_from(scale).map_err(|_| bad())?,
    })
}

pub(super) fn decimal_text(value: &Decimal) -> String {
    let scale = usize::from(value.scale);
    let digits = format!(
        "{:0>width$}",
        value.digits.unsigned_abs(),
        width = scale + 1
    );
    let (whole, after) = digits.split_at(digits.len() - scale);
    let sign = if value.digits < 0 { "-" } else { "" };
    let point = if scale == 0 { "" } else { "." };
    format!("{sign}{whole}{point}{after}")
}
