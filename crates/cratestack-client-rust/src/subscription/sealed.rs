//! A subscription opened over the signed transport (ADR 0006,
//! cratestack#1378, cratestack#1020): the open is sealed
//! (`client/sealed_open.rs`), and what answers is read one of three ways.
//!
//! - **A chain** (`chain.rs`): `application/cbor-seq` frames covered by signed
//!   checkpoints, verified incrementally. A subscription the schema does not
//!   mark `@frames(unsigned)` is read this way, on `Auto` and on `CborSeq`,
//!   by a client whose envelope can sign a chain (Sign1 and the CBOR codec).
//! - **Unsigned frames** (`cbor_seq.rs`, `sse.rs`): a subscription marked
//!   `@frames(unsigned)` is a hint stream by the schema's own choice, and
//!   stays one. Pinning `Sse` reads unsigned frames too, and only for a
//!   marked subscription: SSE is never signed.
//!
//! Everything else is [`EnvelopeError::StreamsUnsupported`], refused before
//! anything is sent: an unmarked subscription whose envelope cannot sign a
//! chain (Mac0) or that is pinned to SSE, a WebSocket or WebTransport pin (a
//! socket has no sealed open), a REST route on `wasm32` (its open is a `GET`
//! with a body, which `fetch` refuses; use `transport rpc`). `Auto` never
//! falls back to a socket.

use serde::de::DeserializeOwned;

use super::{ClientSubscription, FramesMode, SubscriptionTarget, SubscriptionTransport};
use super::{cbor_seq, chain, sse};
use crate::client::CratestackClient;
use crate::codec::HttpClientCodec;
use crate::envelope_error::EnvelopeError;
use crate::error::ClientError;

/// How a sealed open is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reading {
    /// `text/event-stream`, unsigned frames.
    Sse,
    /// `application/cbor-seq`, unsigned frames.
    CborSeq,
    /// `application/cbor-seq` in chain mode, signed checkpoints.
    Chain,
}

/// Which reader a sealed open uses. Everything this client cannot open
/// signed is [`EnvelopeError::StreamsUnsupported`], decided before anything
/// is sent: `wasm` says the target is `wasm32`, and `can_chain` that the
/// envelope can sign a chain.
pub(super) fn choose(
    transport: SubscriptionTransport,
    frames: Option<FramesMode>,
    seal_route: &str,
    wasm: bool,
    can_chain: bool,
) -> Result<Reading, EnvelopeError> {
    let binary = match transport {
        SubscriptionTransport::Sse => false,
        SubscriptionTransport::CborSeq | SubscriptionTransport::Auto => true,
        SubscriptionTransport::WebSocket | SubscriptionTransport::WebTransport => {
            return Err(EnvelopeError::StreamsUnsupported);
        }
    };
    if seal_route.starts_with('/') && wasm {
        return Err(EnvelopeError::StreamsUnsupported);
    }
    match (frames, binary) {
        (Some(FramesMode::Unsigned), true) => Ok(Reading::CborSeq),
        (Some(FramesMode::Unsigned), false) => Ok(Reading::Sse),
        (_, true) if can_chain => Ok(Reading::Chain),
        _ => Err(EnvelopeError::StreamsUnsupported),
    }
}

pub(super) async fn open<C: HttpClientCodec, T: DeserializeOwned + Send + 'static>(
    client: &CratestackClient<C>,
    target: &SubscriptionTarget,
) -> Result<ClientSubscription<T>, ClientError> {
    if target.cbor_only && client.config.subscription_transport == SubscriptionTransport::Sse {
        return Err(super::open::refuse_sse());
    }
    let reading = choose(
        client.config.subscription_transport,
        target.frames,
        &target.seal_route,
        cfg!(target_arch = "wasm32"),
        client.can_chain_subscription(),
    )?;
    match reading {
        Reading::Sse => {
            let response = client.open_sealed_stream(target, sse::ACCEPT).await?;
            sse::read(client, response).await
        }
        Reading::CborSeq => {
            let response = client.open_sealed_stream(target, cbor_seq::ACCEPT).await?;
            cbor_seq::read(client, response).await
        }
        Reading::Chain => {
            let (response, verifier) = client.open_chain_subscription(target).await?;
            chain::read(response, verifier).await
        }
    }
}

#[cfg(test)]
mod tests;
