//! The budget and the limits.

use crate::error::Refused;

/// Values one request message may stand for.
pub const REQUEST_VALUES: u64 = 1 << 20;
/// Values one block of a stream may stand for.
pub const BLOCK_VALUES: u64 = 1 << 20;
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

/// What a reader and a writer allow. The defaults are those of the format.
///
/// Every read and write function takes its own `Limits`, so each operation can
/// have its own: a server that lets one operation carry a long list passes a
/// larger `request_values` for that operation alone. A batch is one message, so
/// one `Limits` holds for all its groups.
///
/// The default budget lets a few bytes claim many values, and so much memory:
/// `request_values` is 1,048,576 and `answer_values` 4,194,304, and four bytes
/// can stand for that many. A server that wants less sets `request_values` for
/// the operations that need no long list.
///
/// The fields are private, so that a limit can be checked when it is made:
/// start from `Limits::default()` and change single values with the `with_*`
/// methods.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Limits {
    request_values: u64,
    answer_values: u64,
    block_values: u64,
    depth: u32,
    calls: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            request_values: REQUEST_VALUES,
            answer_values: ANSWER_VALUES,
            block_values: BLOCK_VALUES,
            depth: MAX_DEPTH,
            calls: MAX_CALLS,
        }
    }
}

impl Limits {
    /// Values a request, or a batch with all its groups, may stand for.
    pub fn request_values(&self) -> u64 {
        self.request_values
    }

    /// Values an answer, alone or for a batch, may stand for.
    pub fn answer_values(&self) -> u64 {
        self.answer_values
    }

    /// Values one block of a stream may stand for. A block carries answers, but
    /// its default is that of a request: each block can be read alone, and a
    /// stream is many of them.
    pub fn block_values(&self) -> u64 {
        self.block_values
    }

    /// Structs, selections and `Json` levels inside each other: at most 128.
    pub fn depth(&self) -> u32 {
        self.depth
    }

    /// Calls in a batch.
    pub fn calls(&self) -> u64 {
        self.calls
    }

    pub fn with_request_values(mut self, values: u64) -> Self {
        self.request_values = values;
        self
    }

    pub fn with_answer_values(mut self, values: u64) -> Self {
        self.answer_values = values;
        self
    }

    pub fn with_block_values(mut self, values: u64) -> Self {
        self.block_values = values;
        self
    }

    /// The depth is cut to 128 and not refused. Nothing that a peer of the format
    /// sends goes deeper, so a larger value only ever meant "allow more", and the
    /// recursion of the reader is sized for 128: with 1,000,000 a body of 337 KB
    /// would overflow the stack. Cutting loses nothing and leaves no error to handle.
    pub fn with_depth(mut self, depth: u32) -> Self {
        self.depth = depth.min(MAX_DEPTH);
        self
    }

    pub fn with_calls(mut self, calls: u64) -> Self {
        self.calls = calls;
        self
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
