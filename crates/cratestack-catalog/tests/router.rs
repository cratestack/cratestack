//! `Catalog::router` (feature `axum`): the route answers what `Catalog::response` answers, every
//! method reaches it, and merged beside a closed API it needs no credential.

mod support;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use cratestack_catalog::WELL_KNOWN_PATH;
use http_body_util::BodyExt;
use support::catalog;
use tower::ServiceExt;

/// A stand-in for a service's authentication: refuses every request it sees.
async fn refuse_all(_request: Request<Body>, _next: Next) -> Response {
    StatusCode::UNAUTHORIZED.into_response()
}

/// The catalogue merged beside an API behind authentication, as a service mounts it.
fn app() -> Router {
    let api = Router::new()
        .route("/v1/orders", get(|| async { "orders" }))
        .layer(middleware::from_fn(refuse_all));
    api.merge(catalog().router())
}

async fn send(
    method: Method,
    uri: &str,
    headers: &[(&str, &str)],
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let mut request = Request::builder().method(method).uri(uri);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = app()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let (parts, body) = response.into_parts();
    (
        parts.status,
        parts.headers,
        body.collect().await.unwrap().to_bytes().to_vec(),
    )
}

#[tokio::test]
async fn the_route_serves_the_answer_of_response() {
    let catalog = catalog();
    let (status, headers, body) = send(Method::GET, WELL_KNOWN_PATH, &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, catalog.body().to_vec());
    assert_eq!(headers[header::ETAG], catalog.etag());
    assert_eq!(headers[header::CONTENT_LENGTH], body.len().to_string());

    let (status, head_headers, body) = send(Method::HEAD, WELL_KNOWN_PATH, &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.is_empty());
    assert_eq!(
        head_headers[header::CONTENT_TYPE],
        headers[header::CONTENT_TYPE]
    );

    let etag = catalog.etag().to_str().unwrap().to_owned();
    let (status, _, body) = send(Method::GET, WELL_KNOWN_PATH, &[("if-none-match", &etag)]).await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert!(body.is_empty());
}

#[tokio::test]
async fn every_other_method_reaches_the_405_of_the_crate() {
    for method in [Method::POST, Method::PUT, Method::DELETE, Method::OPTIONS] {
        let (status, headers, _) = send(method.clone(), WELL_KNOWN_PATH, &[]).await;
        assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED, "{method}");
        assert_eq!(headers[header::ALLOW], "GET, HEAD", "{method}");
    }
}

#[tokio::test]
async fn the_catalogue_needs_no_credential_while_the_api_stays_closed() {
    let (status, _, public) = send(Method::GET, WELL_KNOWN_PATH, &[]).await;
    assert_eq!(status, StatusCode::OK);
    let (status, ..) = send(Method::GET, "/v1/orders", &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, with_token) = send(
        Method::GET,
        WELL_KNOWN_PATH,
        &[("authorization", "Bearer nope")],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(with_token, public);
}
