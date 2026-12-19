//! The budget and the limits.

use crate::error::Refused;

/// Values one request message, or one stream block, may stand for.
pub const REQUEST_VALUES: u64 = 1 << 20;
/// Values one answer message may stand for.
pub const ANSWER_VALUES: u64 = 1 << 22;
/// Structs inside each other, selections inside each other, and arrays and
/// maps inside each other in `Json`.
pub const MAX_DEPTH: u32 = 128;
/// Calls in one batch.
pub const MAX_CALLS: u64 = 1000;
/// Digits after the point that both decimal backends hold.
pub const MAX_SCALE: u8 = 28;
/// The largest digits of a `Decimal`: 2^96 - 1.
pub const MAX_DIGITS: u128 = (1 << 96) - 1;

/// What a reader allows. The defaults are those of the format.
///
/// Every read function takes its own `Limits`, so each operation can have its
/// own: a server that lets one operation carry a long list passes a larger
/// `request_values` for that operation alone. A batch is one message, so one
/// `Limits` holds for all its groups.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Values a request, a batch with all its groups, or a block may stand for.
    pub request_values: u64,
    /// Values an answer, alone or for a batch, may stand for.
    pub answer_values: u64,
    /// Structs, selections and `Json` levels inside each other.
    pub depth: u32,
    /// Calls in a batch.
    pub calls: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            request_values: REQUEST_VALUES,
            answer_values: ANSWER_VALUES,
            depth: MAX_DEPTH,
            calls: MAX_CALLS,
        }
    }
}

/// The values one message may still stand for. Every body of the message
/// takes from the same one, and it is spent before memory is reserved for
/// what was counted.
#[derive(Debug)]
pub(crate) struct Budget {
    left: u64,
}

impl Budget {
    pub(crate) fn new(left: u64) -> Self {
        Self { left }
    }

    pub(crate) fn left(&self) -> u64 {
        self.left
    }

    pub(crate) fn spend(&mut self, n: u64) -> Result<(), Refused> {
        if n > self.left {
            return Err(Refused::too_large(
                "the message stands for more values than the limit allows",
            ));
        }
        self.left -= n;
        Ok(())
    }
}
