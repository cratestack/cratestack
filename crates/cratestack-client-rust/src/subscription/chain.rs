//! A subscription read as a signed chain (ADR 0006 §6, cratestack#1020).
//!
//! The server's `application/cbor-seq` frames (`ready`, `next`, `err`,
//! `end`, and a bare `null` keep-alive) are the chain's items, so the chain
//! covers every one of them: a dropped, reordered, injected or altered frame
//! breaks the hash at the next checkpoint, and a body that stops before its
//! terminal checkpoint is [`EnvelopeError::StreamIncomplete`], never a quiet
//! end. [`ChainStream::pump`](crate::streaming_chain::ChainStream::pump)
//! verifies and releases the frames per the client's
//! [`StreamConsumption`](crate::StreamConsumption); this file turns them into
//! a subscription.
//!
//! - **`ready` resolves the open**, and the server checkpoints it at once, so
//!   `Verified` consumption does not wait out the 2 s interval for it.
//! - **`end` is not the end.** The subscription ends when the terminal
//!   checkpoint verified and the body finished; a clean cut right after an
//!   `end` frame is still an error.
//! - **A quiet subscription stays verifiable.** The server's keep-alives are
//!   chained items, and its interval checkpoints cover them (and any event)
//!   without waiting for another item.
//!
//! [`EnvelopeError::StreamIncomplete`]: crate::EnvelopeError::StreamIncomplete

use cratestack_core::subscription_wire::ServerFrame;
use serde::de::DeserializeOwned;
use tokio::sync::mpsc;

use super::ClientSubscription;
use super::frames::{cbor_item, rpc_error_to_client};
use crate::error::ClientError;
use crate::streaming_chain::ChainStream;

/// What the pump releases: a frame, or `None` for a keep-alive `null`.
type Released = Result<Option<ServerFrame>, ClientError>;

pub(super) async fn read<T: DeserializeOwned + Send + 'static>(
    response: crate::client::http::HttpResponse,
    chain: ChainStream,
) -> Result<ClientSubscription<T>, ClientError> {
    let (frames_tx, mut frames) = mpsc::channel::<Released>(16);
    crate::task::spawn(chain.pump(Box::pin(response.bytes_stream()), frames_tx, |error| error));
    loop {
        match frames.recv().await {
            Some(Ok(None)) => continue,
            Some(Ok(Some(frame))) if frame.ready.is_some() => break,
            Some(Ok(Some(ServerFrame { err: Some(err), .. }))) => {
                return Err(rpc_error_to_client(err));
            }
            Some(Err(error)) => return Err(error),
            _ => {
                return Err(ClientError::InvalidResponse(
                    "a subscription must start with a `ready` frame".to_owned(),
                ));
            }
        }
    }
    let (tx, rx) = mpsc::channel(16);
    crate::task::spawn(async move {
        let mut ended = false;
        loop {
            let (item, last) = match frames.recv().await {
                Some(Ok(Some(ServerFrame {
                    next: Some(next), ..
                }))) if !ended => (cbor_item(next), false),
                Some(Ok(Some(ServerFrame { err: Some(err), .. }))) if !ended => {
                    (Err(rpc_error_to_client(err)), true)
                }
                Some(Ok(Some(frame))) if frame.end.is_some() => {
                    ended = true;
                    continue;
                }
                Some(Ok(_)) => continue,
                Some(Err(error)) => (Err(error), true),
                // The body is over and its terminal checkpoint verified.
                None if ended => return,
                None => (Err(missing_terminal()), true),
            };
            let last = last || item.is_err();
            if tx.send(item).await.is_err() || last {
                return;
            }
        }
    });
    Ok(rx)
}

fn missing_terminal() -> ClientError {
    ClientError::InvalidResponse(
        "the subscription body ended without an `end` or `err` frame".to_owned(),
    )
}
