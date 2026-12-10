//! cratestack#1448: list-valued fields on the RPC transport, JSON and CBOR
//! (unary and batch), against a real Postgres. The REST counterpart is
//! `array_columns_rest.rs`: the same create/read/patch, and the same
//! `<field>__has` filter, which RPC re-enters through a synthesized query.

use cratestack::axum::Router;
use cratestack::axum::http::StatusCode;
use cratestack::rpc::{RpcListInput, RpcListPredicate, RpcRequest, RpcUpdateInput};
use cratestack::serde_json::{Value as Json, json};
use cratestack::sqlx::PgPool;
use cratestack::{BigInt, CodecSet, include_server_schema};
use cratestack_codec_cbor::CborCodec;
use cratestack_codec_json::JsonCodec;
use cratestack_schema::ArRpcRow;
use serde::Serialize;

include_server_schema!("tests/fixtures/array_columns_rpc.cstack", db = Postgres);

mod bigint_support;
mod support;

use bigint_support::{Reply, Wire, call_raw, operator_auth, reset};
use cratestack::CratestackCodec;
use cratestack_schema::{CreateArRpcRowInput, UpdateArRpcRowInput};
use support::pg;

const SCHEMA: &str = include_str!("fixtures/array_columns_rpc.cstack");

#[derive(Clone)]
struct NoProcedures;

impl cratestack_schema::procedures::ProcedureRegistry for NoProcedures {}

fn router(pool: &PgPool) -> Router {
    cratestack_schema::axum::rpc_router(
        cratestack_schema::Cratestack::builder(pool.clone()).build(),
        NoProcedures,
        (),
        CodecSet::new(CborCodec, JsonCodec),
        operator_auth,
        cratestack::DEFAULT_BODY_LIMIT_BYTES,
    )
}

fn enc<T: Serialize>(wire: Wire, value: &T) -> Vec<u8> {
    match wire {
        Wire::Json => JsonCodec.encode(value),
        Wire::Cbor => CborCodec.encode(value),
    }
    .expect("encode typed input")
}

async fn unary(router: &Router, wire: Wire, op: &str, body: Vec<u8>) -> Reply {
    call_raw(router, "POST", &format!("/rpc/{op}"), wire, &[], Some(body)).await
}

fn uuid(n: u128) -> cratestack::uuid::Uuid {
    cratestack::uuid::Uuid::from_u128(n)
}

/// The reply decoded into the generated row type: CBOR carries a `Uuid` as
/// 16 bytes, which a JSON-value helper cannot read back.
fn typed<T: serde::de::DeserializeOwned>(wire: Wire, reply: &Reply) -> T {
    match wire {
        Wire::Json => JsonCodec.decode(&reply.bytes),
        Wire::Cbor => CborCodec.decode(&reply.bytes),
    }
    .expect("decode the reply into the generated type")
}

fn ids(wire: Wire, reply: &Reply) -> Vec<i64> {
    typed::<Vec<ArRpcRow>>(wire, reply)
        .iter()
        .map(|row| row.id)
        .collect()
}

fn list(key: &str, value: &str) -> RpcListInput {
    RpcListInput {
        sort: Some("id".to_owned()),
        filters: vec![RpcListPredicate {
            key: key.to_owned(),
            value: value.to_owned(),
        }],
        ..Default::default()
    }
}

#[tokio::test]
async fn arrays_round_trip_and_filter_with_has_over_rpc_on_both_wires() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    for wire in Wire::BOTH {
        reset(&test_pg.pool, SCHEMA, "ar_rpc_rows").await;
        let router = router(&test_pg.pool);
        let inputs = [
            (
                1,
                vec!["a", "b"],
                vec![uuid(1)],
                vec![BigInt::new(i64::MAX)],
            ),
            (2, vec!["b", "c"], vec![uuid(1), uuid(2)], vec![]),
            (3, vec![], vec![], vec![BigInt::new(-1)]),
        ];
        for (id, tags, refs, bigs) in inputs {
            let tags_owned: Vec<String> = tags.iter().map(|t| (*t).to_owned()).collect();
            let want_bigs: Vec<Json> = bigs.iter().map(|b| Json::String(b.to_string())).collect();
            let created = unary(
                &router,
                wire,
                "model.ArRpcRow.create",
                enc(
                    wire,
                    &CreateArRpcRowInput {
                        id,
                        tags: tags_owned.clone(),
                        refs: refs.clone(),
                        bigs: bigs.clone(),
                    },
                ),
            )
            .await
            .expect(StatusCode::CREATED);
            let row: ArRpcRow = typed(wire, &created);
            assert_eq!(
                (row.id, row.tags, row.refs, row.bigs),
                (id, tags_owned, refs, bigs)
            );
            if wire == Wire::Json {
                assert_eq!(
                    created.json()["bigs"],
                    Json::Array(want_bigs),
                    "a BigInt[] travels as canonical strings"
                );
            }
        }

        for (key, value, want) in [
            ("tags__has", "b", vec![1, 2]),
            ("tags__has", "c", vec![2]),
            ("tags__has", "zzz", vec![]),
            ("refs__has", "00000000-0000-0000-0000-000000000002", vec![2]),
            ("bigs__has", "-1", vec![3]),
        ] {
            let reply = unary(
                &router,
                wire,
                "model.ArRpcRow.list",
                enc(wire, &list(key, value)),
            )
            .await
            .expect(StatusCode::OK);
            assert_eq!(ids(wire, &reply), want, "{wire:?} {key}={value}");
        }
        unary(
            &router,
            wire,
            "model.ArRpcRow.list",
            enc(wire, &list("tags__eq", "b")),
        )
        .await
        .expect(StatusCode::BAD_REQUEST);

        let updated = unary(
            &router,
            wire,
            "model.ArRpcRow.update",
            enc(
                wire,
                &RpcUpdateInput {
                    id: 1_i64,
                    patch: UpdateArRpcRowInput {
                        tags: Some(vec![]),
                        ..Default::default()
                    },
                },
            ),
        )
        .await
        .expect(StatusCode::OK);
        assert!(
            typed::<ArRpcRow>(wire, &updated).tags.is_empty(),
            "{wire:?}"
        );

        let frames = vec![RpcRequest {
            id: 7,
            op: "model.ArRpcRow.get".to_owned(),
            input: json!({"id": 3}).into(),
            idem: None,
        }];
        let reply = call_raw(
            &router,
            "POST",
            "/rpc/batch",
            wire,
            &[],
            Some(enc(wire, &frames)),
        )
        .await
        .expect(StatusCode::OK);
        // Batch frames carry the lists too (row 3 has no `Uuid`, which CBOR
        // sends as bytes and a JSON-value reader cannot decode).
        let output = &reply.json()[0]["output"];
        assert_eq!(output["bigs"], json!(["-1"]), "{wire:?}");
        assert_eq!(output["tags"], json!([]), "{wire:?}");
    }
}
