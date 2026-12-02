//! The protocol versions the endpoint serves, checked before `rmcp`.
//!
//! `rmcp` serves a stateless request of any version it knows when no
//! per-request metadata is required, and a 2025-11-25 client sends none:
//! it names its version in the `MCP-Protocol-Version` header only. So
//! `rmcp`'s `stateless_protocol_metadata_required` cannot stay on, and this
//! check holds the line it held. After authentication, every request but
//! `initialize` (whose handler answers `-32022` itself, behind the caller
//! check) must name exactly one version in `SUPPORTED`; one with none, a
//! repeated header, or 2025-06-18 or older is refused here, never served.

use bytes::Bytes;
use http::HeaderValue;
use http::header::CONTENT_TYPE;
use http::{HeaderMap, StatusCode};
use http_body_util::{BodyExt, Full};
use rmcp::ErrorData;
use rmcp::model::{JsonRpcError, ProtocolVersion};

use super::reply::{self, Reply};
use crate::server::SUPPORTED;

/// The refusal for a request outside [`SUPPORTED`], or `None` to go on.
/// A body that is not one JSON object is left to `rmcp`'s own 400.
pub(crate) fn refuse_unserved(headers: &HeaderMap, body: &[u8]) -> Option<Reply> {
    let message: serde_json::Value = serde_json::from_slice(body).ok()?;
    if message["method"] == "initialize" {
        return None;
    }
    let mut values = headers.get_all("mcp-protocol-version").iter();
    let Some(first) = values.next() else {
        return Some(reply::header_mismatch(
            "Missing MCP-Protocol-Version header".to_owned(),
        ));
    };
    let named = first.to_str().unwrap_or_default();
    if values.next().is_none() && SUPPORTED.iter().any(|version| version.as_str() == named) {
        return None;
    }
    let version: ProtocolVersion = serde_json::from_value(named.into()).unwrap_or_default();
    let error = JsonRpcError::new(
        None,
        ErrorData::unsupported_protocol_version(version, &SUPPORTED),
    );
    let mut refusal =
        Reply::new(Full::new(Bytes::from(serde_json::to_vec(&error).unwrap_or_default())).boxed());
    *refusal.status_mut() = StatusCode::BAD_REQUEST;
    refusal
        .headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    Some(refusal)
}
