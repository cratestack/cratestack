//! [`ErrorDetails`], the wrapper behind [`CratestackError::with_details`]: an
//! error plus structured, public details, on every transport.
//!
//! A host that ports a REST API onto RPC has errors with members of their
//! own (a position, a limit, the rule that refused, its own stable code).
//! `{code, message}` alone loses them. The wrapper keeps the inner error's
//! status, code and public message, and adds one `details` value:
//!
//! - RPC: `RpcErrorBody::details`, unary, in a batch frame, as the terminal
//!   error of a stream and as the SSE error event;
//! - REST: `CratestackErrorResponse::details`.
//!
//! Details are public. [`CratestackError::with_details`] ignores them on
//! the errors whose payload is operator-only (`Internal`, `Database*`,
//! `Codec`), whose details the framework owns (`TransactionAborted`,
//! `StreamEnded`) or whose whole body the application owns (`Domain`), and
//! drops details larger than
//! [`MAX_ERROR_DETAILS_BYTES`]. An error without details encodes as it
//! always did. A host's own stable code goes in `details`, for instance
//! `json!({"code": "quota_exceeded"})`: the top-level `code` stays the
//! framework's.

use super::{AuthRefusal, CratestackError};
use crate::value::Value;

/// The most serialized bytes (JSON) of details an error carries. Larger
/// details are dropped, never truncated.
pub const MAX_ERROR_DETAILS_BYTES: usize = 8 * 1024;

/// An error with public details. Built by [`CratestackError::with_details`].
#[derive(Debug)]
pub struct ErrorDetails {
    inner: Box<CratestackError>,
    details: serde_json::Value,
}

impl ErrorDetails {
    /// The error whose status, code and message the wire keeps.
    pub const fn inner(&self) -> &CratestackError {
        &self.inner
    }

    /// The details the client receives.
    pub fn details(&self) -> &serde_json::Value {
        &self.details
    }

    pub(super) fn into_parts(self) -> (CratestackError, serde_json::Value) {
        (*self.inner, self.details)
    }
}

impl CratestackError {
    /// Attach structured, public `details` that reach the client on every
    /// transport. The status and code of the error do not change. A second
    /// call replaces the first. See the [module](self) documentation for
    /// what is ignored (`Internal` and the other operator-only errors),
    /// what is dropped (details over [`MAX_ERROR_DETAILS_BYTES`], or
    /// `null`) and where a host puts its own code.
    ///
    /// A 401 or 403 becomes an [`AuthRefusal`] with these details, the one
    /// path an authentication refusal already had.
    #[must_use]
    pub fn with_details(self, details: serde_json::Value) -> Self {
        let too_big = serde_json::to_vec(&details)
            .map_or(true, |bytes| bytes.len() > MAX_ERROR_DETAILS_BYTES);
        if details.is_null() || too_big {
            return self;
        }
        let base = match self {
            Self::Detailed(wrapped) => wrapped.into_parts().0,
            other => other,
        };
        let value = || Value::from_plain_json(details.clone());
        match base {
            Self::Unauthorized(message) => AuthRefusal::unauthenticated(message)
                .with_details(value())
                .into_error(),
            Self::Forbidden(message) => AuthRefusal::forbidden(message)
                .with_details(value())
                .into_error(),
            Self::AuthRefused(refusal) => refusal.with_details(value()).into_error(),
            Self::Internal(_)
            | Self::Database(_)
            | Self::DatabaseTyped(_)
            | Self::Codec(_)
            | Self::TransactionAborted(_)
            | Self::StreamEnded(_)
            | Self::Domain(_) => base,
            other => Self::Detailed(ErrorDetails {
                inner: Box::new(other),
                details,
            }),
        }
    }

    /// The details [`Self::with_details`] attached, if the error carries
    /// any as a wrapper (an [`AuthRefusal`] keeps its own, in
    /// [`AuthRefusal::details`]).
    pub fn public_details(&self) -> Option<&serde_json::Value> {
        match self {
            Self::Detailed(wrapped) => Some(wrapped.details()),
            _ => None,
        }
    }

    /// The error without its details wrapper: the variant to match on.
    pub fn peel(&self) -> &CratestackError {
        match self {
            Self::Detailed(wrapped) => wrapped.inner(),
            other => other,
        }
    }
}
