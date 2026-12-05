//! Support for the generated `FakeProcedures` test double (`include_client_schema!`).
//!
//! The generated `client::Procedures` trait has a real implementation
//! (`ProceduresClient`) and a fake. The fake needs two things from the
//! client crate: the error a procedure without a handler returns, and a way
//! to hand back a stream of canned items through the same channel type the
//! real client uses.

use cratestack_core::CratestackErrorResponse;
use cratestack_core::rpc::RpcErrorBody;
use reqwest::StatusCode;

use crate::error::ClientError;
use crate::remote_refusal::Challenges;
use crate::rpc::error::{RpcClientError, RpcRemoteError, RpcStream};

/// The stable error code of [`ClientError::unimplemented`] and
/// [`RpcClientError::unimplemented`].
pub const UNIMPLEMENTED_CODE: &str = "unimplemented";

fn unimplemented_message(procedure: &str) -> String {
    format!("procedure `{procedure}` has no handler on the fake")
}

impl ClientError {
    /// What a generated `FakeProcedures` returns for a procedure that has no
    /// handler: a `Remote` error with status 501 and the code
    /// [`UNIMPLEMENTED_CODE`].
    pub fn unimplemented(procedure: &str) -> Self {
        let message = unimplemented_message(procedure);
        ClientError::Remote {
            status: StatusCode::NOT_IMPLEMENTED,
            error: Some(Box::new(CratestackErrorResponse {
                code: UNIMPLEMENTED_CODE.to_owned(),
                message: message.clone(),
                ..Default::default()
            })),
            message,
            challenges: Challenges::default(),
        }
    }
}

impl RpcClientError {
    /// The RPC twin of [`ClientError::unimplemented`]: a `Remote` error with
    /// status 501 and the code [`UNIMPLEMENTED_CODE`].
    pub fn unimplemented(procedure: &str) -> Self {
        RpcClientError::Remote(RpcRemoteError {
            status: StatusCode::NOT_IMPLEMENTED,
            body: RpcErrorBody {
                code: UNIMPLEMENTED_CODE.to_owned(),
                message: unimplemented_message(procedure),
                ..Default::default()
            },
            challenges: Challenges::default(),
        })
    }
}

/// An [`RpcStream`] that yields `items` in order and then ends, as the real
/// client's stream does when the server closes the response.
pub fn replay_stream<O>(items: Vec<O>) -> RpcStream<O> {
    let (sender, receiver) = tokio::sync::mpsc::channel(items.len().max(1));
    for item in items {
        // The channel holds every item, so this cannot fail.
        let _ = sender.try_send(Ok(item));
    }
    receiver
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn replay_stream_yields_items_in_order_then_ends() {
        let mut stream = replay_stream(vec![1, 2, 3]);
        for expected in 1..=3 {
            assert_eq!(
                stream.recv().await.map(|item| item.ok()),
                Some(Some(expected))
            );
        }
        assert!(stream.recv().await.is_none());
    }

    #[tokio::test]
    async fn replay_stream_of_nothing_ends_at_once() {
        let mut stream = replay_stream::<i32>(Vec::new());
        assert!(stream.recv().await.is_none());
    }

    #[test]
    fn unimplemented_errors_carry_the_stable_code() {
        match RpcClientError::unimplemented("ping") {
            RpcClientError::Remote(remote) => {
                assert_eq!(remote.body.code, UNIMPLEMENTED_CODE);
                assert_eq!(remote.status, StatusCode::NOT_IMPLEMENTED);
            }
            other => panic!("expected Remote, got {other:?}"),
        }
        match ClientError::unimplemented("ping") {
            ClientError::Remote { status, error, .. } => {
                assert_eq!(status, StatusCode::NOT_IMPLEMENTED);
                assert_eq!(error.expect("envelope").code, UNIMPLEMENTED_CODE);
            }
            other => panic!("expected Remote, got {other:?}"),
        }
    }
}
