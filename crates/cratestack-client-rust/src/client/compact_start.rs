//! When a client's request bodies start going out compact (ADR 0025 §4).

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use crate::client::compact::CompactClient;
use crate::client::core::CratestackClient;
use crate::codec::HttpClientCodec;

/// When request bodies go out with compact keys, once compact keys are on
/// ([`CratestackClient::with_compact_keys`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CompactStart {
    /// The default: an op's request goes out compact only after one of its
    /// answers came back compact, and a `415` turns it back to named keys.
    /// An old server is never sent a body it cannot read.
    #[default]
    Adaptive,
    /// Every request goes out compact from the first call, and nothing turns
    /// it back to named keys: a `415` is returned as the error it is. For a
    /// client built from the same schema as the server, which the
    /// `Cratestack-Contract` selector proves on every call, or for a host
    /// that negotiates in a wrapper of its own and reads the server's choice
    /// from the answer's `Content-Type`.
    Always,
}

/// `Idempotency-Key` -> whether its first attempt went out compact, in
/// first-attempt order.
#[derive(Default)]
pub(crate) struct Pins {
    pub(crate) by_key: HashMap<String, bool>,
    pub(crate) order: VecDeque<String>,
}

impl CompactClient {
    /// A fresh state over the same tables, starting as `start` says. What
    /// the old state learnt per op is not carried over.
    pub(crate) fn starting(&self, start: CompactStart) -> Self {
        Self {
            tables: self.tables.clone(),
            by_op: self.by_op.clone(),
            compact_ops: Mutex::default(),
            idempotent: Mutex::default(),
            start,
            shapes: self.shapes.clone(),
        }
    }
}

impl<C> CratestackClient<C>
where
    C: HttpClientCodec,
{
    /// Choose when request bodies start going out compact. Call it after
    /// [`with_compact_keys`](Self::with_compact_keys) (or the generated
    /// `Client::with_compact_keys`); without compact keys it changes nothing.
    #[must_use]
    pub fn with_compact_start(mut self, start: CompactStart) -> Self {
        if let Some(state) = &self.compact {
            self.compact = Some(Arc::new(state.starting(start)));
        }
        self
    }
}

#[cfg(test)]
#[path = "compact_start_tests.rs"]
mod tests;
