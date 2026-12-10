//! `OfflineQueueStore`: where a signed offline queue persists (ADR 0006 §5, §7).
//!
//! A mutation made offline is sealed at creation with the device's next
//! counter as its `cti`, and the **exact sealed bytes** are stored here.
//! The counter and the bytes must reach disk in one crash-atomic write: a
//! counter that rolls back after its bytes were handed out makes the next
//! legitimate request read as a replay (Q4). That is why [`enqueue`]
//! takes both and is one atomic step, and why the counter lives in the
//! store, not in memory.
//!
//! [`enqueue`]: OfflineQueueStore::enqueue

use crate::CratestackError;

/// One sealed request as it is replayed: the exact bytes and the headers
/// the seal depends on, plus where they go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedRequest {
    /// HTTP method, e.g. `"POST"`.
    pub method: String,
    /// The absolute URL the request was sealed for.
    pub url: String,
    /// Headers to send as stored (`Content-Type`, bound headers, ...).
    pub headers: Vec<(String, String)>,
    /// The sealed COSE message, byte for byte as it was signed.
    pub body: Vec<u8>,
}

/// Where a queued request stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueStatus {
    /// Waiting to be flushed (or to be retried after a transient failure).
    Pending,
    /// The server accepted it.
    Delivered,
    /// The server refused it for good (a replay, a too-old counter, a
    /// bad signature). Never retried; kept so it can be surfaced.
    Rejected,
}

/// A stored request with its counter and state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueItem {
    /// The device counter the request was sealed under (its `cti`).
    pub counter: u32,
    /// What to send.
    pub request: QueuedRequest,
    /// Where it stands.
    pub status: QueueStatus,
    /// The HTTP status of the final answer, once one was recorded.
    pub http_status: Option<u16>,
}

/// The outcome of [`OfflineQueueStore::enqueue`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Enqueued {
    /// The counter was advanced and the request stored, atomically.
    Stored,
    /// Another writer took the counter first; nothing was stored. Seal
    /// again under the new [`last_counter`](OfflineQueueStore::last_counter) `+ 1`.
    CounterMoved,
}

/// Durable storage for a device's signed offline queue.
pub trait OfflineQueueStore: Send + Sync {
    /// The highest counter ever allocated for `kid`, or `0` if none. It
    /// never decreases, whatever happens to the items (they may be purged).
    fn last_counter(&self, kid: &[u8]) -> Result<u32, CratestackError>;

    /// Atomically sets the counter of `kid` to `counter` and stores
    /// `request` under it, **iff** `counter == last_counter(kid) + 1`.
    /// Either both are durable or neither is: a crash between them must
    /// never leave a stored counter at or below an item's, nor an item
    /// without its counter. Otherwise returns [`Enqueued::CounterMoved`].
    fn enqueue(
        &self,
        kid: &[u8],
        counter: u32,
        request: &QueuedRequest,
    ) -> Result<Enqueued, CratestackError>;

    /// The items of `kid` in `status`, in ascending counter order.
    fn items(&self, kid: &[u8], status: QueueStatus) -> Result<Vec<QueueItem>, CratestackError>;

    /// Records the final state of one item (and the HTTP status behind it).
    fn resolve(
        &self,
        kid: &[u8],
        counter: u32,
        status: QueueStatus,
        http_status: Option<u16>,
    ) -> Result<(), CratestackError>;

    /// Forgets the delivered items of `kid`. The counter is untouched.
    fn purge_delivered(&self, kid: &[u8]) -> Result<u64, CratestackError>;
}
