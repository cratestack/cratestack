//! The signed offline queue (ADR 0006 §5, §7; cratestack#1015).
//!
//! A mutation made offline is sealed **at creation**, with the device's next
//! counter as its `cti`, and the exact sealed bytes are persisted together
//! with that counter in one crash-atomic write
//! ([`OfflineQueueStore::enqueue`]). Flushing replays those bytes unchanged,
//! in counter order. Nothing is re-signed at upload time, so the request
//! keeps the `iat` of its creation and the server's `window` replay mode
//! (no time limit on validity) accepts it however long it waited.

mod flush;

use std::sync::Arc;

use cratestack_core::{Enqueued, OfflineQueueStore, QueuedRequest};

pub use self::flush::{FlushReport, FlushStop, Rejection};
use crate::envelope::{ClientEnvelope, SealCall, SealedCall};
use crate::error::ClientError;

/// How often `enqueue` re-seals when another writer takes its counter.
const MAX_ATTEMPTS: usize = 8;

/// A device's signed offline queue: a [`ClientEnvelope`] that seals, and an
/// [`OfflineQueueStore`] that persists. The envelope must sign with the
/// device key (its `kid` names the counter the server tracks).
#[derive(Clone)]
pub struct OfflineQueue {
    envelope: ClientEnvelope,
    store: Arc<dyn OfflineQueueStore>,
}

impl OfflineQueue {
    /// A queue sealing with `envelope` and persisting in `store`.
    pub fn new(envelope: ClientEnvelope, store: Arc<dyn OfflineQueueStore>) -> Self {
        Self { envelope, store }
    }

    /// Seal `call` now, with the next counter, and persist the exact bytes
    /// and the counter in one write, for a later [`flush`](Self::flush) to
    /// `url` (the absolute URL the call was sealed for). Returns the counter.
    ///
    /// The counter comes from the store, never from memory: it is read, the
    /// request sealed under it, and then the store advances the counter and
    /// stores the bytes in a single transaction. If that write fails, the
    /// bytes were never handed to anyone, so the next attempt may seal under
    /// the same counter again without it ever having been sent. If another
    /// writer took the counter meanwhile, the call is sealed again under the
    /// new one.
    pub async fn enqueue(&self, call: SealCall<'_>, url: &str) -> Result<u32, ClientError> {
        let kid = self.envelope.kid();
        for _ in 0..MAX_ATTEMPTS {
            let counter = self
                .store
                .last_counter(kid)?
                .checked_add(1)
                .ok_or_else(|| ClientError::State("the device counter is exhausted".to_owned()))?;
            let sealed = self
                .envelope
                .seal_call(call.clone().counter(counter))
                .await?;
            let request = queued(&call, url, sealed)?;
            if self.store.enqueue(kid, counter, &request)? == Enqueued::Stored {
                return Ok(counter);
            }
        }
        Err(ClientError::State(
            "the offline queue's counter kept moving under concurrent writers".to_owned(),
        ))
    }
}

fn queued(
    call: &SealCall<'_>,
    url: &str,
    sealed: SealedCall,
) -> Result<QueuedRequest, ClientError> {
    let headers = sealed
        .headers
        .iter()
        .map(|(name, value)| {
            let value = value
                .to_str()
                .map_err(|_| ClientError::BadInput("a sealed header is not text".to_owned()))?;
            Ok((name.as_str().to_owned(), value.to_owned()))
        })
        .collect::<Result<_, ClientError>>()?;
    Ok(QueuedRequest {
        method: call.method().to_owned(),
        url: url.to_owned(),
        headers,
        body: sealed.body.to_vec(),
    })
}
