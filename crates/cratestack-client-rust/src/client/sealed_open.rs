//! The open of a signed subscription, shared by its two readings: unsigned
//! frames (`sealed_stream.rs`, cratestack#1378) and a chain
//! (`sealed_stream_chain.rs`, cratestack#1020). The open is sealed like any
//! call; what differs is what the server may answer with, and that is
//! decided after [`CratestackClient::settle_open`] has dealt with every
//! answer that is not a stream.
//!
//! Every refusal the server sends is sealed, and is opened here. Every open
//! seals anew, with a fresh nonce, so a resubscribe is never a replay.

use reqwest::header::HeaderMap;
use reqwest::{Method, StatusCode};

use super::decode::remote_error_from_response;
use super::envelope_headers::opened_headers;
use super::envelope_refusal::refused_op;
use super::helpers::build_url;
use super::route::RouteRef;
use crate::client::core::CratestackClient;
use crate::codec::HttpClientCodec;
use crate::envelope::{PendingResponse, SealCall, is_cose};
use crate::envelope_error::EnvelopeError;
use crate::error::ClientError;
use crate::runtime::wire::RuntimeResponseWire;
use crate::subscription::SubscriptionTarget;

/// A sent open and its answer, not yet looked at.
pub(super) struct SendOpen {
    pub(super) response: crate::client::http::HttpResponse,
    pending: PendingResponse,
    method: Method,
    contract_key: String,
}

/// An answer that is not a refusal: a 2xx that is not a sealed message.
pub(super) struct Settled {
    pub(super) response: crate::client::http::HttpResponse,
    pub(super) pending: PendingResponse,
    pub(super) status: StatusCode,
    pub(super) headers: HeaderMap,
}

/// A sealed answer to a stream open is a refusal: a sealed success is no
/// stream, and is never read as one.
pub(crate) fn reject_sealed_success(status: StatusCode) -> Result<(), ClientError> {
    match status.is_success() {
        true => Err(ClientError::InvalidResponse(
            "a signed subscription open was answered with a sealed success, not a stream"
                .to_owned(),
        )),
        false => Ok(()),
    }
}

impl<C> CratestackClient<C>
where
    C: HttpClientCodec,
{
    /// Seal the open of `target` and send it. The request is `POST` with the
    /// input as its CBOR body on RPC (a `GET` cannot carry a body through
    /// `fetch`, cratestack#1407) and `GET` with the canonical query on REST.
    /// `stream_type` is the type the request names to the header builder;
    /// `accept` is the whole `Accept` the server reads.
    pub(super) async fn send_open(
        &self,
        target: &SubscriptionTarget,
        stream_type: &str,
        accept: &str,
    ) -> Result<SendOpen, ClientError> {
        let envelope = self
            .sealing
            .envelope
            .as_ref()
            .ok_or(EnvelopeError::StreamsUnsupported)?;
        let path = target.sse_path.as_str();
        // A REST template starts with `/`; an RPC route is
        // `subscribe/<op id>`, whose contract is the op's own.
        let rest = target.seal_route.starts_with('/');
        let contract_key = target
            .seal_route
            .strip_prefix("subscribe/")
            .unwrap_or(&target.seal_route);
        let (method, body, query) = match rest {
            true => (Method::GET, None, target.sse_query.as_deref()),
            false => (Method::POST, Some(self.codec.encode(&target.input)?), None),
        };
        let (contract_sha, _) = self.contract_for(method.as_str(), contract_key)?;
        let url = build_url(&self.config.base_url, path, query)?;
        let header_map = self
            .build_header_map(&method, path, body.as_deref(), query, &[], stream_type)
            .await?;
        let route = match rest {
            true => RouteRef::new(&target.seal_route, &[]),
            false => RouteRef::rpc(&target.seal_route),
        };
        let call = SealCall::new(method.as_str(), route, contract_sha)
            .query(query)
            .payload(body.as_deref().unwrap_or_default(), C::CONTENT_TYPE)
            .accept(self.codec.payload_accept());
        let (response, pending) = self
            .seal_and_send(envelope, &method, url, header_map, call, Some(accept))
            .await?;
        self.record_request(method.as_str(), path, response.status(), response.headers())?;
        Ok(SendOpen {
            response,
            pending,
            method,
            contract_key: contract_key.to_owned(),
        })
    }

    /// Turn every answer that is not a stream into its error: a sealed
    /// refusal (opened), a sealed success (no stream), or an unsigned
    /// failure. What is left is a 2xx that is not sealed; whether that is
    /// the stream the open asked for is the caller's to check.
    pub(super) async fn settle_open(&self, sent: SendOpen) -> Result<Settled, ClientError> {
        let SendOpen {
            response,
            pending,
            method,
            contract_key,
        } = sent;
        let status = response.status();
        let headers = response.headers().clone();
        if is_cose(&headers) {
            let bytes = response.bytes().await?;
            let opened = pending.open(status.as_u16(), &headers, bytes).await?;
            reject_sealed_success(status)?;
            let wire = RuntimeResponseWire {
                status_code: status.as_u16(),
                headers: opened_headers(&headers, &opened.payload_type),
                body: opened.body.to_vec(),
            };
            return Err(remote_error_from_response(&self.codec, &wire));
        }
        if !status.is_success() {
            let bytes = response.bytes().await?;
            // The unsigned "this op's shape is not served": a hint, never
            // proof, as on a unary call.
            if status == StatusCode::UPGRADE_REQUIRED && self.is_contract_refusal(&headers, &bytes)
            {
                return Err(EnvelopeError::ContractUnsupported {
                    op: refused_op(&method, &contract_key),
                }
                .into());
            }
            return Err(EnvelopeError::Unsigned {
                status: status.as_u16(),
            }
            .into());
        }
        Ok(Settled {
            response,
            pending,
            status,
            headers,
        })
    }
}
