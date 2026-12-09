//! [`DomainError`]: an application's own error, answered with the status and
//! the body the application wrote, not with CrateStack's envelope.
//!
//! An application built on CrateStack can have a public error contract of
//! its own: its own codes, its own body shape, statuses CrateStack's
//! variants do not name (410, 413, 502, 504). A `DomainError` carries that
//! answer through the framework unchanged:
//!
//! - **REST** answers the status, the body's bytes and its `Content-Type`
//!   exactly, plus the [`DOMAIN_ERROR_HEADER`] header naming the code and any
//!   headers added with [`DomainError::with_header`]. No envelope.
//! - **RPC** (unary, batch frames, the terminal error of a stream, SSE, the
//!   socket bindings) keeps its own error body, `RpcErrorBody`, and adds the
//!   member [`DOMAIN_ERROR_MEMBER`]: `{"status", "code", "contentType",
//!   "body"}`. A unary call also answers the status and the extra headers.
//! - The REST envelope, where an error must be one (MCP, a middleware), gets
//!   the same member.
//!
//! The body is already encoded and must be UTF-8 text (JSON, problem+json,
//! plain text): one string reaches every transport and every client
//! unchanged, where raw bytes would need base64 in a JSON frame. It is never
//! re-serialized, so REST answers it byte for byte. Nothing but what the
//! application gave reaches the wire, and the body is never logged: `Debug`
//! and `Display` print the status and the code only.

use std::fmt;

use http::StatusCode;

mod validate;
mod wire;

pub use validate::DomainErrorInvalid;

/// The response header that marks a REST answer as a [`DomainError`]. Its
/// value is the error's code. A cross-origin browser client reads it only
/// when the server sends `Access-Control-Expose-Headers: Cratestack-Domain-Error`.
pub const DOMAIN_ERROR_HEADER: &str = "cratestack-domain-error";

/// The member of an RPC error body (and of the REST envelope) that carries a
/// [`DomainError`].
pub const DOMAIN_ERROR_MEMBER: &str = "domainError";

/// The largest body a [`DomainError`] carries, in bytes. It stays well under
/// the RPC binding's re-buffer bound so every transport can carry it.
pub const MAX_DOMAIN_ERROR_BODY_BYTES: usize = 64 * 1024;

/// An application's own error. See the module documentation.
#[derive(Clone, PartialEq, Eq)]
pub struct DomainError {
    // Outside the box so `rpc_code` (a `const fn`) can read it.
    status: u16,
    // Boxed so `CratestackError` stays as small as its other variants.
    inner: Box<Parts>,
}

#[derive(Clone, PartialEq, Eq)]
struct Parts {
    code: String,
    content_type: String,
    body: String,
    headers: Vec<(String, String)>,
}

impl DomainError {
    /// A domain error answering `status` (a 4xx or 5xx) with `body`, already
    /// encoded as `content_type`. `code` is the application's stable code:
    /// 1 to 128 characters of `A-Z a-z 0-9 _ . : -`. The body must be UTF-8
    /// and at most [`MAX_DOMAIN_ERROR_BODY_BYTES`].
    pub fn new(
        status: u16,
        code: impl Into<String>,
        content_type: impl Into<String>,
        body: impl Into<Vec<u8>>,
    ) -> Result<Self, DomainErrorInvalid> {
        let code = code.into();
        let content_type = content_type.into();
        validate::status(status)?;
        validate::code(&code)?;
        validate::content_type(&content_type)?;
        let body = validate::body(body.into())?;
        Ok(Self {
            status,
            inner: Box::new(Parts {
                code,
                content_type,
                body,
                headers: Vec::new(),
            }),
        })
    }

    /// [`Self::new`] with the content type `application/json`.
    pub fn json(
        status: u16,
        code: impl Into<String>,
        body: impl Into<Vec<u8>>,
    ) -> Result<Self, DomainErrorInvalid> {
        Self::new(status, code, "application/json", body)
    }

    /// Adds a response header, for instance `Retry-After`. Framing headers
    /// (`Content-Type`, `Content-Length`, `Transfer-Encoding`, hop-by-hop
    /// ones) and [`DOMAIN_ERROR_HEADER`] are refused, as is a value with
    /// any character other than printable ASCII (space included) or tab. REST and RPC unary send it; a batch frame or a
    /// stream's final item has no headers and does not.
    pub fn with_header(
        mut self,
        name: impl AsRef<str>,
        value: impl Into<String>,
    ) -> Result<Self, DomainErrorInvalid> {
        let (name, value) = validate::header(name.as_ref(), value.into())?;
        self.inner.headers.push((name, value));
        Ok(self)
    }

    /// The [`CratestackError`](super::CratestackError) to return:
    /// `Err(domain.into_error())`.
    pub fn into_error(self) -> super::CratestackError {
        super::CratestackError::Domain(self)
    }

    /// The HTTP status the error answers.
    pub fn status(&self) -> StatusCode {
        StatusCode::from_u16(self.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
    }

    pub(crate) const fn status_u16(&self) -> u16 {
        self.status
    }

    /// The application's stable code.
    pub fn code(&self) -> &str {
        &self.inner.code
    }

    /// The body's `Content-Type`.
    pub fn content_type(&self) -> &str {
        &self.inner.content_type
    }

    /// The body, exactly as the application gave it.
    pub fn body(&self) -> &str {
        &self.inner.body
    }

    /// [`Self::body`] as bytes.
    pub fn body_bytes(&self) -> &[u8] {
        self.inner.body.as_bytes()
    }

    /// The extra response headers, names lower-cased, in the order added.
    pub fn headers(&self) -> &[(String, String)] {
        &self.inner.headers
    }

    /// The message CrateStack's own error bodies carry beside the member:
    /// the status's reason phrase (`Gone`), never anything from the body.
    pub fn public_message(&self) -> &'static str {
        self.status().canonical_reason().unwrap_or("error")
    }
}

impl fmt::Debug for DomainError {
    // Never the body, never a header value: either can carry data the
    // application did not mean for a log.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = self.inner.headers.iter().map(|(n, _)| n.as_str()).collect();
        f.debug_struct("DomainError")
            .field("status", &self.status)
            .field("code", &self.inner.code)
            .field("content_type", &self.inner.content_type)
            .field("body_len", &self.inner.body.len())
            .field("headers", &names)
            .finish()
    }
}

impl fmt::Display for DomainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.status, self.inner.code)
    }
}

impl super::CratestackError {
    /// The [`DomainError`] this error is, if it is one.
    pub fn domain_error(&self) -> Option<&DomainError> {
        match self {
            Self::Domain(domain) => Some(domain),
            _ => None,
        }
    }
}

// Deliberately no `From<DomainError> for CratestackError`: see the note at
// the end of `auth_refusal.rs`. A domain error converts with `into_error`.
