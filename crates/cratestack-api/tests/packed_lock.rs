//! Packed across a contract lock: an app built with the older schema sends and
//! reads its own shape after the server's ids became `Uuid`, a field was added
//! and the list stopped sharing values. A shape nobody locked is refused.

mod compact_support;

use std::sync::Arc;

use compact_support::Anonymous;
use cratestack::axum::Router;
use cratestack::uuid::Uuid;
use cratestack::{CodecSet, CratestackContext, CratestackError, DateTime};
use cratestack_client_rust::{ClientConfig, CompactStart, CratestackClient};
use cratestack_codec_cbor::CborCodec;
use cratestack_codec_json::JsonCodec;

mod new {
    cratestack::include_server_schema!(
        "tests/fixtures/packed_lock_new.cstack",
        db = None,
        contracts = "tests/fixtures/packed_lock_new.contracts.lock"
    );
}
/// The same server without the lock: it serves its current shapes alone.
mod unlocked {
    cratestack::include_server_schema!("tests/fixtures/packed_lock_new.cstack", db = None);
}
mod old_app {
    cratestack::include_client_schema!("tests/fixtures/packed_lock_old.cstack");
}

use old_app::cratestack_schema as app;

const ID: &str = "0192f0c1-2b3c-7d4e-8f90-a1b2c3d4e5f6";

macro_rules! server {
    ($module:ident, $procedures:ident) => {{
        use $module::cratestack_schema as schema;

        #[derive(Clone)]
        struct $procedures;

        fn note(id: Uuid) -> schema::Note {
            schema::Note {
                id,
                parent: Some(id),
                at: DateTime::from_unix(1_798_378_933, 0).expect("in range"),
                colour: Some("red".to_owned()),
                title: "hello".to_owned(),
            }
        }

        impl schema::procedures::ProcedureRegistry for $procedures {
            async fn one(
                &self,
                _db: &schema::Cratestack,
                _ctx: &CratestackContext,
                args: schema::procedures::one::Args,
                _authorized: schema::procedures::one::Authorized,
            ) -> Result<schema::Note, CratestackError> {
                Ok(note(args.id))
            }

            async fn all(
                &self,
                _db: &schema::Cratestack,
                _ctx: &CratestackContext,
                _args: schema::procedures::all::Args,
                _authorized: schema::procedures::all::Authorized,
            ) -> Result<Vec<schema::Note>, CratestackError> {
                Ok(vec![note(ID.parse().expect("uuid")); 2])
            }
        }

        schema::axum::rpc_router(
            schema::Cratestack::builder().build(),
            $procedures,
            (),
            CodecSet::new(CborCodec, JsonCodec),
            Anonymous,
            cratestack::DEFAULT_BODY_LIMIT_BYTES,
        )
    }};
}

async fn installed_app(router: Router) -> app::client::Client {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { cratestack::axum::serve(listener, router).await.unwrap() });
    let runtime = CratestackClient::cbor(ClientConfig::new(base.parse().unwrap()));
    app::client::Client::with_packed(runtime, CompactStart::Always)
}

#[tokio::test]
async fn an_installed_app_goes_on_sending_and_reading_its_own_shape() {
    let client = installed_app(server!(new, Locked)).await;
    let ask = app::procedures::one::Args { id: ID.to_owned() };
    let note = client.procedures().one(&ask).await.unwrap();
    assert_eq!((note.id.as_str(), note.parent.as_deref()), (ID, Some(ID)));
    assert_eq!(note.at, "2026-12-27T13:42:13Z");
    let mut all = client
        .procedures()
        .all(&app::procedures::all::Args {})
        .await
        .unwrap();
    let mut titles = Vec::new();
    while let Some(note) = all.recv().await {
        titles.push(note.unwrap().title);
    }
    assert_eq!(titles, ["hello", "hello"]);
}

#[tokio::test]
async fn an_id_that_is_no_uuid_is_refused_before_the_procedure() {
    let client = installed_app(server!(new, Strict)).await;
    let ask = app::procedures::one::Args {
        id: "no".to_owned(),
    };
    let error = client.procedures().one(&ask).await.unwrap_err();
    assert!(error.to_string().contains("400"), "{error}");
}

#[tokio::test]
async fn a_shape_that_no_lock_holds_is_refused_and_never_misread() {
    let client = installed_app(server!(unlocked, Unlocked)).await;
    let ask = app::procedures::one::Args { id: ID.to_owned() };
    let error = client.procedures().one(&ask).await.unwrap_err();
    assert!(error.to_string().contains("426"), "{error}");
}

/// The reservation of an `Idempotency-Key` covers the shape, not the bytes
/// alone: the same key under another shape is another call.
#[tokio::test]
async fn an_idempotency_key_belongs_to_one_shape() {
    let store = compact_support::idempotency::InMemoryIdempotencyStore::default();
    let layer = cratestack_axum::idempotency::IdempotencyLayer::new(
        Arc::new(store),
        std::time::Duration::from_secs(60),
    )
    .with_principal_fingerprint(|_| "one".to_owned());
    let router = server!(new, Once).layer(layer);
    let lock = include_str!("fixtures/packed_lock_new.contracts.lock");
    let lock: serde_json::Value = serde_json::from_str(lock).unwrap();
    let names: Vec<String> = [0, 1]
        .map(|at| {
            let digest = &lock["generations"][at]["shapes"]["procedure.all"];
            let text = lock["shapes"][digest.as_str().unwrap()].as_str().unwrap();
            let shape = cratestack_codec_cbor::packed::Shape::from_canonical(text).unwrap();
            cratestack_codec_cbor::packed::header_value(shape.prefix())
        })
        .into();
    let packed = cratestack_codec_cbor::packed::MEDIA_TYPE;
    let mut answers = Vec::new();
    for name in [&names[0], &names[0], &names[1]] {
        let headers = [
            ("content-type", packed),
            ("accept", packed),
            ("cratestack-contract", name.as_str()),
            ("idempotency-key", "k1"),
        ];
        let answer =
            compact_support::call(&router, "POST", "/rpc/procedure.all", &headers, vec![]).await;
        answers.push((answer.status.as_u16(), answer.body));
    }
    assert_eq!(answers[0], answers[1]);
    assert_eq!(answers[0].0, 200);
    assert!((400..500).contains(&answers[2].0), "{}", answers[2].0);
}
