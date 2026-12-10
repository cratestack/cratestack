//! Sealing under a caller-chosen device counter (ADR 0006 §5, §7).
//!
//! `window` mode needs the client to allocate its counters itself: it must
//! persist the counter together with the sealed bytes, so the value cannot
//! come out of a closure the envelope calls on its own schedule. The offline
//! queue reads the next counter from its store, seals under it, and stores
//! the result in the same transaction that advances the counter.

use std::sync::Arc;

use super::{CoseEnvelope, Inner};

impl CoseEnvelope {
    /// The `kid` this envelope signs under: the 8-byte thumbprint prefix.
    pub fn kid(&self) -> &[u8] {
        self.inner.signer.kid()
    }

    /// The `cti` that carries `counter` in `window` mode: big-endian,
    /// minimal, 1 to 4 bytes (`0` is the single byte `00`). This is the
    /// only encoding a `window` server accepts.
    pub fn counter_cti(counter: u32) -> Vec<u8> {
        let bytes = counter.to_be_bytes();
        let skip = bytes.iter().take(3).take_while(|byte| **byte == 0).count();
        bytes[skip..].to_vec()
    }

    /// A copy of this envelope whose every request carries `counter` as its
    /// `cti` (see [`counter_cti`](Self::counter_cti)). The copy shares the
    /// signer, resolver, clock and stores; it is a few `Arc` clones.
    #[must_use]
    #[cfg_attr(
        target_arch = "wasm32",
        allow(
            clippy::arc_with_non_send_sync,
            reason = "as in `CoseEnvelopeBuilder::build`: on wasm32 `Inner` is not `Send + Sync` by design"
        )
    )]
    pub fn with_counter(&self, counter: u32) -> Self {
        let old = &self.inner;
        let cti = Self::counter_cti(counter);
        Self {
            inner: Arc::new(Inner {
                role: old.role,
                mode: old.mode,
                signer: old.signer.clone(),
                resolver: old.resolver.clone(),
                nonce_store: old.nonce_store.clone(),
                window_store: old.window_store.clone(),
                skew_secs: old.skew_secs,
                clock: old.clock.clone(),
                cti: Arc::new(move || Ok(cti.clone())),
                nonce: old.nonce.clone(),
            }),
        }
    }
}
