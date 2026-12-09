use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use cratestack_core::{CratestackError, RouteTransportCapabilities};
use serde::Serialize;

use super::http_transport::HttpTransport;
use super::internal::fallback_error_response;
use super::media_type::select_transport_response_content_type;

pub fn encode_transport_result<TTransport, TValue>(
    transport: &TTransport,
    headers: &HeaderMap,
    result: Result<TValue, CratestackError>,
) -> Response
where
    TTransport: HttpTransport,
    TValue: Serialize,
{
    encode_transport_result_with_status_for(
        transport,
        headers,
        &RouteTransportCapabilities {
            request_types: &[],
            response_types: &[],
            default_response_type: "",
            supports_sequence_response: false,
        },
        StatusCode::OK,
        result,
    )
}

pub fn encode_transport_result_with_status<TTransport, TValue>(
    transport: &TTransport,
    headers: &HeaderMap,
    success_status: StatusCode,
    result: Result<TValue, CratestackError>,
) -> Response
where
    TTransport: HttpTransport,
    TValue: Serialize,
{
    encode_transport_result_with_status_for(
        transport,
        headers,
        &RouteTransportCapabilities {
            request_types: &[],
            response_types: &[],
            default_response_type: "",
            supports_sequence_response: false,
        },
        success_status,
        result,
    )
}

pub fn encode_transport_result_with_status_for<TTransport, TValue>(
    transport: &TTransport,
    headers: &HeaderMap,
    capabilities: &RouteTransportCapabilities,
    success_status: StatusCode,
    result: Result<TValue, CratestackError>,
) -> Response
where
    TTransport: HttpTransport,
    TValue: Serialize,
{
    // Before negotiation: a domain error's body has one encoding, its own.
    if let Some(response) = crate::domain_error::answer_result(&result) {
        return response;
    }
    let content_type =
        match select_transport_response_content_type(transport, headers, capabilities) {
            Ok(content_type) => content_type,
            Err(error) => return fallback_error_response(error),
        };
    match result {
        Ok(value) => transport
            .encode_response(content_type, success_status, &value)
            .unwrap_or_else(fallback_error_response),
        Err(error) => {
            let (error, tag) = crate::idempotency::answered(error);
            let status = error.status_code();
            let challenges = crate::auth_challenge::challenges_of(&error);
            let body = error.into_response();
            let response = transport
                .encode_response(content_type, status, &body)
                .unwrap_or_else(fallback_error_response);
            let response = crate::auth_challenge::attach(response, &challenges);
            crate::idempotency::with_tag(tag, response)
        }
    }
}

#[cfg(test)]
mod tests;
