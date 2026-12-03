//! Arithmetic on [`DateTime`]: checked methods, and operators that saturate at
//! [`DateTime::MIN`] / [`DateTime::MAX`] rather than panic (`chrono`'s
//! operators panicked on overflow).

use core::ops::{Add, AddAssign, Sub, SubAssign};
use std::time::Duration;

use jiff::SignedDuration;

use super::DateTime;

impl DateTime {
    /// `self + duration`, or `None` out of range.
    #[must_use]
    pub fn checked_add(self, duration: SignedDuration) -> Option<Self> {
        self.0.checked_add(duration).ok().map(Self)
    }

    /// `self - duration`, or `None` out of range.
    #[must_use]
    pub fn checked_sub(self, duration: SignedDuration) -> Option<Self> {
        self.0.checked_sub(duration).ok().map(Self)
    }

    /// The signed time from `earlier` to `self`: negative when `earlier` is
    /// later. The same value as `self - earlier`.
    #[must_use]
    pub fn duration_since(self, earlier: Self) -> SignedDuration {
        self.0.duration_since(earlier.0)
    }
}

fn saturate(result: Option<DateTime>, toward_future: bool) -> DateTime {
    result.unwrap_or(if toward_future {
        DateTime::MAX
    } else {
        DateTime::MIN
    })
}

impl Add<SignedDuration> for DateTime {
    type Output = DateTime;

    fn add(self, duration: SignedDuration) -> DateTime {
        saturate(self.checked_add(duration), !duration.is_negative())
    }
}

impl Sub<SignedDuration> for DateTime {
    type Output = DateTime;

    fn sub(self, duration: SignedDuration) -> DateTime {
        saturate(self.checked_sub(duration), duration.is_negative())
    }
}

impl Add<Duration> for DateTime {
    type Output = DateTime;

    fn add(self, duration: Duration) -> DateTime {
        saturate(self.0.checked_add(duration).ok().map(Self), true)
    }
}

impl Sub<Duration> for DateTime {
    type Output = DateTime;

    fn sub(self, duration: Duration) -> DateTime {
        saturate(self.0.checked_sub(duration).ok().map(Self), false)
    }
}

impl Sub<DateTime> for DateTime {
    type Output = SignedDuration;

    fn sub(self, earlier: DateTime) -> SignedDuration {
        self.duration_since(earlier)
    }
}

impl AddAssign<SignedDuration> for DateTime {
    fn add_assign(&mut self, duration: SignedDuration) {
        *self = *self + duration;
    }
}

impl SubAssign<SignedDuration> for DateTime {
    fn sub_assign(&mut self, duration: SignedDuration) {
        *self = *self - duration;
    }
}

impl AddAssign<Duration> for DateTime {
    fn add_assign(&mut self, duration: Duration) {
        *self = *self + duration;
    }
}

impl SubAssign<Duration> for DateTime {
    fn sub_assign(&mut self, duration: Duration) {
        *self = *self - duration;
    }
}
