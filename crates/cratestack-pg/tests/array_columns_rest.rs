//! cratestack#1448: list-valued fields on the REST transport, JSON and CBOR,
//! against a real Postgres: create and read carry the arrays (a `BigInt[]`
//! as canonical strings), an empty list stays `[]`, and `?<field>__has=`
//! filters an array column. The RPC counterpart is `array_columns_rpc.rs`.

use cratestack::axum::Router;
use cratestack::axum::http::StatusCode;
use cratestack::serde_json::json;
use cratestack::sqlx::PgPool;
use cratestack::{BigInt, CodecSet, CratestackCodec, include_server_schema};
use cratestack_codec_cbor::CborCodec;
use cratestack_codec_json::JsonCodec;
use cratestack_schema::ArRestRow;

include_server_schema!("tests/fixtures/array_columns_rest.cstack", db = Postgres);

mod bigint_support;
mod support;

use bigint_support::{Wire, call, operator_auth, reset};
use support::pg;

const SCHEMA: &str = include_str!("fixtures/array_columns_rest.cstack");

#[derive(Clone)]
struct NoProcedures;

impl cratestack_schema::procedures::ProcedureRegistry for NoProcedures {}

fn router(pool: &PgPool) -> Router {
    cratestack_schema::axum::router(
        cratestack_schema::Cratestack::builder(pool.clone()).build(),
        NoProcedures,
        (),
        CodecSet::new(CborCodec, JsonCodec),
        operator_auth,
        cratestack::DEFAULT_BODY_LIMIT_BYTES,
    )
}

/// The reply decoded into the generated row type: CBOR carries a `Uuid` as
/// 16 bytes, which a JSON-value helper cannot read back.
fn typed<T: serde::de::DeserializeOwned>(wire: Wire, reply: &bigint_support::Reply) -> T {
    match wire {
        Wire::Json => JsonCodec.decode(&reply.bytes),
        Wire::Cbor => CborCodec.decode(&reply.bytes),
    }
    .expect("decode the reply into the generated type")
}

fn row(id: i64, tags: &[&str], refs: &[u128], bigs: &[i64]) -> ArRestRow {
    ArRestRow {
        id,
        tags: tags.iter().map(|t| (*t).to_owned()).collect(),
        refs: refs
            .iter()
            .map(|n| cratestack::uuid::Uuid::from_u128(*n))
            .collect(),
        bigs: bigs.iter().map(|n| BigInt::new(*n)).collect(),
    }
}

const U1: &str = "00000000-0000-0000-0000-000000000001";
const U2: &str = "00000000-0000-0000-0000-000000000002";

#[tokio::test]
async fn arrays_round_trip_and_filter_with_has_on_both_wires() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    for wire in Wire::BOTH {
        reset(&test_pg.pool, SCHEMA, "ar_rest_rows").await;
        let router = router(&test_pg.pool);
        let sent = [
            json!({"id": 1, "tags": ["a", "b"], "refs": [U1], "bigs": ["9223372036854775807"]}),
            json!({"id": 2, "tags": ["b", "c"], "refs": [U1, U2], "bigs": []}),
            json!({"id": 3, "tags": [], "refs": [], "bigs": ["-1"]}),
        ];
        let want = [
            row(1, &["a", "b"], &[1], &[i64::MAX]),
            row(2, &["b", "c"], &[1, 2], &[]),
            row(3, &[], &[], &[-1]),
        ];
        for (body, want) in sent.iter().zip(&want) {
            let created = call(&router, "POST", "/ar_rest_rows", wire, &[], Some(body))
                .await
                .expect(StatusCode::CREATED);
            assert_eq!(
                &typed::<ArRestRow>(wire, &created),
                want,
                "{wire:?}: the response echoes the lists"
            );
        }
        let got = call(&router, "GET", "/ar_rest_rows/3", wire, &[], None)
            .await
            .expect(StatusCode::OK);
        assert_eq!(
            typed::<ArRestRow>(wire, &got),
            want[2],
            "{wire:?}: empty lists read back empty"
        );
        if wire == Wire::Json {
            assert_eq!(
                got.json()["bigs"],
                json!(["-1"]),
                "a BigInt[] is canonical strings"
            );
        }

        let ids = |reply: bigint_support::Reply| -> Vec<i64> {
            typed::<Vec<ArRestRow>>(wire, &reply)
                .iter()
                .map(|r| r.id)
                .collect()
        };
        for (query, want) in [
            ("?tags__has=b&sort=id", vec![1, 2]),
            ("?tags__has=c", vec![2]),
            ("?tags__has=zzz", vec![]),
            (&format!("?refs__has={U2}"), vec![2]),
            ("?bigs__has=-1", vec![3]),
            ("?bigs__has=9223372036854775807", vec![1]),
        ] {
            let reply = call(
                &router,
                "GET",
                &format!("/ar_rest_rows{query}"),
                wire,
                &[],
                None,
            )
            .await
            .expect(StatusCode::OK);
            assert_eq!(ids(reply), want, "{wire:?} {query}");
        }

        // Whole-array operators are not offered on a list.
        call(&router, "GET", "/ar_rest_rows?tags__eq=b", wire, &[], None)
            .await
            .expect(StatusCode::BAD_REQUEST);

        // PUT/PATCH replaces a list.
        let updated = call(
            &router,
            "PATCH",
            "/ar_rest_rows/1",
            wire,
            &[],
            Some(&json!({"tags": []})),
        )
        .await
        .expect(StatusCode::OK);
        assert_eq!(
            typed::<ArRestRow>(wire, &updated),
            row(1, &[], &[1], &[i64::MAX]),
            "{wire:?}: the patched list is empty, the others untouched"
        );
    }
}
