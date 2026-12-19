//! The three ways this crate refuses: a body, a value to write, a shape text.

use std::fmt;

/// A body that must be refused.
///
/// The status and the code are what a server answers. The reason is for the
/// log only: the message for the caller stays "invalid request payload", so a
/// peer cannot probe which rule it broke.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Refused {
    /// The HTTP status: 400, 401, 413, 422 or 426.
    pub status: u16,
    /// The RPC code that goes with the status.
    pub code: &'static str,
    /// Which rule was broken. Never shown to a caller.
    pub reason: String,
}

impl Refused {
    fn with(status: u16, code: &'static str, reason: impl Into<String>) -> Self {
        Self {
            status,
            code,
            reason: reason.into(),
        }
    }

    /// 400: the bytes are no packed body of this shape.
    pub fn invalid(reason: impl Into<String>) -> Self {
        Self::with(400, "invalid_argument", reason)
    }

    /// 413: the body is too large, or stands for too much data.
    pub fn too_large(reason: impl Into<String>) -> Self {
        Self::with(413, "invalid_argument", reason)
    }

    /// 422: the bytes are good, but this server does not take the value.
    pub fn unprocessable(reason: impl Into<String>) -> Self {
        Self::with(422, "invalid_argument", reason)
    }

    /// 426: no accepted shape has this digest.
    pub fn unsupported(reason: impl Into<String>) -> Self {
        Self::with(426, "contract_unsupported", reason)
    }

    /// 500: the set of served shapes is wrong, which no body can mend.
    pub fn internal(reason: impl Into<String>) -> Self {
        Self::with(500, "internal", reason)
    }

    /// 401: a call that must be signed arrived without a signature.
    pub fn unauthenticated() -> Self {
        Self::with(401, "unauthenticated", "request could not be authenticated")
    }
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}: {}", self.status, self.code, self.reason)
    }
}

impl std::error::Error for Refused {}

/// A value that cannot be written in this shape. It names the field, never
/// the content, so a log line cannot leak what the value held.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct WriteError {
    /// The names of the fields from the root to the value, joined by dots.
    pub path: String,
    /// Which rule the value breaks.
    pub reason: String,
}

impl WriteError {
    pub(crate) fn new(path: &[&str], reason: impl Into<String>) -> Self {
        Self {
            path: path.join("."),
            reason: reason.into(),
        }
    }
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.path.is_empty() {
            write!(f, "cannot write: {}", self.reason)
        } else {
            write!(f, "cannot write {}: {}", self.path, self.reason)
        }
    }
}

impl std::error::Error for WriteError {}

/// A canonical shape text that cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ShapeError {
    /// The text is no JSON, or too deep for the JSON reader.
    Json(String),
    /// The JSON does not have the form of a shape.
    Form(String),
    /// The text is well formed, but is not the one spelling the writer makes.
    NotCanonical,
    /// `with_open_numbers` got a different number of sets than the shape has
    /// open enums.
    OpenSets { expected: usize, got: usize },
    /// Two different shapes of one set of served shapes have one prefix, so a
    /// header could not tell them apart.
    SharedPrefix { first: String, second: String },
    /// The same shape was given twice with other numbers of its open enums, so
    /// the order of the two would decide between a 422 and an answer.
    ConflictingOpenNumbers { key: String },
}

impl fmt::Display for ShapeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(e) => write!(f, "the shape is not JSON: {e}"),
            Self::Form(e) => write!(f, "the shape has a wrong form: {e}"),
            Self::NotCanonical => f.write_str("the shape is not in its canonical spelling"),
            Self::ConflictingOpenNumbers { key } => {
                write!(f, "the shape {key} is served twice with other open numbers")
            }
            Self::SharedPrefix { first, second } => {
                write!(f, "the shapes {first} and {second} share a prefix")
            }
            Self::OpenSets { expected, got } => {
                write!(
                    f,
                    "the shape has {expected} open enums, {got} sets of numbers were given"
                )
            }
        }
    }
}

impl std::error::Error for ShapeError {}
