//! How a chain body ends: the interval's checkpoint, the mandatory terminal
//! one, and giving up when signing fails.

use cratestack_core::rpc::RpcErrorBody;
use cratestack_core::{CratestackError, StreamEnd};

use super::Chain;

impl Chain {
    /// `interval` passed with items uncovered.
    pub(super) async fn tick(&mut self) {
        self.due = None;
        let Some(sealer) = self.sealer.as_mut() else {
            return;
        };
        match sealer.checkpoint_now().await {
            Ok(checkpoint) => self.out.extend(checkpoint),
            Err(error) => self.abandon(&error),
        }
    }

    pub(super) async fn end_failed(&mut self, message: &str) {
        let error = CratestackError::Internal(message.to_owned());
        self.end(StreamEnd::Failed(RpcErrorBody::from_cratestack(&error)))
            .await;
    }

    /// The mandatory terminal checkpoint. Whatever the inner body would
    /// still produce is dropped: nothing follows the end.
    pub(super) async fn end(&mut self, end: StreamEnd) {
        self.done = true;
        self.buffer.clear();
        if let Some(sealer) = self.sealer.take() {
            match sealer.finish(end).await {
                Ok(terminal) => self.out.push_back(terminal),
                Err(error) => self.abandon(&error),
            }
        }
    }

    /// Signing failed: no frame is better than an unsigned one, and no
    /// terminal checkpoint can be made.
    pub(super) fn abandon(&mut self, error: &CratestackError) {
        tracing::error!(
            target: "cratestack",
            cratestack_operation = "envelope",
            cratestack_error = error.code(),
            cratestack_detail = error.detail().unwrap_or(""),
            "a signed stream could not be sealed; it ends without a terminal checkpoint",
        );
        self.done = true;
        self.sealer = None;
    }
}
