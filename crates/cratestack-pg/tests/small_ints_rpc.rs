//! cratestack#1448: `Int @db.SmallInt` / `Int @db.Integer` on the RPC
//! transport, JSON and CBOR (unary and batch), against a real Postgres. The
//! REST counterpart is `small_ints_rest.rs`: the same boundary round trip,
//! the same refusal of an out-of-range value, and the same `?kind=` filter,
//! which RPC re-enters through a synthesized query.

use cratestack::axum::Router;
use cratestack::axum::http::StatusCode;
use cratestack::rpc::{RpcListInput, RpcListPredicate, RpcRequest};
use cratestack::serde_json::json;
use cratestack::sqlx::PgPool;
use cratestack::{CodecSet, CratestackCodec, include_server_schema};
use cratestack_codec_cbor::CborCodec;
use cratestack_codec_json::JsonCodec;
use cratestack_schema::{CreateSiRpcRowInput, SiRpcRow};
use serde::Serialize;

include_server_schema!("tests/fixtures/small_ints_rpc.cstack", db = Postgres);

mod bigint_support;
mod support;

use bigint_support::{Reply, Wire, call_raw, operator_auth, reset};
use support::pg;

const SCHEMA: &str = include_str!("fixtures/small_ints_rpc.cstack");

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
    .expect("encode")
}

fn typed<T: serde::de::DeserializeOwned>(wire: Wire, reply: &Reply) -> T {
    match wire {
        Wire::Json => JsonCodec.decode(&reply.bytes),
        Wire::Cbor => CborCodec.decode(&reply.bytes),
    }
    .expect("decode the reply into the generated type")
}

async fn unary(router: &Router, wire: Wire, op: &str, body: Vec<u8>) -> Reply {
    call_raw(router, "POST", &format!("/rpc/{op}"), wire, &[], Some(body)).await
}

fn input(id: i64, kind: i16, seq: i32) -> CreateSiRpcRowInput {
    CreateSiRpcRowInput {
        id,
        kind,
        seq,
        note: None,
        big: i64::MAX,
        label: "x".to_owned(),
    }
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
async fn boundary_values_round_trip_and_out_of_range_values_are_refused_over_rpc() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    for wire in Wire::BOTH {
        reset(&test_pg.pool, SCHEMA, "si_rpc_rows").await;
        let router = router(&test_pg.pool);
        for (id, kind, seq) in [(1, i16::MIN, i32::MIN), (2, i16::MAX, i32::MAX)] {
            let created = unary(
                &router,
                wire,
                "model.SiRpcRow.create",
                enc(wire, &input(id, kind, seq)),
            )
            .await
            .expect(StatusCode::CREATED);
            let row: SiRpcRow = typed(wire, &created);
            assert_eq!((row.kind, row.seq), (kind, seq), "{wire:?}");
            let got = unary(
                &router,
                wire,
                "model.SiRpcRow.get",
                enc(wire, &json!({"id": id})),
            )
            .await
            .expect(StatusCode::OK);
            let row: SiRpcRow = typed(wire, &got);
            assert_eq!((row.kind, row.seq), (kind, seq), "{wire:?}");
        }

        // The typed input cannot spell an out-of-range value, so these are
        // raw bodies, as a client that does not use the generated types sends.
        for (kind, seq) in [
            (i64::from(i16::MAX) + 1, 0),
            (i64::from(i16::MIN) - 1, 0),
            (0, i64::from(i32::MAX) + 1),
            (0, i64::from(i32::MIN) - 1),
        ] {
            let reply = unary(
                &router,
                wire,
                "model.SiRpcRow.create",
                enc(
                    wire,
                    &json!({"id": 9, "kind": kind, "seq": seq, "big": 1, "label": "x"}),
                ),
            )
            .await;
            assert!(
                reply.status.is_client_error(),
                "{wire:?} kind={kind} seq={seq}: {}",
                reply.status
            );
        }

        let rows = unary(
            &router,
            wire,
            "model.SiRpcRow.list",
            enc(wire, &RpcListInput::default()),
        )
        .await
        .expect(StatusCode::OK);
        assert_eq!(
            typed::<Vec<SiRpcRow>>(wire, &rows).len(),
            2,
            "nothing stored"
        );

        for (key, value, want) in [
            ("kind", "32767", vec![2]),
            ("seq__lt", "0", vec![1]),
            ("seq", "2147483647", vec![2]),
        ] {
            let reply = unary(
                &router,
                wire,
                "model.SiRpcRow.list",
                enc(wire, &list(key, value)),
            )
            .await
            .expect(StatusCode::OK);
            let ids: Vec<i64> = typed::<Vec<SiRpcRow>>(wire, &reply)
                .iter()
                .map(|r| r.id)
                .collect();
            assert_eq!(ids, want, "{wire:?} {key}={value}");
        }
        for (key, value) in [("kind", "32768"), ("seq", "2147483648")] {
            unary(
                &router,
                wire,
                "model.SiRpcRow.list",
                enc(wire, &list(key, value)),
            )
            .await
            .expect(StatusCode::BAD_REQUEST);
        }

        // A batch frame carries the values and refuses an out-of-range one
        // for its own frame.
        let frames = vec![
            RpcRequest {
                id: 1,
                op: "model.SiRpcRow.get".to_owned(),
                input: json!({"id": 1}).into(),
                idem: None,
            },
            RpcRequest {
                id: 2,
                op: "model.SiRpcRow.create".to_owned(),
                input: json!({"id": 5, "kind": 40000, "seq": 1, "big": 1, "label": "x"}).into(),
                idem: None,
            },
        ];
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
        let out = reply.json();
        assert_eq!(out[0]["output"]["kind"], json!(i16::MIN), "{wire:?}");
        assert_eq!(out[0]["output"]["seq"], json!(i32::MIN), "{wire:?}");
        assert!(out[1].get("error").is_some(), "{wire:?}: {out}");
    }
}
