//! Shared by `error_details_{rpc,rest}.rs`: the errors a procedure returns,
//! the auth provider and the loopback server of both fixtures.

#![allow(dead_code)]

use cratestack::{CratestackContext, CratestackError};
use serde_json::{Value, json};

/// The details every case expects back.
pub fn details() -> Value {
    json!({"at": 7, "offset": 12, "rule": "no-spaces", "code": "host_code_42"})
}

/// The error a procedure returns for `kind`.
pub fn error_for(kind: &str) -> CratestackError {
    match kind {
        "validation" => CratestackError::Validation("bad name".into()).with_details(details()),
        "conflict" => CratestackError::Conflict("taken".into()).with_details(details()),
        "forbidden" => CratestackError::Forbidden("no".into()).with_details(details()),
        "internal" => {
            CratestackError::Internal("SELECT secret FROM t".into()).with_details(details())
        }
        "plain" => CratestackError::Validation("bad name".into()),
        _ => CratestackError::Validation("big".into())
            .with_details(json!({"blob": "x".repeat(cratestack::MAX_ERROR_DETAILS_BYTES)})),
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
