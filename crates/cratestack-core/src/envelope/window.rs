//! `window` replay mode (ADR 0006 §5): a per-kid anti-replay window.
//!
//! A device key's requests carry a monotonic counter as their `cti`. The
//! server keeps, per `kid`, the highest counter accepted and a bitmap of the
//! counters seen in the `window` below it (RFC 4303 §3.4.3, RFC 8613 §7.4):
//! O(1) state per device, no time limit on validity, and out-of-order
//! delivery inside the window is tolerated.
//!
//! [`ReplayWindowStore::accept`] is the whole contract: it **atomically**
//! tests and records one counter. A multi-replica store must make that a
//! single compare-and-set (a Lua script on Redis, one conditional
//! `INSERT .. ON CONFLICT DO UPDATE .. WHERE` on Postgres), so that two
//! replicas racing on one counter cannot both be told `Accepted`.
//!
//! **Fail direction.** A store that cannot answer returns `Err`, and the
//! caller must refuse the request (fail closed): the opener in
//! `cratestack-cose` turns it into a `500` and the handler never runs.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::error::CratestackError;

/// The default window: the 64 counters `highest-63 ..= highest`.
pub const DEFAULT_WINDOW: u16 = 64;
/// The largest window a store can track (the ring below holds 256 bits).
pub const MAX_WINDOW: u16 = 256;

/// The outcome of [`ReplayWindowStore::accept`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayVerdict {
    /// New: recorded, the caller may proceed.
    Accepted,
    /// Already seen inside the window: refuse.
    Replay,
    /// At or below the window floor (`highest - window`): refuse.
    TooOld,
}

impl ReplayVerdict {
    /// Whether the counter was accepted.
    pub fn is_accepted(self) -> bool {
        self == Self::Accepted
    }
}

/// Atomically tests and records a device counter (see the module docs).
#[async_trait::async_trait]
pub trait ReplayWindowStore: Send + Sync + 'static {
    /// Accepts `counter` for `kid` if it is above the window floor and not
    /// yet seen, recording it in the same atomic step. Of any number of
    /// concurrent calls with the same `(kid, counter)`, exactly one returns
    /// [`ReplayVerdict::Accepted`]. `Err` means the store could not
    /// decide; the caller must refuse the request.
    async fn accept(&self, kid: &[u8], counter: u32) -> Result<ReplayVerdict, CratestackError>;
}

/// Validates a window size: `1..=MAX_WINDOW`.
pub fn validate_window(window: u16) -> Result<u16, CratestackError> {
    if (1..=MAX_WINDOW).contains(&window) {
        Ok(window)
    } else {
        Err(CratestackError::Validation(format!(
            "replay window must be 1..={MAX_WINDOW}, got {window}"
        )))
    }
}

/// One kid's window: the highest counter and a 256-slot ring in which the
/// bit `counter % 256` says whether that counter was seen. The Redis script
/// and the Postgres statement implement this same rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowState {
    highest: u32,
    ring: [u64; 4],
}

impl WindowState {
    /// The state after the first counter of a kid.
    pub fn first(counter: u32) -> Self {
        let mut state = Self {
            highest: counter,
            ring: [0; 4],
        };
        state.set(counter);
        state
    }

    /// The highest counter accepted so far.
    pub fn highest(&self) -> u32 {
        self.highest
    }

    fn slot(counter: u32) -> (usize, u64) {
        let bit = (counter % 256) as usize;
        (bit / 64, 1u64 << (bit % 64))
    }

    fn set(&mut self, counter: u32) {
        let (word, mask) = Self::slot(counter);
        self.ring[word] |= mask;
    }

    fn clear(&mut self, counter: u32) {
        let (word, mask) = Self::slot(counter);
        self.ring[word] &= !mask;
    }

    fn seen(&self, counter: u32) -> bool {
        let (word, mask) = Self::slot(counter);
        self.ring[word] & mask != 0
    }

    /// Tests `counter` against `window` and records it if it is accepted.
    pub fn check_and_set(&mut self, counter: u32, window: u16) -> ReplayVerdict {
        if counter > self.highest {
            let advance = counter - self.highest;
            if advance >= 256 {
                self.ring = [0; 4];
            } else {
                for stale in self.highest + 1..=counter {
                    self.clear(stale);
                }
            }
            self.highest = counter;
            self.set(counter);
            return ReplayVerdict::Accepted;
        }
        if self.highest - counter >= u32::from(window) {
            return ReplayVerdict::TooOld;
        }
        if self.seen(counter) {
            return ReplayVerdict::Replay;
        }
        self.set(counter);
        ReplayVerdict::Accepted
    }
}

/// In-memory [`ReplayWindowStore`] for tests and single-replica servers.
/// One mutex around the map makes `accept` atomic within the process; it
/// does nothing across replicas.
#[derive(Debug)]
pub struct InMemoryReplayWindowStore {
    window: u16,
    kids: Mutex<HashMap<Vec<u8>, WindowState>>,
}

impl InMemoryReplayWindowStore {
    /// A store with the given window (`1..=256`).
    pub fn new(window: u16) -> Result<Self, CratestackError> {
        Ok(Self {
            window: validate_window(window)?,
            kids: Mutex::new(HashMap::new()),
        })
    }
}

impl Default for InMemoryReplayWindowStore {
    fn default() -> Self {
        Self {
            window: DEFAULT_WINDOW,
            kids: Mutex::new(HashMap::new()),
        }
    }
}

#[async_trait::async_trait]
impl ReplayWindowStore for InMemoryReplayWindowStore {
    async fn accept(&self, kid: &[u8], counter: u32) -> Result<ReplayVerdict, CratestackError> {
        let mut kids = self
            .kids
            .lock()
            .map_err(|_| CratestackError::Internal("replay window store poisoned".to_owned()))?;
        match kids.get_mut(kid) {
            Some(state) => Ok(state.check_and_set(counter, self.window)),
            None => {
                kids.insert(kid.to_vec(), WindowState::first(counter));
                Ok(ReplayVerdict::Accepted)
            }
        }
    }
}

#[cfg(test)]
#[path = "window_tests.rs"]
mod tests;
