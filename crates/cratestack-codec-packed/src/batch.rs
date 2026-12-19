//! Section 8: many calls in one body.
//!
//! ```text
//! batch = number of groups | group*
//! group = 8 bytes of digest | number of calls | length of the body | body
//! ```

mod answer;
mod read;
mod write;

pub use answer::{Outcome, read_batch_answer, write_batch_answer};
pub use read::{Group, read_batch};
pub use write::write_batch;

use crate::value::Value;

/// One call of a batch: its input, and its idempotency key if it has one.
///
/// A key is a Uuid (16 bytes on the wire, written here as lower-case text
/// with hyphens) or a text of 1 to 255 characters from space to `~` that
/// neither starts nor ends with a space. A text key that looks like a Uuid
/// is no text key: the writer sends it as a Uuid, and a reader refuses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub input: Value,
    pub key: Option<String>,
}

/// A text key: 1 to 255 characters from space to `~`, none of them a space at
/// an end (`parse_idempotency_key` takes the same).
pub(crate) fn is_text_key(s: &str) -> bool {
    let b = s.as_bytes();
    let (Some(first), Some(last)) = (b.first(), b.last()) else {
        return false;
    };
    b.len() <= 255 && b.iter().all(|c| (b' '..=b'~').contains(c)) && *first != b' ' && *last != b' '
}

/// The text of a Uuid, lower case with hyphens.
pub(crate) fn is_uuid_text(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_digit() || (b'a'..=b'f').contains(c),
        })
}

pub(crate) fn uuid_text(id: &[u8; 16]) -> String {
    let hex: String = id.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

pub(crate) fn uuid_bytes(text: &str) -> Option<[u8; 16]> {
    let hex: Vec<u8> = text.bytes().filter(|c| *c != b'-').collect();
    let mut out = [0u8; 16];
    for (i, pair) in hex.chunks(2).enumerate() {
        let digit = |c: u8| (c as char).to_digit(16);
        *out.get_mut(i)? =
            u8::try_from(digit(*pair.first()?)? * 16 + digit(*pair.get(1)?)?).ok()?;
    }
    Some(out)
}
