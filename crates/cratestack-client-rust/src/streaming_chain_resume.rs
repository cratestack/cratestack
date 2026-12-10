// -----------------------------------------------------------------------------
// Resuming a signed stream (ADR 0006 §6, cratestack#1019)
//
// A `@stream(resumable)` server puts a resume token in its checkpoints. The
// client keeps the last one it verified ([`ResumeTracker`]) and, after a
// drop, sends it back in `Cratestack-Resume` ([`CratestackClient::resuming`]);
// the answer continues the chain, so the verifier is seeded at that
// checkpoint's count and hash. The server keeps no state: the checkpoint is
// its own signature over the position.
// -----------------------------------------------------------------------------

use std::sync::{Arc, Mutex};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use cratestack_cose::ResumeCheckpoint;

use crate::CratestackClient;
use crate::codec::HttpClientCodec;

/// A checkpoint of a signed stream that verified and that a server will take
/// back to continue the stream from: items `1..=seq()` were authentic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumeToken(ResumeCheckpoint);

impl ResumeToken {
    /// The number of items the checkpoint covers: a resumed stream yields
    /// the items after them.
    pub fn seq(&self) -> u64 {
        self.0.seq
    }

    /// The value of `Cratestack-Resume`: base64url, no padding.
    pub fn header_value(&self) -> String {
        URL_SAFE_NO_PAD.encode(&self.0.frame)
    }

    /// The checkpoint behind the token, to keep it across a restart.
    pub fn checkpoint(&self) -> &ResumeCheckpoint {
        &self.0
    }

    /// A token from a checkpoint kept earlier. Nothing is checked here: a
    /// checkpoint the server did not sign for the call is refused by it.
    pub fn from_checkpoint(checkpoint: ResumeCheckpoint) -> Self {
        Self(checkpoint)
    }
}

/// Remembers the latest resumable checkpoint verified on the streams of the
/// clients it was given to ([`CratestackClient::with_resume_tracker`]).
///
/// Read [`latest`](Self::latest) once the stream failed or ended: a
/// checkpoint is recorded after the items it covers were handed to the
/// stream's receiver, which may not have read them yet. A caller that stops
/// reading early compares [`ResumeToken::seq`] with the items it consumed.
#[derive(Debug, Clone, Default)]
pub struct ResumeTracker(Arc<Mutex<Option<ResumeToken>>>);

impl ResumeTracker {
    /// A tracker that has seen no checkpoint.
    pub fn new() -> Self {
        Self::default()
    }

    /// The latest resumable checkpoint that verified.
    pub fn latest(&self) -> Option<ResumeToken> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub(crate) fn record(&self, checkpoint: &ResumeCheckpoint) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(ResumeToken(checkpoint.clone()));
    }
}

/// What a client carries for resuming (`sealing.rs`).
#[derive(Clone, Default)]
pub(crate) struct ResumeSetting {
    pub(crate) tracker: Option<ResumeTracker>,
    pub(crate) from: Option<ResumeToken>,
}

impl<C> CratestackClient<C>
where
    C: HttpClientCodec,
{
    /// Record the resumable checkpoints of every signed stream this client
    /// reads in `tracker`.
    #[must_use]
    pub fn with_resume_tracker(mut self, tracker: &ResumeTracker) -> Self {
        self.sealing.resume.tracker = Some(tracker.clone());
        self
    }

    /// A client whose signed streams **continue** the one `token` was
    /// verified in: each sends `Cratestack-Resume`, and the chain it reads
    /// verifies from `token`'s count and hash on. Use it for the one call
    /// that repeats the dropped stream (same operation, arguments and
    /// identity): the server refuses a checkpoint of another operation, query
    /// or principal, and a procedure that is not `@stream(resumable)` refuses
    /// the header. The stream yields the items after the first
    /// [`seq`](ResumeToken::seq).
    #[must_use]
    pub fn resuming(mut self, token: ResumeToken) -> Self {
        self.sealing.resume.from = Some(token);
        self
    }
}
