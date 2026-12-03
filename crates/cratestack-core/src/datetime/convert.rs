//! [`DateTime`] to and from `jiff`'s types. Every [`jiff::Timestamp`] is a
//! `DateTime`; the reverse fails within about 26 hours of [`DateTime::MIN`] and
//! [`DateTime::MAX`], where `Timestamp`'s range stops so that any offset still
//! lands in years -9999 to 9999.

use core::fmt;

use super::DateTime;

impl DateTime {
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
