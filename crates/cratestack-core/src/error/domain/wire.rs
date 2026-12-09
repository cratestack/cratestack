//! A [`DomainError`] on the wire, and back: the [`DOMAIN_ERROR_MEMBER`] of an
//! RPC error body or REST envelope, and a REST answer marked with
//! [`DOMAIN_ERROR_HEADER`]. The readers are what the clients use; each
//! returns `None` for anything that is not a well-formed domain error, so a
//! malformed member degrades to the ordinary error it rides on.

use serde_json::{Value, json};

use super::{DOMAIN_ERROR_HEADER, DOMAIN_ERROR_MEMBER, DomainError};
use crate::error::CratestackErrorResponse;
use crate::rpc::RpcErrorBody;

impl DomainError {
    /// The [`DOMAIN_ERROR_MEMBER`] value: `{"status", "code", "contentType",
    /// "body"}`. Headers are not part of it.
    pub fn to_member(&self) -> Value {
        json!({
            "status": self.status,
            "code": self.inner.code,
            "contentType": self.inner.content_type,
            "body": self.inner.body,
        })
    }

    /// Reads a [`DOMAIN_ERROR_MEMBER`] value back.
    pub fn from_member(member: &Value) -> Option<Self> {
        let map = member.as_object()?;
        let status = u16::try_from(map.get("status")?.as_u64()?).ok()?;
        let code = map.get("code")?.as_str()?;
        let content_type = map.get("contentType")?.as_str()?;
        let body = map.get("body")?.as_str()?;
        Self::new(status, code, content_type, body).ok()
    }

    /// Reads a REST answer: a domain error when `marker` (the
    /// [`DOMAIN_ERROR_HEADER`] value) is a valid code. `content_type` is the
    /// answer's `Content-Type`; `body` its bytes.
    pub fn from_http_parts(
        status: u16,
        marker: Option<&str>,
        content_type: Option<&str>,
        body: &[u8],
    ) -> Option<Self> {
        let content_type = content_type.unwrap_or("application/octet-stream");
        Self::new(status, marker?.trim(), content_type, body).ok()
    }

    /// [`Self::from_http_parts`] over `(name, value)` header pairs, names in
    /// any case.
    pub fn from_http_headers<'a>(
        status: u16,
        headers: impl IntoIterator<Item = (&'a str, &'a str)>,
        body: &[u8],
    ) -> Option<Self> {
        let (mut marker, mut content_type) = (None, None);
        for (name, value) in headers {
            if name.eq_ignore_ascii_case(DOMAIN_ERROR_HEADER) {
                marker = Some(value);
            } else if name.eq_ignore_ascii_case("content-type") {
                content_type = Some(value);
            }
        }
        Self::from_http_parts(status, marker, content_type, body)
    }
}

impl RpcErrorBody {
    /// The [`DomainError`] this body carries in its [`DOMAIN_ERROR_MEMBER`],
    /// if any.
    pub fn domain_error(&self) -> Option<DomainError> {
        DomainError::from_member(self.extra.get(DOMAIN_ERROR_MEMBER)?)
    }
}

impl CratestackErrorResponse {
    /// The [`DomainError`] this envelope carries in its
    /// [`DOMAIN_ERROR_MEMBER`], if any.
    pub fn domain_error(&self) -> Option<DomainError> {
        let member = serde_json::to_value(self.extra.get(DOMAIN_ERROR_MEMBER)?).ok()?;
        DomainError::from_member(&member)
    }
}
