//! cratestack#1448: the generated Rust client carries `Int @db.SmallInt` /
//! `Int @db.Integer` as `i16` / `i32`, over a live REST server and a real
//! Postgres, and a client-only schema (no datasource code) declares the same
//! widths.

use cratestack::{CodecSet, include_client_schema, include_server_schema};
use cratestack_client_rust::{ClientConfig, CratestackClient, JsonCodec as ClientJson};
use cratestack_codec_cbor::CborCodec;
use cratestack_codec_json::JsonCodec;

include_server_schema!("tests/fixtures/small_ints_rest.cstack", db = Postgres);

mod client_only_schema {
    use super::include_client_schema;

    include_client_schema!("tests/fixtures/small_ints_rest.cstack");
}

mod bigint_support;
mod support;

use bigint_support::{operator_auth, reset};
use support::pg;

const SCHEMA: &str = include_str!("fixtures/small_ints_rest.cstack");

#[derive(Clone)]
struct NoProcedures;

impl cratestack_schema::procedures::ProcedureRegistry for NoProcedures {}

/// Compiles only if the client-only schema's row is `i16` / `i32` / `Option<i16>`.
#[allow(dead_code)]
fn client_only_widths(
    row: &client_only_schema::cratestack_schema::SiRestRow,
) -> (i16, i32, Option<i16>, i64) {
    (row.kind, row.seq, row.note, row.big)
}

#[tokio::test]
async fn the_generated_client_round_trips_narrow_integers_through_a_live_server() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    reset(&test_pg.pool, SCHEMA, "si_rest_rows").await;
    let router = cratestack_schema::axum::router(
        cratestack_schema::Cratestack::builder(test_pg.pool.clone()).build(),
        NoProcedures,
        (),
        CodecSet::new(CborCodec, JsonCodec),
        operator_auth,
        cratestack::DEFAULT_BODY_LIMIT_BYTES,
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    let server = tokio::spawn(async move {
        axum::serve(listener, router).await.expect("serve");
    });
    let base = url::Url::parse(&format!("http://{addr}")).expect("url");

    let json = cratestack_schema::client::Client::new(CratestackClient::new(
        ClientConfig::new(base.clone()),
        ClientJson,
    ));
    let cbor = cratestack_schema::client::Client::new(CratestackClient::new(
        ClientConfig::new(base),
        cratestack_client_rust::CborCodec,
    ));

    macro_rules! round_trip {
        ($rows:expr, $name:literal, $offset:expr) => {
            for (id, kind, seq) in [(1, i16::MIN, i32::MIN), (2, i16::MAX, i32::MAX)] {
                let id = id + $offset;
                let created = $rows
                    .create(
                        &cratestack_schema::CreateSiRestRowInput {
                            id,
                            kind,
                            seq,
                            note: Some(kind),
                            big: i64::MAX,
                            label: $name.to_owned(),
                        },
                        &[],
                    )
                    .await
                    .expect("create");
                assert_eq!(
                    (created.kind, created.seq, created.note, created.big),
                    (kind, seq, Some(kind), i64::MAX),
                    "{}",
                    $name
                );
                let listed = $rows
                    .list(&[("seq", &seq.to_string())], &[])
                    .await
                    .expect("list");
                assert!(
                    listed.iter().any(|r| r.id == id && r.kind == kind),
                    "{} {listed:?}",
                    $name
                );
            }
        };
    }
    round_trip!(json.si_rest_rows(), "json", 0);
    round_trip!(cbor.si_rest_rows(), "cbor", 10);
    server.abort();
}
