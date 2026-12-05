//! [`HttpTransportError`]: a call that got no answer.

use std::borrow::Cow;

/// A call that got no answer: the connection failed, the body broke, the
/// call was aborted. A 4xx or 5xx answer is never one of these.
///
/// The message is for a log. It should name no URL, header or body byte,
/// because a caller may show it.
#[derive(Debug, Clone, thiserror::Error)]
#[error("{message}")]
pub struct HttpTransportError {
    may_have_run: bool,
    message: Cow<'static, str>,
}

impl HttpTransportError {
    /// The request never left: no connection was made, or it was refused
    /// before a byte was sent. Repeating it cannot run it twice.
    pub fn unsent(message: impl Into<Cow<'static, str>>) -> Self {
        Self {
            may_have_run: false,
            message: message.into(),
        }
    }

    /// The request may have reached the server: the connection broke after
    /// the request went out, or the answer's body broke.
    pub fn broken(message: impl Into<Cow<'static, str>>) -> Self {
        Self {
            may_have_run: true,
            message: message.into(),
        }
    }

    /// Whether the server can have seen the request, and so may have acted
    /// on it.
    pub fn may_have_run(&self) -> bool {
        self.may_have_run
    }

    /// The message, for a log.
    pub fn message(&self) -> &str {
        &self.message
    }
}
