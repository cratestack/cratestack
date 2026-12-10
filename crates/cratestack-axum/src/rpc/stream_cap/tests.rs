use std::net::IpAddr;

use axum::body::to_bytes;
use axum::http::{Extensions, StatusCode};
use cratestack_core::{CratestackContext, CratestackError, SubscriptionStream, Value};
use futures_util::stream;

use super::*;
use crate::rpc::{SubscribeBinding, encode_subscribe_error, serve_subscription_admitted};

fn extensions(limit: usize) -> Extensions {
    let mut extensions = Extensions::new();
    extensions.insert(SubscribeStreamCap::new(limit));
    extensions
}

fn user(id: i64) -> CratestackContext {
    CratestackContext::authenticated([("id".to_owned(), Value::Int(id))])
}

fn ip(text: &str) -> Option<IpAddr> {
    Some(text.parse().unwrap())
}

fn admit(extensions: &Extensions, ctx: &CratestackContext) -> StreamSlot {
    admit_subscribe_stream(extensions, ctx, ip("192.0.2.1"))
        .expect("admitted")
        .expect("a cap is installed")
}

fn items(values: Vec<Result<i64, CratestackError>>) -> SubscriptionStream<i64> {
    Box::pin(stream::iter(values))
}

#[test]
fn without_a_cap_nothing_is_counted() {
    let none = admit_subscribe_stream(&Extensions::new(), &user(1), None).unwrap();
    assert!(none.is_none());
}

#[tokio::test]
async fn the_n_plus_first_open_is_refused_as_resource_exhausted() {
    let ext = extensions(2);
    let ctx = user(1);
    let _a = admit(&ext, &ctx);
    let _b = admit(&ext, &ctx);
    let refused = admit_subscribe_stream(&ext, &ctx, None).unwrap_err();
    assert!(matches!(refused, CratestackError::TooManyRequests(_)));
    let response = encode_subscribe_error(&refused);
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(body["code"], "resource_exhausted");
}

#[test]
fn another_principal_is_unaffected() {
    let ext = extensions(1);
    let _one = admit(&ext, &user(1));
    assert!(admit_subscribe_stream(&ext, &user(1), None).is_err());
    let _two = admit(&ext, &user(2));
}

#[test]
fn an_anonymous_caller_is_counted_by_ip() {
    let ext = extensions(1);
    let anonymous = CratestackContext::anonymous();
    let _first = admit_subscribe_stream(&ext, &anonymous, ip("192.0.2.1"))
        .unwrap()
        .expect("admitted");
    assert!(admit_subscribe_stream(&ext, &anonymous, ip("192.0.2.1")).is_err());
    let _other = admit_subscribe_stream(&ext, &anonymous, ip("192.0.2.2"));
    assert!(_other.is_ok(), "another address has its own count");
    let forwarded = CratestackContext::anonymous().with_client_ip("198.51.100.7");
    assert!(admit_subscribe_stream(&ext, &forwarded, ip("192.0.2.1")).is_ok());
}

#[test]
fn the_key_function_is_configurable() {
    let mut ext = Extensions::new();
    ext.insert(SubscribeStreamCap::new(1).with_principal_key(|_| Some("shared".to_owned())));
    let _one = admit(&ext, &user(1));
    assert!(admit_subscribe_stream(&ext, &user(2), None).is_err());
}

/// Every binding frees on every kind of end.
#[tokio::test]
async fn the_slot_frees_however_the_stream_ends() {
    for binding in [SubscribeBinding::Sse, SubscribeBinding::CborSeq] {
        let ext = extensions(1);
        let ctx = user(1);
        let open = |values| async move { Ok(items(values)) };

        // The server ends the stream: it is read to its end.
        let slot = admit(&ext, &ctx);
        let response =
            serve_subscription_admitted(binding, &ext, Some(slot), open(vec![Ok(1)])).await;
        assert!(
            admit_subscribe_stream(&ext, &ctx, None).is_err(),
            "held while open"
        );
        to_bytes(response.into_body(), usize::MAX).await.unwrap();
        drop(admit(&ext, &ctx));

        // The stream ends with an error frame.
        let slot = admit(&ext, &ctx);
        let error = CratestackError::Internal("boom".to_owned());
        let response =
            serve_subscription_admitted(binding, &ext, Some(slot), open(vec![Ok(1), Err(error)]))
                .await;
        to_bytes(response.into_body(), usize::MAX).await.unwrap();
        drop(admit(&ext, &ctx));

        // The client goes away mid-stream: the body is dropped unread.
        let slot = admit(&ext, &ctx);
        let pending: SubscriptionStream<i64> = Box::pin(stream::pending());
        let response =
            serve_subscription_admitted(binding, &ext, Some(slot), async { Ok(pending) }).await;
        assert!(admit_subscribe_stream(&ext, &ctx, None).is_err());
        drop(response);
        drop(admit(&ext, &ctx));

        // The open itself fails: the slot goes with the refusal.
        let slot = admit(&ext, &ctx);
        let failed = serve_subscription_admitted::<i64, _>(binding, &ext, Some(slot), async {
            Err(CratestackError::NotFound("gone".to_owned()))
        })
        .await;
        assert_eq!(failed.status(), StatusCode::NOT_FOUND);
        drop(admit(&ext, &ctx));
    }
}
