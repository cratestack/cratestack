//! What a packed request that cannot be read is answered with.

use axum::extract::Request;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::Response;
use cratestack_codec_cbor::packed::{MEDIA_TYPE, Refused};
use cratestack_core::{
    CONTRACT_UNSUPPORTED_CODE, CONTRACT_UNSUPPORTED_REST_CODE, CratestackError,
    PAYLOAD_TYPE_NOT_ACCEPTABLE_CODE, PAYLOAD_TYPE_NOT_ACCEPTABLE_REST_CODE,
    PAYLOAD_TYPE_UNSUPPORTED_CODE, PAYLOAD_TYPE_UNSUPPORTED_REST_CODE,
};

use super::negotiate::drop_accept;
use crate::idempotency::unrecorded_response;
use crate::middleware_error::{middleware_coded_response, middleware_error_response_with_status};

/// Answers in the error type the request accepts; packed never carries one.
pub(super) struct Refusal {
    headers: HeaderMap,
    path: String,
}

impl Refusal {
    pub(super) fn of(req: &Request) -> Self {
        let mut headers = req.headers().clone();
        if !drop_accept(&mut headers, MEDIA_TYPE) {
            headers.remove(header::ACCEPT);
        }
        Self {
            headers,
            path: req.uri().path().to_owned(),
        }
    }

    pub(super) fn with(&self, refused: &Refused) -> Box<Response> {
        tracing::warn!(
            target: "cratestack",
            cratestack_operation = "packed",
            path = %self.path,
            status = refused.status,
            reason = %refused.reason,
            "refused a packed request",
        );
        let status = StatusCode::from_u16(refused.status).unwrap_or(StatusCode::BAD_REQUEST);
        if status == StatusCode::UPGRADE_REQUIRED {
            let code = (CONTRACT_UNSUPPORTED_CODE, CONTRACT_UNSUPPORTED_REST_CODE);
            let message = "the contract of this request is not accepted for this operation";
            return self.coded(status, code, message);
        }
        let error = CratestackError::BadRequest("invalid request payload".to_owned());
        unrecorded(middleware_error_response_with_status(
            &self.headers,
            &self.path,
            status,
            error,
        ))
    }

    pub(super) fn unsupported_type(&self) -> Box<Response> {
        self.coded(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            (
                PAYLOAD_TYPE_UNSUPPORTED_CODE,
                PAYLOAD_TYPE_UNSUPPORTED_REST_CODE,
            ),
            "the payload type of this request is not accepted for this operation",
        )
    }

    pub(super) fn not_acceptable(&self) -> Box<Response> {
        self.coded(
            StatusCode::NOT_ACCEPTABLE,
            (
                PAYLOAD_TYPE_NOT_ACCEPTABLE_CODE,
                PAYLOAD_TYPE_NOT_ACCEPTABLE_REST_CODE,
            ),
            "no payload type this request accepts is served for this operation",
        )
    }

    fn coded(
        &self,
        status: StatusCode,
        code: (&'static str, &'static str),
        message: &'static str,
    ) -> Box<Response> {
        unrecorded(middleware_coded_response(
            &self.headers,
            &self.path,
            status,
            code,
            message,
        ))
    }
}

fn unrecorded(response: Response) -> Box<Response> {
    Box::new(unrecorded_response(response))
}
