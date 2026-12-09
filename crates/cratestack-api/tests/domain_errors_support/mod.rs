//! Shared by `domain_errors_{rest,rpc}.rs`: the application error body every
//! case expects back byte for byte, the errors a procedure returns, the auth
//! provider and the loopback server of both fixtures.

#![allow(dead_code)]

use cratestack::{CratestackContext, CratestackError, DomainError};

/// meta-whatsapp-rs's public error body (roadmap U1, decision D16), with a
/// non-ASCII character and a member order a re-serialization would change.
pub const BODY: &str = r#"{"error":{"code":"customer_service_window_closed","message":"More than 24 hours since the customer's last message: send a template.","retryable":false,"may_have_been_sent":false,"field":null,"step":null,"resumable":null,"graph":{"code":131047,"subcode":null,"fbtrace_id":"AbCdEf","details":"…"},"request_id":"req_01J8Z6Q4M3"}}"#;

pub const CODE: &str = "customer_service_window_closed";

/// The error a procedure returns for `kind`: `"gone"` is the 410 domain error
/// with a `Retry-After`; `"bad_gateway"` a 502 in plain text; anything else
/// an ordinary validation error.
pub fn error_for(kind: &str) -> CratestackError {
    match kind {
        "gone" => DomainError::json(410, CODE, BODY)
            .and_then(|domain| domain.with_header("Retry-After", "120"))
            .expect("a valid domain error")
            .into_error(),
        "bad_gateway" => DomainError::new(502, "graph_unreachable", "text/plain", "upstream down")
            .expect("a valid domain error")
            .into_error(),
        _ => CratestackError::Validation("bad kind".into()),
    }
}

#[derive(Clone)]
pub struct Anyone;

impl cratestack::AuthProvider for Anyone {
    type Error = CratestackError;

    fn authenticate(
        &self,
        _: &cratestack::RequestContext<'_>,
    ) -> impl core::future::Future<Output = Result<CratestackContext, Self::Error>> + Send {
        core::future::ready(Ok(CratestackContext::authenticated([(
            "id".to_owned(),
            cratestack::Value::Int(1),
        )])))
    }
}

/// Serves `router` on a loopback port.
pub async fn serve(router: cratestack::axum::Router) -> std::net::SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        cratestack::axum::serve(listener, router).await.unwrap();
    });
    // rustls 0.23.48 deprecates ring's provider (no post-quantum key exchange);
    // ring is chosen here on purpose (cratestack#440): aws-lc-rs is cratestack#334.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    addr
}

/// Asserts `domain` is the `"gone"` error, its body byte for byte.
pub fn assert_gone(domain: Option<&DomainError>) {
    let domain = domain.expect("a domain error");
    assert_eq!(domain.status().as_u16(), 410);
    assert_eq!(domain.code(), CODE);
    assert_eq!(domain.content_type(), "application/json");
    assert_eq!(domain.body_bytes(), BODY.as_bytes());
}
