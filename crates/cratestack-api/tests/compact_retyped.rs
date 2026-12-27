//! A `String` that became a `Uuid` or a `DateTime`, across a contract lock:
//! a client of the older contract reads texts where it always did, with
//! compact keys and with names, at every depth and in a stream, while the
//! current contract gets the 16 bytes. Its request, with the ids as text, is
//! accepted.

mod compact_support;

use compact_support::{Anonymous, call, digest_of, selector};
use cratestack::compact::{COMPACT_CBOR, COMPACT_CBOR_SEQ, Direction, KeyTables};
use cratestack::uuid::Uuid;
use cratestack::{CodecSet, CratestackCodec, CratestackContext, CratestackError, DateTime};
use cratestack_codec_cbor::compact::{cbor_from_compact, cbor_to_compact};
use cratestack_codec_cbor::{CborCodec, CborSeqChunkDecoder};
use cratestack_codec_json::JsonCodec;
use serde_json::{Value, json};

mod new {
    cratestack::include_server_schema!(
        "tests/fixtures/retyped_new.cstack",
        db = None,
        contracts = "tests/fixtures/retyped_new.contracts.lock"
    );
}

use new::cratestack_schema::{Cratestack, Note, Notes, procedures};

const ID: &str = "0192f0c1-2b3c-7d4e-8f90-a1b2c3d4e5f6";
const CBOR: &str = "application/cbor";
const SEQ: &str = "application/cbor-seq";

fn id() -> Uuid {
    ID.parse().expect("uuid")
}

fn note(id: Uuid) -> Note {
    Note {
        id,
        parent: Some(id),
        tags: vec![id],
        at: DateTime::from_unix(1_798_378_933, 0).expect("in range"),
        // Sixteen characters: a text is never taken for a `Uuid`.
        title: "sixteen letters!".to_owned(),
    }
}

fn note_text() -> Value {
    json!({
        "id": ID, "parent": ID, "tags": [ID],
        "at": "2026-12-27T13:42:13Z", "title": "sixteen letters!",
    })
}

#[derive(Clone)]
struct Procedures;

macro_rules! answers {
    ($($name:ident, $args:ident => $value:expr;)*) => {
        $(fn $name(
            &self,
            _db: &Cratestack,
            _ctx: &CratestackContext,
            $args: procedures::$name::Args,
            _authorized: procedures::$name::Authorized,
        ) -> impl core::future::Future<
            Output = Result<procedures::$name::Output, CratestackError>,
        > + Send {
            async move { Ok($value) }
        })*
    };
}

impl procedures::ProcedureRegistry for Procedures {
    answers! {
        one, args => note(args.id);
        all, _args => vec![note(id())];
        nested, args => Notes { items: args.ids.into_iter().map(note).collect() };
        bare, _args => id();
    }

    fn feed(
        &self,
        _db: &Cratestack,
        _ctx: &CratestackContext,
        _args: procedures::feed::Args,
        _authorized: procedures::feed::Authorized,
    ) -> impl cratestack::futures::Stream<Item = Result<Note, CratestackError>> + Send {
        cratestack::futures::stream::iter([Ok(note(id())), Ok(note(id()))])
    }
}

fn router() -> cratestack::axum::Router {
    new::cratestack_schema::axum::rpc_router(
        Cratestack::builder().build(),
        Procedures,
        (),
        CodecSet::new(CborCodec, JsonCodec),
        Anonymous,
        cratestack::DEFAULT_BODY_LIMIT_BYTES,
    )
}

/// The tables the shipped client was generated with.
fn shipped() -> KeyTables {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/retyped_old.cstack"
    );
    let source = std::fs::read_to_string(path).expect("old fixture");
    KeyTables::from_schema(&cratestack_parser::parse_schema(&source).expect("parses"))
}

