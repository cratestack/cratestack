//! `Serialize` and `Deserialize` for [`DateTime`]: the RFC 3339 text `chrono`
//! wrote, on every format.
//!
//! There is no `is_human_readable()` branch, as there was none in `chrono`: a
//! value that crosses `serde_json::Value` on its way to CBOR keeps the one form
//! it started with. `Deserialize` asks for a string with `deserialize_str`, so
//! a JSON number or a CBOR integer or tag is refused before the visitor runs.

use core::fmt;

use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::DateTime;

/// How much of a refused string an error message may repeat.
const EXCERPT_CHARS: usize = 40;

impl Serialize for DateTime {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for DateTime {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_str(DateTimeVisitor)
    }
}

struct DateTimeVisitor;

impl Visitor<'_> for DateTimeVisitor {
    type Value = DateTime;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("an RFC 3339 date-time with an offset, e.g. \"2026-01-02T03:04:05Z\"")
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<DateTime, E> {
        DateTime::parse_rfc3339(text)
            .map_err(|error| E::custom(format_args!("`{}`: {error}", Excerpt(text))))
    }
}

/// `text`, cut to [`EXCERPT_CHARS`] characters with an ellipsis when longer.
struct Excerpt<'a>(&'a str);

impl fmt::Display for Excerpt<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0.char_indices().nth(EXCERPT_CHARS) {
            Some((end, _)) => write!(formatter, "{}...", &self.0[..end]),
            None => formatter.write_str(self.0),
        }
    }
}
