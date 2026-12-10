//! A per-principal cap on concurrent HTTP subscription streams
//! (cratestack#1424): the HTTP binding's counterpart of the WebSocket and
//! WebTransport per-principal limits, counted through the same
//! [`SessionRegistry`] under the same key (the principal's key, else the
//! remote IP for an anonymous caller).
//!
//! The cap is **off by default**: a deployment that never installs a
//! [`SubscribeStreamCap`] sees no change. To turn it on, apply it as a
//! router extension, the way a `TrustedProxyConfig` is:
//!
//! ```ignore
//! let app = router.layer(axum::Extension(SubscribeStreamCap::new(4)));
//! ```
//!
//! The generated subscribe handlers (RPC `GET` and `POST`, REST procedure and
//! model feeds, both `Sse` and `CborSeq`) admit after authentication and
//! before the subscription opens. A refusal is `resource_exhausted`
//! (HTTP 429) before any frame. The slot is held by the response stream, so
//! it frees however the stream ends: the client going away, the server's end,
//! revocation, or the lifetime bound. The count is this binding's own: a
//! key's HTTP streams are not added to its WebSocket or WebTransport ones.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;

use axum::http::Extensions;
use cratestack_core::subscription_wire::{
    SessionRegistry, SessionSlot, default_principal_key, session_key,
};
use cratestack_core::{CratestackContext, CratestackError, SubscriptionStream};
use futures_util::stream::{self, StreamExt};

/// Derives the identity a stream is counted under. `None` means anonymous.
pub type StreamPrincipalKeyFn = fn(&CratestackContext) -> Option<String>;

/// The cap: at most `streams_per_principal` concurrent streams per key.
/// Cloning shares the one registry, so every clone counts together.
#[derive(Clone)]
pub struct SubscribeStreamCap {
    registry: Arc<SessionRegistry>,
    streams_per_principal: usize,
    principal_key: StreamPrincipalKeyFn,
}

impl fmt::Debug for SubscribeStreamCap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SubscribeStreamCap")
            .field("streams_per_principal", &self.streams_per_principal)
            .finish_non_exhaustive()
    }
}

impl SubscribeStreamCap {
    /// At most `streams_per_principal` concurrent streams per principal,
    /// keyed by [`default_principal_key`]. Zero refuses every stream.
    pub fn new(streams_per_principal: usize) -> Self {
        Self {
            registry: Arc::default(),
            streams_per_principal,
            principal_key: default_principal_key,
        }
    }

    /// Count under `principal_key` instead of the default key.
    pub fn with_principal_key(mut self, principal_key: StreamPrincipalKeyFn) -> Self {
        self.principal_key = principal_key;
        self
    }

    /// The configured limit.
    pub fn streams_per_principal(&self) -> usize {
        self.streams_per_principal
    }

    fn admit(&self, ctx: &CratestackContext, peer: Option<IpAddr>) -> Option<SessionSlot> {
        let remote = ctx
            .client_ip()
            .and_then(|ip| ip.parse().ok())
            .or(peer)
            .unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
        let key = session_key((self.principal_key)(ctx).as_deref(), remote);
        self.registry.admit(key, self.streams_per_principal)
    }
}

/// One admitted stream. Held by the response stream; dropping it frees the
/// slot.
#[derive(Debug)]
pub struct StreamSlot(#[allow(dead_code)] SessionSlot);

/// Admit a stream for `ctx` under the [`SubscribeStreamCap`] in `extensions`.
/// No cap installed: `Ok(None)`, nothing counted. Over the cap:
/// `TooManyRequests` (`resource_exhausted`, 429).
pub fn admit_subscribe_stream(
    extensions: &Extensions,
    ctx: &CratestackContext,
    peer: Option<IpAddr>,
) -> Result<Option<StreamSlot>, CratestackError> {
    let Some(cap) = extensions.get::<SubscribeStreamCap>() else {
        return Ok(None);
    };
    cap.admit(ctx, peer)
        .map(|slot| Some(StreamSlot(slot)))
        .ok_or_else(|| {
            CratestackError::TooManyRequests(format!(
                "too many concurrent subscription streams (limit {})",
                cap.streams_per_principal
            ))
        })
}

/// `items`, keeping `slot` alive exactly as long as the stream: freed when it
/// ends, errors, or is dropped by a disconnecting client.
pub(super) fn holding_slot<T: Send + 'static>(
    items: SubscriptionStream<T>,
    slot: Option<StreamSlot>,
) -> SubscriptionStream<T> {
    let Some(slot) = slot else {
        return items;
    };
    Box::pin(stream::unfold(
        (items, slot),
        |(mut items, slot)| async move {
            let item = items.next().await?;
            Some((item, (items, slot)))
        },
    ))
}

#[cfg(test)]
mod tests;
