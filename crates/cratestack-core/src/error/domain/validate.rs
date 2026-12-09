//! What a [`DomainError`](super::DomainError) refuses at construction.

use super::{DOMAIN_ERROR_HEADER, MAX_DOMAIN_ERROR_BODY_BYTES};

/// Why [`DomainError::new`](super::DomainError::new) or
/// [`DomainError::with_header`](super::DomainError::with_header) refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum DomainErrorInvalid {
    /// The status is not a 4xx or 5xx.
    #[error("domain error status {0} is not a 4xx or 5xx")]
    Status(u16),
    /// The code is empty, longer than 128 characters, or has a character
    /// other than `A-Z a-z 0-9 _ . : -`.
    #[error("domain error code must be 1 to 128 characters of A-Z a-z 0-9 _ . : -")]
    Code,
    /// The content type is not a printable-ASCII `type/subtype`.
    #[error("domain error content type must be a printable-ASCII media type")]
    ContentType,
    /// The body is larger than [`MAX_DOMAIN_ERROR_BODY_BYTES`].
    #[error("domain error body exceeds {limit} bytes")]
    BodyTooLarge { limit: usize },
    /// The body is not UTF-8.
    #[error("domain error body is not UTF-8")]
    BodyNotUtf8,
    /// The header is reserved, or its name or value is not valid.
    #[error("domain error header `{0}` is reserved or invalid")]
    Header(String),
}

/// Headers a domain error cannot set: the framing CrateStack owns, the
/// hop-by-hop ones, and its own marker.
const RESERVED_HEADERS: [&str; 10] = [
    "content-type",
    "content-length",
    "transfer-encoding",
    "connection",
    "keep-alive",
    "upgrade",
    "te",
    "trailer",
    "proxy-connection",
    DOMAIN_ERROR_HEADER,
];

pub(super) fn status(status: u16) -> Result<(), DomainErrorInvalid> {
    if (400..=599).contains(&status) {
        Ok(())
    } else {
        Err(DomainErrorInvalid::Status(status))
    }
}

pub(crate) fn is_code(code: &str) -> bool {
    (1..=128).contains(&code.len())
        && code
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_.:-".contains(&byte))
}

pub(super) fn code(code: &str) -> Result<(), DomainErrorInvalid> {
    is_code(code).then_some(()).ok_or(DomainErrorInvalid::Code)
}

pub(super) fn content_type(content_type: &str) -> Result<(), DomainErrorInvalid> {
    let printable = content_type
        .bytes()
        .all(|byte| (b' '..=b'~').contains(&byte));
    let shaped = content_type
        .split(';')
        .next()
        .and_then(|essence| essence.trim().split_once('/'))
        .is_some_and(|(kind, sub)| !kind.is_empty() && !sub.is_empty());
    if printable && shaped && content_type.len() <= 255 {
        Ok(())
    } else {
        Err(DomainErrorInvalid::ContentType)
    }
}

pub(super) fn body(body: Vec<u8>) -> Result<String, DomainErrorInvalid> {
    if body.len() > MAX_DOMAIN_ERROR_BODY_BYTES {
        return Err(DomainErrorInvalid::BodyTooLarge {
            limit: MAX_DOMAIN_ERROR_BODY_BYTES,
        });
    }
    String::from_utf8(body).map_err(|_| DomainErrorInvalid::BodyNotUtf8)
}

pub(super) fn header(name: &str, value: String) -> Result<(String, String), DomainErrorInvalid> {
    let refused = || DomainErrorInvalid::Header(name.to_owned());
    let parsed = http::HeaderName::from_bytes(name.as_bytes()).map_err(|_| refused())?;
    let lowered = parsed.as_str().to_owned();
    let printable = value
        .bytes()
        .all(|byte| byte == b'\t' || (b' '..=b'~').contains(&byte));
    if RESERVED_HEADERS.contains(&lowered.as_str())
        || !printable
        || http::HeaderValue::from_str(&value).is_err()
    {
        return Err(refused());
    }
    Ok((lowered, value))
}
