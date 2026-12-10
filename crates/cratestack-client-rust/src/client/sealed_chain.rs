//! A signed `@stream` call (ADR 0006 §6, cratestack#1009): the request is
//! sealed like any call and asks for
//! `application/vnd.cratestack.cose-seq+cbor-seq`; the answer is bare items
//! and signed checkpoints, verified as they arrive by a
//! [`ChainVerifier`](cratestack_cose::ChainVerifier) and consumed per the
//! client's [`StreamConsumption`].
//!
//! Only a Sign1 envelope can: a Mac0 holder could forge the chain, so a Mac0
//! client still refuses a stream locally with
//! [`EnvelopeError::StreamsUnsupported`], before anything is sent. A
//! `@stream` the server answers in plain `application/cbor-seq` (it was not
//! asked to sign, or a proxy stripped the signing) is
//! [`EnvelopeError::Unsigned`], never read as items.

use cratestack_core::COSE_SEQ_MEDIA_TYPE;
use cratestack_core::schema::RESUME_HEADER;
use reqwest::Method;
use reqwest::header::HeaderMap;

use super::envelope_headers::opened_headers;
use crate::client::bound_headers::{bound_headers, refuse_duplicates};
use crate::client::core::CratestackClient;
use crate::client::decode::remote_error_from_response;
use crate::client::helpers::build_url;
use crate::client::route::RouteRef;
use crate::client::streamed_call::Streamed;
use crate::codec::{HttpClientCodec, media_type_matches};
use crate::envelope::{SealCall, is_cose};
use crate::envelope_error::EnvelopeError;
use crate::error::{ClientError, HeaderPair};
use crate::runtime::wire::RuntimeResponseWire;
use crate::streaming_chain::{ChainStream, StreamConsumption};

impl<C> CratestackClient<C>
where
    C: HttpClientCodec,
{
    /// How the items of a signed stream are released: after the checkpoint
    /// that covers them verified ([`StreamConsumption::Verified`], the
    /// default), or at once with a failure surfaced later
    /// ([`StreamConsumption::Optimistic`]).
    #[must_use]
    pub fn with_stream_consumption(mut self, consumption: StreamConsumption) -> Self {
        self.sealing.consumption = consumption;
        self
    }

    /// The signed half of `request_streamed_call`: seal the request, ask for
    /// a chain, and hand back the verifier with the unread body.
    pub(super) async fn request_chain_stream(
        &self,
        method: Method,
        path: &str,
        body: Option<Vec<u8>>,
        headers: &[HeaderPair<'_>],
    ) -> Result<Streamed, ClientError> {
        let envelope = self
            .sealing
            .envelope
            .as_ref()
            .ok_or(EnvelopeError::StreamsUnsupported)?;
        // A chain covers cbor-seq items: only the CBOR codec writes those.
        if envelope.mode() != cratestack_cose::CoseMode::Sign1
            || C::CONTENT_TYPE != "application/cbor"
        {
            return Err(EnvelopeError::StreamsUnsupported.into());
        }
        let route = self.sealing.route.as_ref().ok_or_else(|| {
            ClientError::BadInput(
                "a sealed call needs its route: use the generated client, or `at(RouteRef)`"
                    .to_owned(),
            )
        })?;
        let (contract_sha, _) = self.contract_for(method.as_str(), &route.template)?;
        refuse_duplicates(headers)?;
        let resume = self.sealing.resume.from.as_ref();
        // The header is not part of the binding, so it travels as any other.
        let resume_header = resume.map(|token| token.header_value());
        let mut sent_headers = headers.to_vec();
        if let Some(value) = resume_header.as_deref() {
            sent_headers.push((RESUME_HEADER, value));
        }
        let headers = sent_headers.as_slice();
        let url = build_url(&self.config.base_url, path, None)?;
        let header_map = self
            .build_header_map(
                &method,
                path,
                body.as_deref(),
                None,
                headers,
                envelope.media_type(),
            )
            .await?;
        let bound = bound_headers(&header_map)?;
        let params: Vec<&str> = route.params.iter().map(String::as_str).collect();
        let mut call = SealCall::new(
            method.as_str(),
            RouteRef::new(&route.template, &params),
            contract_sha,
        )
        .payload(body.as_deref().unwrap_or_default(), C::CONTENT_TYPE);
        if let Some(key) = bound.idempotency_key.as_deref() {
            call = call.idempotency_key(key);
        }
        if let Some(if_match) = bound.if_match.as_deref() {
            call = call.if_match(if_match);
        }
        let accept = format!("{COSE_SEQ_MEDIA_TYPE}, {}", envelope.media_type());
        let (response, pending) = self
            .seal_and_send(envelope, &method, url, header_map, call, Some(&accept))
            .await?;
        let status = response.status();
        let headers = response.headers().clone();
        self.record_request(method.as_str(), path, status, &headers)?;

        if status.is_success() && names_chain(&headers) {
            let verifier = pending.chain_verifier(
                status.as_u16(),
                &headers,
                resume.map(|token| token.checkpoint()),
            )?;
            let chain = ChainStream {
                verifier,
                consumption: self.sealing.consumption,
                tracker: self.sealing.resume.tracker.clone(),
            };
            return Ok((response, None, Some(chain)));
        }
        let bytes = response.bytes().await?;
        if !is_cose(&headers) || status.is_success() {
            // A sealed success is no stream; an unsigned answer is a hint.
            return Err(match is_cose(&headers) {
                true => ClientError::InvalidResponse(
                    "a signed stream call was answered with a sealed success, not a stream"
                        .to_owned(),
                ),
                false => EnvelopeError::Unsigned {
                    status: status.as_u16(),
                }
                .into(),
            });
        }
        let opened = pending.open(status.as_u16(), &headers, bytes).await?;
        let wire = RuntimeResponseWire {
            status_code: status.as_u16(),
            headers: opened_headers(&headers, &opened.payload_type),
            body: opened.body.to_vec(),
        };
        Err(remote_error_from_response(&self.codec, &wire))
    }
}

/// Whether the answer's one `Content-Type` is the signed-stream type.
pub(super) fn names_chain(headers: &HeaderMap) -> bool {
    let mut types = headers.get_all(reqwest::header::CONTENT_TYPE).iter();
    matches!(
        (types.next(), types.next()),
        (Some(value), None) if value.to_str().is_ok_and(|value| media_type_matches(value, COSE_SEQ_MEDIA_TYPE))
    )
}