fn cases() -> [(&'static str, Value, Value); 4] {
    [
        ("one", json!({ "id": ID }), note_text()),
        ("all", json!({}), json!([note_text()])),
        (
            "nested",
            json!({ "ids": [ID] }),
            json!({ "items": [note_text()] }),
        ),
        ("bare", json!({}), json!(ID)),
    ]
}

#[tokio::test]
async fn an_older_client_with_compact_keys_reads_texts() {
    let (old, router) = (shipped(), router());
    for (name, args, wanted) in cases() {
        let op = format!("procedure.{name}");
        let keys = old.ops.iter().find(|k| k.op == op).expect("op");
        let named = CborCodec.encode(&args).expect("encodes");
        let body = cbor_to_compact(&old, old.node(keys, Direction::Request), &named).expect("ok");
        let contract = selector(&keys.digest);
        let headers = [
            ("content-type", COMPACT_CBOR),
            ("accept", COMPACT_CBOR),
            ("cratestack-contract", contract.as_str()),
        ];
        let answer = call(&router, "POST", &format!("/rpc/{op}"), &headers, body).await;
        assert_eq!(answer.status, 200, "{op}");
        assert_eq!(answer.header("content-type"), Some(COMPACT_CBOR), "{op}");
        let node = old.node(keys, Direction::Response);
        let named = cbor_from_compact(&old, node, &answer.body).expect("ok");
        assert_eq!(
            CborCodec.decode::<Value>(&named).expect("json"),
            wanted,
            "{op}"
        );
    }
}

#[tokio::test]
async fn an_older_client_with_names_reads_texts_and_a_current_one_bytes() {
    let (old, router) = (shipped(), router());
    for (name, args, wanted) in cases() {
        let op = format!("procedure.{name}");
        let path = format!("/rpc/{op}");
        let body = CborCodec.encode(&args).expect("encodes");
        let ask = async |digest: &[u8; 32]| {
            let contract = selector(digest);
            let headers = [
                ("content-type", CBOR),
                ("accept", CBOR),
                ("cratestack-contract", contract.as_str()),
            ];
            call(&router, "POST", &path, &headers, body.clone()).await
        };
        let keys = old.ops.iter().find(|k| k.op == op).expect("op");
        let answer = ask(&keys.digest).await;
        assert_eq!(answer.header("content-type"), Some(CBOR), "{op}");
        assert_eq!(
            CborCodec.decode::<Value>(&answer.body).expect("json"),
            wanted,
            "{op}"
        );

        let current = digest_of(new::cratestack_schema::OP_CONTRACTS, &op);
        let answer = ask(&current).await;
        let holds = |needle: &[u8]| answer.body.windows(needle.len()).any(|w| w == needle);
        assert!(holds(id().as_bytes()) && !holds(ID.as_bytes()), "{op}");
    }
}

#[tokio::test]
async fn the_items_of_a_stream_hold_texts_too() {
    items_hold_texts("procedure.feed").await;
}

/// A plain list answered as a sequence, which is how the generated RPC client
/// asks for every list.
#[tokio::test]
async fn the_items_of_a_list_read_as_a_sequence_hold_texts_too() {
    items_hold_texts("procedure.all").await;
}

async fn items_hold_texts(op: &str) {
    let (old, router) = (shipped(), router());
    let keys = old.ops.iter().find(|k| k.op == op).expect("op");
    let contract = selector(&keys.digest);
    for accept in [COMPACT_CBOR_SEQ, SEQ] {
        let headers = [
            ("content-type", CBOR),
            ("accept", accept),
            ("cratestack-contract", contract.as_str()),
        ];
        let answer = call(&router, "POST", &format!("/rpc/{op}"), &headers, vec![0xa0]).await;
        assert_eq!(answer.header("content-type"), Some(accept));
        let items = CborSeqChunkDecoder::new()
            .feed_chunk(&answer.body)
            .expect("items");
        assert!(!items.is_empty());
        for item in items {
            let node = old.node(keys, Direction::Response);
            let named = if accept == SEQ {
                item.to_vec()
            } else {
                cbor_from_compact(&old, node, &item).expect("ok")
            };
            assert_eq!(
                CborCodec.decode::<Value>(&named).expect("json"),
                note_text()
            );
        }
    }
}

#[tokio::test]
async fn an_id_that_is_no_uuid_is_refused() {
    let body = CborCodec.encode(&json!({ "id": "n-1" })).expect("encodes");
    let headers = [("content-type", CBOR), ("accept", CBOR)];
    let answer = call(&router(), "POST", "/rpc/procedure.one", &headers, body).await;
    assert_eq!(answer.status, 400);
}
