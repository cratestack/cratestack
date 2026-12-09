//! Errors from `GET /rpc/subscribe/{op_id}` before its stream starts:
//! always a JSON [`RpcErrorBody`] with the error's own status, whatever the
//! RPC codec.
//!
//! The SSE binding is JSON throughout (`super::sse`'s module doc), and its
//! clients send `Accept: text/event-stream`, which names no RPC codec: run
//! through the unary encoder's content negotiation, every refusal came back
//! as `406` instead of the `401`/`403` an `EventSource` client must act on.
//! A refusal's `WWW-Authenticate` challenges are kept (cratestack#1208).

use axum::http::{HeaderValue, header};
use axum::response::Response;
use cratestack_core::CratestackError;
use cratestack_core::rpc::RpcErrorBody;

/// The subscribe endpoint's error response.
pub fn encode_subscribe_error(error: &CratestackError) -> Response {
    let body = serde_json::to_vec(&RpcErrorBody::from_cratestack(error))
        .unwrap_or_else(|_| br#"{"code":"internal","message":"encode failure"}"#.to_vec());
    let mut response = Response::new(axum::body::Body::from(body));
    *response.status_mut() = error.status_code();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    // Every subscribe response, refusals included, varies on `Accept`: a
    // cache must not serve one binding's bytes (or a refusal made for a
    // different `Accept`) to another request.
    response
        .headers_mut()
        .append(header::VARY, HeaderValue::from_static("Accept"));
    crate::auth_challenge::attach(response, error.auth_challenges())
}

#[cfg(test)]
mod tests {
    use axum::body::to_bytes;
    use axum::http::{StatusCode, header};
    use cratestack_core::CratestackError;

    use super::encode_subscribe_error;

    #[tokio::test]
    async fn a_refusal_keeps_its_status_and_is_json() {
        let response = encode_subscribe_error(&CratestackError::Unauthorized("sign in".to_owned()));
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
        let vary: Vec<_> = response.headers().get_all(header::VARY).iter().collect();
        assert_eq!(vary.len(), 1, "Vary must appear once: {vary:?}");
        assert_eq!(vary[0], "Accept");
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["code"], "unauthenticated");
    }

    /// A domain error refusing a subscription open keeps its status and
    /// rides in the JSON body's `domainError` member: the subscribe endpoint
    /// has one encoding, so the application's raw body is not sent as is.
    #[tokio::test]
    async fn a_domain_refusal_keeps_its_status_and_member() {
        let error = cratestack_core::DomainError::json(410, "ORDER_GONE", r#"{"order":"o-1"}"#)
            .expect("a valid domain error")
            .into_error();
        let response = encode_subscribe_error(&error);
        assert_eq!(response.status(), StatusCode::GONE);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
        assert!(
            response
                .headers()
                .get(cratestack_core::DOMAIN_ERROR_HEADER)
                .is_none()
        );
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["code"], "not_found");
        let member = &body[cratestack_core::DOMAIN_ERROR_MEMBER];
        assert_eq!(member["status"], 410);
        assert_eq!(member["code"], "ORDER_GONE");
        assert_eq!(member["contentType"], "application/json");
        assert_eq!(member["body"], r#"{"order":"o-1"}"#);
    }
}
