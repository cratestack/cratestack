//! The `window`-mode server constructor (ADR 0006 §5).

use std::sync::Arc;

use cratestack_core::ReplayWindowStore;

use super::{CoseEnvelope, CoseEnvelopeBuilder, CoseRole};
use crate::alg::CoseMode;
use crate::keys::{CoseSigner, CoseVerifierResolver};

impl CoseEnvelope {
    /// A server envelope in `window` replay mode (§5), for device keys: a
    /// request's `cti` is a 1 to 4 byte big-endian counter, recorded in
    /// `window_store`; there is no clock check, so a request signed days ago
    /// is accepted while its counter is new. A store error refuses the
    /// request with a `500` (fail closed). Use [`server`](Self::server) for
    /// shared or service keys (`nonce` mode).
    pub fn server_windowed(
        mode: CoseMode,
        signer: Arc<dyn CoseSigner>,
        resolver: Arc<dyn CoseVerifierResolver>,
        window_store: Arc<dyn ReplayWindowStore>,
    ) -> CoseEnvelopeBuilder {
        let mut builder = CoseEnvelopeBuilder::new(CoseRole::Server, mode, signer, resolver, None);
        builder.inner.window_store = Some(window_store);
        builder
    }
}
