//! `Catalog::response`, with no axum: the headers, `HEAD`, the cache validators, the methods.

mod support;

use cratestack_catalog::PROFILE;
use http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use serde_json::json;
use support::{catalog, example, section};

fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
    let mut map = HeaderMap::new();
    for (name, value) in pairs {
        map.append(*name, HeaderValue::from_str(value).unwrap());
    }
    map
}

#[test]
fn get_answers_the_document_with_the_profile_and_the_headers_of_the_reference() {
    let catalog = catalog();
    let response = catalog.response(&Method::GET, &HeaderMap::new());
    assert_eq!(response.status(), StatusCode::OK);
    let h = response.headers();
    assert_eq!(
        h[header::CONTENT_TYPE],
        format!("application/linkset+json; profile=\"{PROFILE}\"")
    );
    assert_eq!(
        h[header::LINK],
        "<https://api.example.test/.well-known/api-catalog>; rel=\"api-catalog\""
    );
    assert_eq!(h[header::CACHE_CONTROL], "public, max-age=300");
    assert_eq!(h[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert_eq!(h[header::ETAG], catalog.etag());
    assert_eq!(h[header::CONTENT_LENGTH], catalog.body().len().to_string());
    assert_eq!(response.body(), catalog.body());
}

#[test]
fn head_has_the_headers_of_get_and_no_body() {
    let catalog = catalog();
    let get = catalog.response(&Method::GET, &HeaderMap::new());
    let head = catalog.response(&Method::HEAD, &HeaderMap::new());
    assert_eq!(head.status(), StatusCode::OK);
    assert!(head.body().is_empty());
    assert_eq!(head.headers(), get.headers());
}

#[test]
fn a_matching_etag_is_a_304_with_no_body_and_a_stale_one_is_a_200() {
    let catalog = catalog();
    let etag = catalog.etag().to_str().unwrap().to_owned();
    for value in [
        etag.clone(),
        format!("W/{etag}"),
        format!("\"other\", {etag}"),
        format!("\"nope\", W/{etag}"),
        "*".to_owned(),
    ] {
        for method in [Method::GET, Method::HEAD] {
            let answer = catalog.response(&method, &headers(&[("if-none-match", &value)]));
            assert_eq!(answer.status(), StatusCode::NOT_MODIFIED, "{value}");
            assert!(answer.body().is_empty());
            assert_eq!(answer.headers()[header::ETAG], etag.as_str());
            assert!(answer.headers().contains_key(header::LINK));
            assert!(answer.headers().contains_key(header::CACHE_CONTROL));
            assert!(!answer.headers().contains_key(header::CONTENT_TYPE));
        }
    }
    // A tag on a second `If-None-Match` line counts too.
    let two_lines = headers(&[("if-none-match", "\"a\""), ("if-none-match", &etag)]);
    assert_eq!(
        catalog.response(&Method::GET, &two_lines).status(),
        StatusCode::NOT_MODIFIED
    );
    let stale = catalog.response(&Method::GET, &headers(&[("if-none-match", "\"stale\"")]));
    assert_eq!(stale.status(), StatusCode::OK);
    assert_eq!(stale.body(), catalog.body());
}

#[test]
fn any_other_method_is_a_405_that_names_get_and_head() {
    let catalog = catalog();
    for method in [
        Method::POST,
        Method::PUT,
        Method::PATCH,
        Method::DELETE,
        Method::OPTIONS,
        Method::TRACE,
        Method::from_bytes(b"PROPFIND").unwrap(),
    ] {
        let answer = catalog.response(&method, &HeaderMap::new());
        assert_eq!(answer.status(), StatusCode::METHOD_NOT_ALLOWED, "{method}");
        assert_eq!(answer.headers()[header::ALLOW], "GET, HEAD", "{method}");
        assert!(answer.body().is_empty());
    }
}

#[test]
fn accept_and_a_credential_change_nothing() {
    let catalog = catalog();
    let plain = catalog.response(&Method::GET, &HeaderMap::new());
    let asked = catalog.response(
        &Method::GET,
        &headers(&[("accept", "text/html"), ("authorization", "Bearer nope")]),
    );
    assert_eq!(asked.status(), StatusCode::OK);
    assert_eq!(asked.headers(), plain.headers());
    assert_eq!(asked.body(), plain.body());
}

#[test]
fn max_age_is_the_sections() {
    let mut value = example();
    value["maxAgeSecs"] = json!(60);
    let catalog = cratestack_catalog::Catalog::from_section(&section(value)).unwrap();
    let answer = catalog.response(&Method::GET, &HeaderMap::new());
    assert_eq!(
        answer.headers()[header::CACHE_CONTROL],
        "public, max-age=60"
    );
}
