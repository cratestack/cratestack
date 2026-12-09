//! A server's [`DomainError`] read back: an application's own error, with its
//! status, its code and its body exactly as the application wrote it.
//!
//! REST answers one raw, marked with the `Cratestack-Domain-Error` header; the
//! RPC binding, a batch frame, a subscription's `err` frame and an envelope
//! carry it in their `domainError` member. Either way it surfaces as
//! [`ClientError::Domain`] or [`RpcClientError::Domain`], never as an
//! "unexpected error body".

use cratestack_core::rpc::RpcErrorBody;
use cratestack_core::{CratestackErrorResponse, DomainError};

use crate::error::ClientError;
use crate::rpc::error::RpcClientError;
use crate::runtime::wire::RuntimeResponseWire;

/// The domain error a REST answer is: marked raw, or a member of `envelope`.
pub(crate) fn from_rest(
    response: &RuntimeResponseWire,
    envelope: Option<&CratestackErrorResponse>,
) -> Option<DomainError> {
    let headers = response
        .headers
        .iter()
        .map(|header| (header.name.as_str(), header.value.as_str()));
    DomainError::from_http_headers(response.status_code, headers, &response.body)
        .or_else(|| envelope.and_then(CratestackErrorResponse::domain_error))
}

/// The error an RPC error body is: [`RpcClientError::Domain`] when it carries
/// a `domainError` member, else what `otherwise` builds from it.
pub(crate) fn rpc_or(
    body: RpcErrorBody,
    otherwise: impl FnOnce(RpcErrorBody) -> RpcClientError,
) -> RpcClientError {
    match body.domain_error() {
        Some(domain) => RpcClientError::Domain(domain),
        None => otherwise(body),
    }
}

impl ClientError {
    /// The application's own error this is, for a [`ClientError::Domain`].
    pub fn domain_error(&self) -> Option<&DomainError> {
        match self {
            ClientError::Domain(domain) => Some(domain),
            _ => None,
        }
    }
}

impl RpcClientError {
    /// The application's own error this is, for an [`RpcClientError::Domain`].
    pub fn domain_error(&self) -> Option<&DomainError> {
        match self {
            RpcClientError::Domain(domain) => Some(domain),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
