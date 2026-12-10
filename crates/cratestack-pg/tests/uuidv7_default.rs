//! cratestack#1452: `@default(uuidv7())` against a real PostgreSQL 18,
//! through the emitter's own DDL (`fixtures/uuidv7_default.cstack`).
//!
//! `uuidv7()` exists from PostgreSQL 18, so this runs against its own
//! server: set `CRATESTACK_TEST_DATABASE_URL_PG18` (for example
//! `postgres://postgres:pw@127.0.0.1:5433/postgres`). It skips when that
//! variable is unset, whatever `CRATESTACK_TEST_DATABASE_URL` points at.

use cratestack::include_server_schema;
use cratestack::sqlx::postgres::PgPoolOptions;
use cratestack::sqlx::{AssertSqlSafe, Row, query, raw_sql};
use cratestack::{CratestackContext, Value};
use cratestack_migrate::diff;
use cratestack_migrate::emit::postgres;
use cratestack_parser::parse_schema;

include_server_schema!("tests/fixtures/uuidv7_default.cstack", db = Postgres);

const SCHEMA_SRC: &str = include_str!("fixtures/uuidv7_default.cstack");

fn ctx() -> CratestackContext {
    CratestackContext::authenticated([("id".to_owned(), Value::Int(1))])
}

fn emitted_up() -> String {
    let empty = parse_schema("").expect("empty schema parses");
    let next = parse_schema(SCHEMA_SRC).expect("fixture parses");
    postgres::emit(&diff(&empty, &next).expect("diff should succeed")).up
}

#[test]
fn emitted_ddl_writes_the_postgres_eighteen_default() {
    let up = emitted_up();
    assert!(up.contains("id UUID NOT NULL DEFAULT uuidv7()"), "{up}");
    assert!(!up.contains("gen_random_uuid"), "{up}");
}

#[tokio::test]
async fn rows_get_version_seven_uuids_from_cratestack_and_raw_sql() {
    let Ok(url) = std::env::var("CRATESTACK_TEST_DATABASE_URL_PG18") else {
        eprintln!("skipping: CRATESTACK_TEST_DATABASE_URL_PG18 is not set");
        return;
    };
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .expect("connect to the PostgreSQL 18 server");
    query("DROP TABLE IF EXISTS uuidv7_probes")
        .execute(&pool)
        .await
        .expect("drop table");
    raw_sql(AssertSqlSafe(emitted_up()))
        .execute(&pool)
        .await
        .expect("emitter-generated DDL must apply on PostgreSQL 18");

    let app = cratestack_schema::Cratestack::builder(pool.clone()).build();
    let mut ids = Vec::new();
    for label in ["first", "second"] {
        let probe = app
            .uuidv7_probe()
            .create(cratestack_schema::CreateUuidv7ProbeInput {
                label: label.to_owned(),
            })
            .run(&ctx())
            .await
            .expect("create through cratestack");
        assert_eq!(probe.id.get_version_num(), 7, "{}", probe.id);
        ids.push(probe.id);
    }
    // Time-ordered: the second id sorts after the first.
    assert!(ids[0] < ids[1], "{ids:?}");

    query("INSERT INTO uuidv7_probes (label) VALUES ('raw')")
        .execute(&pool)
        .await
        .expect("raw insert");
    let versions: Vec<i16> = query("SELECT uuid_extract_version(id) AS v FROM uuidv7_probes")
        .fetch_all(&pool)
        .await
        .expect("select versions")
        .iter()
        .map(|row| row.get("v"))
        .collect();
    assert_eq!(versions.len(), 3);
    assert!(versions.iter().all(|v| *v == 7), "{versions:?}");

    query("DROP TABLE uuidv7_probes")
        .execute(&pool)
        .await
        .expect("cleanup");
}
