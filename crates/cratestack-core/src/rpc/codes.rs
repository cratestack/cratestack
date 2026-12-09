//! The [`CratestackError`] → RPC code maps: from the error itself
//! ([`rpc_code`]) and from the REST-binding code string a handler's error
//! response carries ([`cratestack_error_code_to_rpc_code`]). The two must
//! agree; `cratestack-axum`'s `tests_error.rs` checks every variant.

use crate::error::{AuthRefusalKind, CratestackError};

/// Map a [`CratestackError`] to its stable RPC code (gRPC-style snake_case).
pub const fn rpc_code(error: &CratestackError) -> &'static str {
    match error {
        CratestackError::BadRequest(_)
        | CratestackError::NotAcceptable(_)
        | CratestackError::UnsupportedMediaType(_)
        | CratestackError::Codec(_)
        | CratestackError::Validation(_) => "invalid_argument",
        CratestackError::Unauthorized(_) => "unauthenticated",
        CratestackError::Forbidden(_) => "permission_denied",
        CratestackError::NotFound(_) => "not_found",
        CratestackError::Conflict(_) | CratestackError::ConflictTyped(_) => "conflict",
        // gRPC's canonical code for "aborted, typically by a concurrency
        // issue such as a transaction abort" (google.rpc.Code.ABORTED = 10):
        // an `@isolation` procedure ran out of retries after serialization
        // failures. Distinct from `conflict`, which a retry repeats.
        CratestackError::TransactionAborted(_) => "aborted",
        CratestackError::PreconditionFailed(_) => "failed_precondition",
        CratestackError::Database(_)
        | CratestackError::DatabaseTyped(_)
        | CratestackError::Internal(_) => "internal",
        CratestackError::Unavailable(_) => "unavailable",
        // gRPC's canonical code for "the caller exhausted a quota/rate
        // limit" (google.rpc.Code.RESOURCE_EXHAUSTED = 8). New with
        // cratestack#846's `TooManyRequests`; no prior variant mapped here.
        CratestackError::TooManyRequests(_) => "resource_exhausted",
        // cratestack#1208: the same codes as `Unauthorized` / `Forbidden`,
        // so a client reads a refusal the way it always has.
        CratestackError::AuthRefused(refusal) => match refusal.kind() {
            AuthRefusalKind::Unauthenticated => "unauthenticated",
            AuthRefusalKind::Forbidden => "permission_denied",
        },
        // cratestack#1381: by reason, the same three codes the two older
        // ends (`credential_expired`, `stream_lifetime`) always had.
        CratestackError::StreamEnded(end) if end.reason.is_forbidden() => "permission_denied",
        CratestackError::StreamEnded(end) if end.reason.is_unavailable() => "unavailable",
        CratestackError::StreamEnded(_) => "unauthenticated",
        CratestackError::Detailed(wrapped) => rpc_code(wrapped.inner()),
        // The code a status stands for, so a client that does not read the
        // `domainError` member still branches sensibly.
        CratestackError::Domain(domain) => rpc_code_for_status(domain.status_u16()),
    }
}

/// The RPC code an HTTP error status stands for: what a
/// [`DomainError`](crate::DomainError) answers with beside its own code.
pub const fn rpc_code_for_status(status: u16) -> &'static str {
    match status {
        401 => "unauthenticated",
        403 => "permission_denied",
        404 | 410 => "not_found",
        409 => "conflict",
        412 | 428 => "failed_precondition",
        429 => "resource_exhausted",
        503 | 504 => "unavailable",
        400..=499 => "invalid_argument",
        _ => "internal",
    }
}

/// Map a `CratestackErrorResponse.code` string (screaming-snake, REST-
/// binding vocabulary) to the stable gRPC-style code the RPC binding
/// emits.
pub fn cratestack_error_code_to_rpc_code(code: &str) -> &'static str {
    match code {
        "BAD_REQUEST"
        | "NOT_ACCEPTABLE"
        | "UNSUPPORTED_MEDIA_TYPE"
        | "VALIDATION_ERROR"
        | "CODEC_ERROR" => "invalid_argument",
        "UNAUTHORIZED" => "unauthenticated",
        "FORBIDDEN" => "permission_denied",
        "NOT_FOUND" => "not_found",
        "CONFLICT" => "conflict",
        "TRANSACTION_ABORTED" => "aborted",
        "PRECONDITION_FAILED" => "failed_precondition",
        "DATABASE_ERROR" | "INTERNAL_ERROR" => "internal",
        "UNAVAILABLE" => "unavailable",
        "TOO_MANY_REQUESTS" => "resource_exhausted",
        _ => "internal",
    }
}

/// The inverse of [`cratestack_error_code_to_rpc_code`]: the REST-binding
/// code an RPC code stands for, so a client can carry an RPC error in the
/// REST envelope and read the same code back. Where several REST codes
/// share one RPC code (`invalid_argument`, `internal`) the canonical one is
/// returned; an unknown code is `INTERNAL_ERROR`, as in the forward map.
pub fn rpc_code_to_cratestack_error_code(code: &str) -> &'static str {
    match code {
        "invalid_argument" => "BAD_REQUEST",
        "unauthenticated" => "UNAUTHORIZED",
        "permission_denied" => "FORBIDDEN",
        "not_found" => "NOT_FOUND",
        "conflict" => "CONFLICT",
        "aborted" => "TRANSACTION_ABORTED",
        "failed_precondition" => "PRECONDITION_FAILED",
        "unavailable" => "UNAVAILABLE",
        "resource_exhausted" => "TOO_MANY_REQUESTS",
        _ => "INTERNAL_ERROR",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_inverse_map_round_trips_every_rpc_code() {
        for code in [
            "invalid_argument",
            "unauthenticated",
            "permission_denied",
            "not_found",
            "conflict",
            "aborted",
            "failed_precondition",
            "unavailable",
            "resource_exhausted",
            "internal",
        ] {
            let rest = rpc_code_to_cratestack_error_code(code);
            assert_eq!(cratestack_error_code_to_rpc_code(rest), code);
        }
    }
}
