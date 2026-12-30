//! A `String` that became an enum without numbers, across a contract lock: an
//! app built with the texts goes on sending and reading them, packed, with
//! compact keys and with names. A text that the enum does not have is refused.

mod compact_support;

use compact_support::{Anonymous, call, selector};
use cratestack::axum::Router;
use cratestack::compact::{COMPACT_CBOR, Direction, KeyTables};
use cratestack::{CodecSet, CratestackCodec, CratestackContext, CratestackError};
use cratestack_client_rust::{ClientConfig, CompactStart, CratestackClient};
use cratestack_codec_cbor::CborCodec;
use cratestack_codec_cbor::compact::{cbor_from_compact, cbor_to_compact};
use cratestack_codec_json::JsonCodec;
use serde_json::{Value, json};

mod new {
    cratestack::include_server_schema!(
        "tests/fixtures/retyped_enum_new.cstack",
        db = None,
        contracts = "tests/fixtures/retyped_enum_new.contracts.lock"
    );
}
mod old_app {
    cratestack::include_client_schema!("tests/fixtures/retyped_enum_old.cstack");
}

use new::cratestack_schema::{Cratestack, Kind, Note, State, procedures};
use old_app::cratestack_schema as app;

#[derive(Clone)]
struct Procedures;

fn note(kind: Kind) -> Note {
    Note {
        kind,
        state: Some(State::open),
        past: vec![State::closed, State::open],
        title: "hello".to_owned(),
    }
}

impl procedures::ProcedureRegistry for Procedures {
    async fn one(
        &self,
        _db: &Cratestack,
        _ctx: &CratestackContext,
        args: procedures::one::Args,
        _authorized: procedures::one::Authorized,
    ) -> Result<Note, CratestackError> {
        Ok(note(args.kind))
    }

    async fn all(
        &self,
        _db: &Cratestack,
        _ctx: &CratestackContext,
        _args: procedures::all::Args,
        _authorized: procedures::all::Authorized,
    ) -> Result<Vec<Note>, CratestackError> {
        Ok(vec![note(Kind::zebra), note(Kind::apple)])
    }

    async fn bare(
        &self,
        _db: &Cratestack,
        _ctx: &CratestackContext,
        _args: procedures::bare::Args,
        _authorized: procedures::bare::Authorized,
    ) -> Result<Kind, CratestackError> {
        Ok(Kind::zebra)
    }
}

fn router() -> Router {
    new::cratestack_schema::axum::rpc_router(
        Cratestack::builder().build(),
        Procedures,
        (),
        CodecSet::new(CborCodec, JsonCodec),
        Anonymous,
        cratestack::DEFAULT_BODY_LIMIT_BYTES,
    )
}

async fn installed_app() -> app::client::Client {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { cratestack::axum::serve(listener, router()).await.unwrap() });
    let runtime = CratestackClient::cbor(ClientConfig::new(base.parse().unwrap()));
    app::client::Client::with_packed(runtime, CompactStart::Always)
}

#[tokio::test]
async fn an_installed_app_that_packs_reads_the_names() {
    let client = installed_app().await;
    let ask = |kind: &str| app::procedures::one::Args {
        kind: kind.to_owned(),
    };
    let note = client.procedures().one(&ask("zebra")).await.unwrap();
    assert_eq!(
        (note.kind.as_str(), note.state.as_deref()),
        ("zebra", Some("open"))
    );
    assert_eq!(note.past, ["closed", "open"]);

    let all = app::procedures::all::Args {};
    let mut all = client.procedures().all(&all).await.unwrap();
    let mut kinds = Vec::new();
    while let Some(note) = all.recv().await {
        kinds.push(note.unwrap().kind);
    }
    assert_eq!(kinds, ["zebra", "apple"]);

    let bare = app::procedures::bare::Args {};
    assert_eq!(client.procedures().bare(&bare).await.unwrap(), "zebra");

    let error = client.procedures().one(&ask("lion")).await.unwrap_err();
    assert!(error.to_string().contains("400"), "{error}");
}

/// The tables and digests the installed app was generated with.
fn shipped() -> KeyTables {
    let source = include_str!("fixtures/retyped_enum_old.cstack");
    KeyTables::from_schema(&cratestack_parser::parse_schema(source).expect("parses"))
}

#[tokio::test]
async fn an_installed_app_reads_the_names_with_compact_keys_and_with_names() {
    let (old, router) = (shipped(), router());
    let wanted = json!({
        "kind": "apple", "state": "open", "past": ["closed", "open"], "title": "hello",
    });
    let keys = old.ops.iter().find(|k| k.op == "procedure.one").unwrap();
    let contract = selector(&keys.digest);
    let named = CborCodec.encode(&json!({ "kind": "apple" })).unwrap();
    let request = old.node(keys, Direction::Request);
    let compact = cbor_to_compact(&old, request, &named).unwrap();
    for (media, body) in [("application/cbor", named), (COMPACT_CBOR, compact)] {
        let headers = [
            ("content-type", media),
            ("accept", media),
            ("cratestack-contract", contract.as_str()),
        ];
        let answer = call(&router, "POST", "/rpc/procedure.one", &headers, body).await;
        assert_eq!(answer.status, 200, "{media}");
        assert_eq!(answer.header("content-type"), Some(media));
        let body = if media == COMPACT_CBOR {
            cbor_from_compact(&old, old.node(keys, Direction::Response), &answer.body).unwrap()
        } else {
            answer.body.to_vec()
        };
        assert_eq!(CborCodec.decode::<Value>(&body).unwrap(), wanted, "{media}");
    }
}
