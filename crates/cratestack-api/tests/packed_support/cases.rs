// What `packed_rpc.rs` and `packed_rest.rs` have in common, included by both: the
// procedures over the fixture, a server that logs both content types, the calls.

use std::sync::{Arc, Mutex};

use cli::cratestack_schema as wire;
use cratestack::axum::extract::Request;
use cratestack::axum::middleware::{Next, from_fn};
use cratestack::compact::COMPACT_CBOR_SEQ;
use cratestack::{CodecSet, CratestackContext, CratestackError, DateTime};
use cratestack_client_rust::{ClientConfig, CompactStart, CratestackClient};
use cratestack_codec_cbor::CborCodec;
use cratestack_codec_cbor::packed::MEDIA_TYPE as PACKED;
use cratestack_codec_json::JsonCodec;
use srv::cratestack_schema as schema;

const CBOR: &str = "application/cbor";

#[derive(Clone)]
struct Anonymous;

impl cratestack::AuthProvider for Anonymous {
    type Error = CratestackError;

    fn authenticate(
        &self,
        _request: &cratestack::RequestContext<'_>,
    ) -> impl core::future::Future<Output = Result<CratestackContext, CratestackError>> + Send
    {
        core::future::ready(Ok(CratestackContext::anonymous()))
    }
}

#[derive(Clone)]
struct Procedures;

macro_rules! answers {
    ($($name:ident, $args:ident => $value:expr;)*) => {
        $(async fn $name(
            &self,
            _db: &schema::Cratestack,
            _ctx: &CratestackContext,
            $args: schema::procedures::$name::Args,
            _authorized: schema::procedures::$name::Authorized,
        ) -> Result<schema::procedures::$name::Output, CratestackError> {
            $value
        })*
    };
}

fn extra() -> cratestack::Value {
    serde_json::from_value(serde_json::json!({"b": [1, null], "a": 1.5})).unwrap()
}

fn rows(n: i64) -> Vec<schema::Row> {
    (0..n).map(row).collect()
}

fn row(n: i64) -> schema::Row {
    schema::Row {
        title: format!("Row {n}"),
        id: cratestack::uuid::Uuid::from_u128(n as u128 + 1),
        at: DateTime::from_unix(1_798_378_933 + n, 0).expect("in range"),
        amount: cratestack::BigInt::from(9_000_000_000 + n),
        price: "12.50".parse().expect("decimal"),
        color: schema::Color::green,
        count: n,
        done: n % 2 == 0,
        data: vec![n as u8; 3],
        extra: (n == 1).then(|| extra().into()),
        note: (n == 2).then(|| "seen".to_owned()),
        tags: vec![schema::Tag { label: "x".to_owned(), weight: Some(0.5) }; n as usize],
    }
}

impl schema::procedures::ProcedureRegistry for Procedures {
    answers! {
        echo, args => Ok(args.ask);
        rows, args => Ok(rows(args.limit));
        page, args => Ok(cratestack::Page {
            items: rows(args.limit),
            total_count: Some(9),
            page_info: Default::default(),
        });
        nothing, _args => Ok(None);
        boom, args => Err(CratestackError::NotFound(format!("no {}", args.limit)));
    }

    fn ticks(
        &self,
        _db: &schema::Cratestack,
        _ctx: &CratestackContext,
        args: schema::procedures::ticks::Args,
        _authorized: schema::procedures::ticks::Authorized,
    ) -> impl cratestack::futures::Stream<Item = Result<schema::Row, CratestackError>> + Send
    {
        cratestack::futures::stream::iter(rows(args.limit).into_iter().map(Ok))
    }
}

/// `(request, answer)` content types and the answer's length of each call.
type Log = Arc<Mutex<Vec<(String, String, usize)>>>;

async fn spawn() -> (reqwest::Url, Log) {
    let log = Log::default();
    let seen = log.clone();
    let app = router().layer(from_fn(move |request: Request, next: Next| {
        let seen = seen.clone();
        async move {
            let kind = |headers: &cratestack::axum::http::HeaderMap| {
                let value = headers.get("content-type");
                value.map_or(String::new(), |v| v.to_str().unwrap().to_owned())
            };
            let sent = kind(request.headers());
            let (parts, body) = next.run(request).await.into_parts();
            let body = cratestack::axum::body::to_bytes(body, 1 << 20).await.unwrap();
            seen.lock().unwrap().push((sent, kind(&parts.headers), body.len()));
            cratestack::axum::response::Response::from_parts(parts, cratestack::axum::body::Body::from(body))
        }
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { cratestack::axum::serve(listener, app).await.unwrap() });
    (base.parse().unwrap(), log)
}

fn client(base: &reqwest::Url, start: Option<CompactStart>) -> wire::client::Client {
    let runtime = CratestackClient::cbor(ClientConfig::new(base.clone()));
    match start {
        Some(start) => wire::client::Client::with_packed(runtime, start),
        None => wire::client::Client::new(runtime),
    }
}

fn json<T: serde::Serialize>(value: &T) -> serde_json::Value {
    serde_json::to_value(value).unwrap()
}

#[tokio::test]
async fn every_type_comes_back_as_it_was_sent_and_the_body_is_smaller() {
    use wire::procedures::{echo, nothing, page};
    let (base, log) = spawn().await;
    let packed = client(&base, Some(CompactStart::Always));
    let named = client(&base, None);
    let rows = list!(packed, 3);
    let plain = list!(named, 3);
    assert_eq!(json(&rows), json(&plain));
    assert_eq!(json(&rows), json(&crate::rows(3)));

    let ask = wire::Ask { after: Some(rows[1].id), rows };
    let sent = json(&ask);
    let back = call!(packed, echo, &echo::Args { ask }).unwrap();
    assert_eq!(json(&back), sent);
    let page = call!(packed, page, &page::Args { limit: 2 }).unwrap();
    assert_eq!((page.items.len(), page.total_count), (2, Some(9)));
    let none = call!(packed, nothing, &nothing::Args {}).unwrap();
    assert!(none.is_none());

    let log = log.lock().unwrap();
    let kinds = |at: usize| (log[at].0.as_str(), log[at].1.as_str());
    assert_eq!(kinds(0), (PACKED, PACKED));
    assert_ne!(kinds(1).1, PACKED);
    for at in 2..5 {
        assert_eq!(kinds(at), (PACKED, PACKED), "{at}");
    }
    assert!(log[0].2 * 3 < log[1].2, "{} {}", log[0].2, log[1].2);
}

#[tokio::test]
async fn an_adaptive_client_waits_for_the_first_packed_answer() {
    let (base, log) = spawn().await;
    let client = client(&base, Some(CompactStart::Adaptive));
    for _ in 0..2 {
        list!(client, 1);
    }
    let log = log.lock().unwrap();
    let kinds: Vec<_> = log.iter().map(|l| (l.0.as_str(), l.1.as_str())).collect();
    assert_eq!(kinds, [(CBOR, PACKED), (PACKED, PACKED)]);
}

#[tokio::test]
async fn an_error_keeps_its_names_and_its_class() {
    let (base, log) = spawn().await;
    let client = client(&base, Some(CompactStart::Always));
    let args = wire::procedures::boom::Args { limit: 4 };
    let error = call!(client, boom, &args).unwrap_err();
    assert!(error.to_string().contains("404"), "{error}");
    let log = log.lock().unwrap();
    assert_eq!((log[0].0.as_str(), log[0].1.as_str()), (PACKED, CBOR));
}
