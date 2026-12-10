//! cratestack#1448: `Int @db.SmallInt` / `Int @db.Integer` on the REST
//! transport, JSON and CBOR, against a real Postgres: the boundary values
//! round-trip, a request value outside the column's range is a 400 (never a
//! panic or a silent wrap), and the `?kind=` filter parses at the narrow
//! width. The RPC counterpart is `small_ints_rpc.rs`.

use cratestack::axum::Router;
use cratestack::axum::http::StatusCode;
use cratestack::serde_json::json;
use cratestack::sqlx::PgPool;
use cratestack::{CodecSet, CratestackCodec, include_server_schema};
use cratestack_codec_cbor::CborCodec;
use cratestack_codec_json::JsonCodec;
use cratestack_schema::SiRestRow;

include_server_schema!("tests/fixtures/small_ints_rest.cstack", db = Postgres);

mod bigint_support;
mod support;

use bigint_support::{Wire, call, operator_auth, reset};
use support::pg;

const SCHEMA: &str = include_str!("fixtures/small_ints_rest.cstack");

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

fn typed<T: serde::de::DeserializeOwned>(wire: Wire, reply: &bigint_support::Reply) -> T {
    match wire {
        Wire::Json => JsonCodec.decode(&reply.bytes),
        Wire::Cbor => CborCodec.decode(&reply.bytes),
    }
    .expect("decode the reply into the generated type")
}

fn body(id: i64, kind: i64, seq: i64) -> cratestack::serde_json::Value {
    json!({"id": id, "kind": kind, "seq": seq, "big": i64::MAX, "label": "x"})
}

#[tokio::test]
async fn boundary_values_round_trip_and_out_of_range_values_are_a_400_on_both_wires() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    for wire in Wire::BOTH {
        reset(&test_pg.pool, SCHEMA, "si_rest_rows").await;
        let router = router(&test_pg.pool);
        let bounds = [
            (1, i64::from(i16::MIN), i64::from(i32::MIN)),
            (2, i64::from(i16::MAX), i64::from(i32::MAX)),
        ];
        for (id, kind, seq) in bounds {
            let created = call(
                &router,
                "POST",
                "/si_rest_rows",
                wire,
                &[],
                Some(&body(id, kind, seq)),
            )
            .await
            .expect(StatusCode::CREATED);
            let row: SiRestRow = typed(wire, &created);
            assert_eq!((i64::from(row.kind), i64::from(row.seq)), (kind, seq));
            if wire == Wire::Json {
                assert_eq!(created.json()["kind"], json!(kind), "a plain JSON number");
                assert_eq!(created.json()["seq"], json!(seq));
            }
            let got = call(
                &router,
                "GET",
                &format!("/si_rest_rows/{id}"),
                wire,
                &[],
                None,
            )
            .await
            .expect(StatusCode::OK);
            let row: SiRestRow = typed(wire, &got);
            assert_eq!((i64::from(row.kind), i64::from(row.seq)), (kind, seq));
        }

        // One past either end of the column is refused, whatever the field.
        for (kind, seq) in [
            (i64::from(i16::MAX) + 1, 0),
            (i64::from(i16::MIN) - 1, 0),
            (0, i64::from(i32::MAX) + 1),
            (0, i64::from(i32::MIN) - 1),
            (i64::MAX, 0),
        ] {
            let reply = call(
                &router,
                "POST",
                "/si_rest_rows",
                wire,
                &[],
                Some(&body(9, kind, seq)),
            )
            .await;
            assert!(
                reply.status.is_client_error(),
                "{wire:?} kind={kind} seq={seq}: {}",
                reply.status
            );
        }
        let rows = call(&router, "GET", "/si_rest_rows", wire, &[], None)
            .await
            .expect(StatusCode::OK);
        assert_eq!(
            typed::<Vec<SiRestRow>>(wire, &rows).len(),
            2,
            "nothing was stored"
        );

        // A patch is checked the same way, and a wrap would corrupt the row.
        let patch = call(
            &router,
            "PATCH",
            "/si_rest_rows/1",
            wire,
            &[],
            Some(&json!({"kind": 32768})),
        )
        .await;
        assert!(patch.status.is_client_error(), "{wire:?}: {}", patch.status);
        let patched = call(
            &router,
            "PATCH",
            "/si_rest_rows/1",
            wire,
            &[],
            Some(&json!({"kind": 7, "note": -32768})),
        )
        .await
        .expect(StatusCode::OK);
        let row: SiRestRow = typed(wire, &patched);
        assert_eq!((row.kind, row.note), (7, Some(i16::MIN)));

        // Filters parse at the column's width.
        let ids = |reply: bigint_support::Reply| -> Vec<i64> {
            typed::<Vec<SiRestRow>>(wire, &reply)
                .iter()
                .map(|r| r.id)
                .collect()
        };
        for (query, want) in [
            ("?kind=32767", vec![2]),
            ("?kind__gt=8&sort=id", vec![2]),
            ("?seq=-2147483648", vec![1]),
            ("?seq__gte=2147483647", vec![2]),
        ] {
            let reply = call(
                &router,
                "GET",
                &format!("/si_rest_rows{query}"),
                wire,
                &[],
                None,
            )
            .await
            .expect(StatusCode::OK);
            assert_eq!(ids(reply), want, "{wire:?} {query}");
        }
        for query in ["?kind=32768", "?seq=2147483648", "?kind=x"] {
            call(
                &router,
                "GET",
                &format!("/si_rest_rows{query}"),
                wire,
                &[],
                None,
            )
            .await
            .expect(StatusCode::BAD_REQUEST);
        }
    }
}
