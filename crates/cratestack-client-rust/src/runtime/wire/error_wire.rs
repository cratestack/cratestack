//! `ClientError` to [`RuntimeErrorWire`], the error the FFI bridge sees.

use super::{RuntimeErrorCode, RuntimeErrorWire};
use crate::envelope_error::EnvelopeError;
use crate::error::ClientError;

impl From<ClientError> for RuntimeErrorWire {
    fn from(value: ClientError) -> Self {
        match value {
            ClientError::Transport(error) => Self {
                code: RuntimeErrorCode::Transport,
                http_status: None,
                message: error.to_string(),
                remote_code: None,
                remote_body: None,
            },
            // cratestack#926. Deliberately reported as `Transport`
            // rather than a seventh `RuntimeErrorCode`: this enum's
            // discriminants are a serialized FFI contract every bridge
            // consumer (Dart, Swift, Kotlin) switches on, so adding a
            // code breaks them, and from the far side of the bridge a
            // middleware failure *is* "the HTTP call did not complete"
            // — retries exhausted, a circuit breaker open, a token
            // refresh that failed. The middleware's own message is
            // preserved verbatim in `message`.
            #[cfg(feature = "middleware")]
            ClientError::Middleware(error) => Self {
                code: RuntimeErrorCode::Transport,
                http_status: None,
                message: error.to_string(),
                remote_code: None,
                remote_body: None,
            },
            // ADR 0025: a host transport's failure is the same FFI code
            // as `reqwest`'s, for the reason `Middleware` gives above.
            ClientError::HttpTransport(error) => Self {
                code: RuntimeErrorCode::Transport,
                http_status: None,
                message: error.to_string(),
                remote_code: None,
                remote_body: None,
            },
            ClientError::Codec(error) => Self {
                code: RuntimeErrorCode::Codec,
                http_status: Some(error.status_code().as_u16()),
                message: error.to_string(),
                remote_code: Some(error.code().to_owned()),
                remote_body: None,
            },
            ClientError::State(message) => Self {
                code: RuntimeErrorCode::State,
                http_status: None,
                message,
                remote_code: None,
                remote_body: None,
            },
            ClientError::InvalidResponse(message) => Self {
                code: RuntimeErrorCode::InvalidResponse,
                http_status: None,
                message,
                remote_code: None,
                remote_body: None,
            },
            error @ ClientError::EventTooLarge { .. } => Self {
                code: RuntimeErrorCode::InvalidResponse,
                http_status: None,
                message: error.to_string(),
                remote_code: None,
                remote_body: None,
            },
            ClientError::BadInput(message) => Self {
                code: RuntimeErrorCode::BadInput,
                http_status: None,
                message,
                remote_code: None,
                remote_body: None,
            },
            // cratestack#1007. No new `RuntimeErrorCode` (see the
            // middleware arm above): a response that was not sealed or did
            // not verify is an invalid response, a refused stream is bad
            // input, and a signer that failed means the call never left
            // (`Transport`). `EnvelopeError::code` tells them apart.
            ClientError::Envelope(error) => Self {
                code: match &error {
                    EnvelopeError::Unsigned { .. }
                    | EnvelopeError::ContractUnsupported { .. }
                    | EnvelopeError::Unverified
                    | EnvelopeError::UnsignedFramesRefused
                    | EnvelopeError::StreamIncomplete
                    | EnvelopeError::Open(_) => RuntimeErrorCode::InvalidResponse,
                    EnvelopeError::StreamsUnsupported => RuntimeErrorCode::BadInput,
                    _ => RuntimeErrorCode::Transport,
                },
                http_status: match &error {
                    EnvelopeError::Unsigned { status } => Some(*status),
                    EnvelopeError::ContractUnsupported { .. } => Some(426),
                    _ => None,
                },
                remote_code: Some(error.code().to_owned()),
                message: error.to_string(),
                remote_body: None,
            },
            // An application's own error crosses as `Remote`: its status,
            // its code and its body's exact bytes.
            ClientError::Domain(domain) => Self {
                code: RuntimeErrorCode::Remote,
                http_status: Some(domain.status().as_u16()),
                remote_code: Some(domain.code().to_owned()),
                remote_body: Some(domain.body_bytes().to_vec()),
                message: domain.to_string(),
            },
            // The challenges stay on the Rust side: the FFI error wire has
            // no slot for headers.
            ClientError::Remote {
                status,
                error,
                message,
                ..
            } => Self {
                code: RuntimeErrorCode::Remote,
                http_status: Some(status.as_u16()),
                remote_code: error.as_ref().map(|value| value.code.clone()),
                remote_body: error
                    .as_ref()
                    .and_then(|value| serde_json::to_vec(value).ok()),
                message,
            },
        }
    }
}
