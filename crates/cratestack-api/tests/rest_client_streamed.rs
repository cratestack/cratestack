//! The generated REST client's `<procedure>_streamed` call
//! (cratestack#999) against the real generated server: the first item of a
//! `@stream` list arrives while the handler is still paused, a buffered list
//! replays through the same receiver, and a unary procedure gets no
//! streamed sibling.

use std::sync::Arc;
use std::time::Duration;

use cratestack::{CratestackContext, CratestackError};
use tokio::sync::Notify;

mod srv {
    cratestack::include_server_schema!("tests/fixtures/rest_streamed.cstack", db = None);
}
mod cli {
    cratestack::include_client_schema!("tests/fixtures/rest_streamed.cstack");
}

use cli::cratestack_schema as client_schema;
use srv::cratestack_schema as schema;

#[derive(Clone)]
struct Procedures {
    /// `ticks` yields item 0, waits for this, then yields the rest.
    release: Arc<Notify>,
}

impl schema::procedures::ProcedureRegistry for Procedures {
    fn ticks(
        &self,
        _db: &schema::Cratestack,
        _ctx: &CratestackContext,
        args: schema::procedures::ticks::Args,
        _authorized: schema::procedures::ticks::Authorized,
    ) -> impl cratestack::futures::Stream<Item = Result<schema::Item, CratestackError>> + Send {
        let release = self.release.clone();
        cratestack::async_stream::stream! {
            for id in 0..args.count {
                if id == 1 {
                    release.notified().await;
                }
                yield Ok(schema::Item { id, label: format!("tick {id}") });
            }
        }
    }

    fn list_items(
        &self,
        _db: &schema::Cratestack,
        _ctx: &CratestackContext,
        args: schema::procedures::list_items::Args,
        _authorized: schema::procedures::list_items::Authorized,
    ) -> impl core::future::Future<
        Output = Result<schema::procedures::list_items::Output, CratestackError>,
    > + Send {
        async move {
            Ok((0..args.limit)
                .map(|id| schema::Item {
                    id,
                    label: format!("item {id}"),
                })
                .collect())
        }
    }

    fn one(
        &self,
        _db: &schema::Cratestack,
        _ctx: &CratestackContext,
        args: schema::procedures::one::Args,
        _authorized: schema::procedures::one::Authorized,
    ) -> impl core::future::Future<Output = Result<schema::procedures::one::Output, CratestackError>>
    + Send {
        async move {
            Ok(schema::Item {
                id: args.id,
                label: "one".to_owned(),
            })
        }
    }
}

#[derive(Clone)]
struct Anonymous;

impl cratestack::AuthProvider for Anonymous {
    type Error = CratestackError;

    fn authenticate(
        &self,
        _request: &cratestack::RequestContext<'_>,
    ) -> impl core::future::Future<Output = Result<CratestackContext, Self::Error>> + Send {
        core::future::ready(Ok(CratestackContext::anonymous()))
    }
}

async fn spawn() -> (client_schema::client::Client, Arc<Notify>) {
    let release = Arc::new(Notify::new());
    let router = schema::axum::router(
        schema::Cratestack::builder().build(),
        Procedures {
            release: release.clone(),
        },
        (),
        cratestack_codec_cbor::CborCodec,
        Anonymous,
        cratestack::DEFAULT_BODY_LIMIT_BYTES,
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { cratestack::axum::serve(listener, router).await.unwrap() });
    let runtime = cratestack_client_rust::CratestackClient::cbor(
        cratestack_client_rust::ClientConfig::new(format!("http://{addr}").parse().unwrap()),
    );
    (client_schema::client::Client::new(runtime), release)
}

#[tokio::test]
async fn first_item_arrives_before_the_server_finishes() {
    let (client, release) = spawn().await;
    let args = client_schema::procedures::ticks::Args { count: 3 };
    let mut items = client
        .procedures()
        .ticks_streamed(&args, &[])
        .await
        .expect("the stream opens");

    // The handler is parked before item 1: a buffering client would hang here.
    let first = tokio::time::timeout(Duration::from_secs(5), items.recv())
        .await
        .expect("item 0 arrives while the server is still paused")
        .expect("an item")
        .expect("decoded");
    assert_eq!((first.id, first.label.as_str()), (0, "tick 0"));
    assert!(
        tokio::time::timeout(Duration::from_millis(200), items.recv())
            .await
            .is_err(),
        "item 1 must not exist before the handler is released"
    );

    release.notify_one();
    let mut rest = Vec::new();
    while let Some(item) = items.recv().await {
        rest.push(item.expect("decoded").id);
    }
    assert_eq!(rest, [1, 2]);
}

#[tokio::test]
async fn a_buffered_list_replays_through_the_receiver() {
    let (client, _release) = spawn().await;
    let args = client_schema::procedures::list_items::Args { limit: 3 };
    let mut items = client
        .procedures()
        .list_items_streamed(&args, &[])
        .await
        .expect("the stream opens");
    let mut labels = Vec::new();
    while let Some(item) = items.recv().await {
        labels.push(item.expect("decoded").label);
    }
    assert_eq!(labels, ["item 0", "item 1", "item 2"]);
    // The buffered call is unchanged beside it.
    let all = client.procedures().list_items(&args, &[]).await.unwrap();
    assert_eq!(all.len(), 3);
}

#[tokio::test]
async fn a_refused_call_fails_before_the_channel_opens() {
    // Nothing listens here: the open itself is an `Err`, not an empty stream.
    let runtime = cratestack_client_rust::CratestackClient::cbor(
        cratestack_client_rust::ClientConfig::new("http://127.0.0.1:1".parse().unwrap()),
    );
    let client = client_schema::client::Client::new(runtime);
    let args = client_schema::procedures::list_items::Args { limit: 1 };
    let opened = client.procedures().list_items_streamed(&args, &[]).await;
    assert!(opened.is_err());
}

#[tokio::test]
async fn a_unary_procedure_is_unchanged() {
    let (client, _release) = spawn().await;
    let args = client_schema::procedures::one::Args { id: 4 };
    assert_eq!(client.procedures().one(&args, &[]).await.unwrap().id, 4);
}
