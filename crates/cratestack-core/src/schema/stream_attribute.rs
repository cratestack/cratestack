//! The procedure attribute `@stream` and its one argument, `resumable`
//! (ADR 0006 §6, cratestack#1019).
//!
//! `@stream` opts a list-returning procedure into item-by-item delivery.
//! `@stream(resumable)` additionally promises that the producer can restart
//! from a cursor, so a signed stream (chain mode) may carry that cursor in
//! its checkpoints and the server may accept one back in
//! `Cratestack-Resume`. The set of arguments is closed: `checkpoint: N` is
//! planned (ADR Q3) and refused until it exists. One reader for every
//! consumer: the parser validates with [`parse_stream_attribute`], the macros
//! and the generated `RESUMABLE_STREAMS` table read [`Procedure::is_stream`]
//! and [`Procedure::is_resumable_stream`].

use super::{Attribute, Procedure};

/// The attribute's name.
pub const STREAM_ATTRIBUTE: &str = "@stream";

/// The request header that resumes a signed stream: the base64url (no
/// padding) of the last checkpoint the client verified.
pub const RESUME_HEADER: &str = "Cratestack-Resume";

/// What `@stream(..)` says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamOptions {
    /// `@stream(resumable)`.
    pub resumable: bool,
}

/// Whether `attribute` is an `@stream` (whatever its argument).
pub fn is_stream_attribute(attribute: &Attribute) -> bool {
    attribute
        .raw
        .trim()
        .strip_prefix(STREAM_ATTRIBUTE)
        .is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
}

/// Reads a whole `@stream` or `@stream(..)` attribute.
pub fn parse_stream_attribute(raw: &str) -> Result<StreamOptions, String> {
    let rest = raw
        .trim()
        .strip_prefix(STREAM_ATTRIBUTE)
        .ok_or_else(|| "not a `@stream` attribute".to_owned())?;
    if rest.is_empty() {
        return Ok(StreamOptions { resumable: false });
    }
    let inner = rest
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'))
        .ok_or_else(|| "`@stream` takes `(resumable)` or nothing".to_owned())?;
    match inner.trim() {
        "resumable" => Ok(StreamOptions { resumable: true }),
        other if other.starts_with("checkpoint") => Err(
            "`@stream(checkpoint: ..)` is planned (ADR 0006 Q3) and not supported yet; \
             `@stream(resumable)` is the only argument"
                .to_owned(),
        ),
        other => Err(format!(
            "`@stream({other})` is not a stream option: write `@stream` or `@stream(resumable)`"
        )),
    }
}

impl Procedure {
    /// The procedure declares `@stream`, with or without an argument.
    pub fn is_stream(&self) -> bool {
        self.attributes.iter().any(is_stream_attribute)
    }

    /// The procedure declares `@stream(resumable)`.
    pub fn is_resumable_stream(&self) -> bool {
        self.attributes
            .iter()
            .filter(|attribute| is_stream_attribute(attribute))
            .any(|attribute| parse_stream_attribute(&attribute.raw).is_ok_and(|o| o.resumable))
    }
}

/// What the generated `RESUMABLE_STREAMS` table holds: the op key of every
/// `@stream(resumable)` procedure, keyed like [`crate::OpContracts`]. An op
/// that is not listed is not resumable, and a consumer that finds no row
/// must refuse `Cratestack-Resume` (fail closed). Look a route up with
/// [`crate::is_resumable_stream`].
pub type ResumableStreams = &'static [&'static str];

#[cfg(test)]
#[path = "stream_attribute_tests.rs"]
mod tests;
