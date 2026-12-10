//! Browser tests for the generated `store` bootstrap and `opfs::delete_store`
//! over a real OPFS SAH pool (cratestack#1382). wasm32 only; on any other
//! target this file compiles to nothing.
//!
//! OPFS sync access handles exist only in a Dedicated Worker, so the tests run
//! in one (`run_in_dedicated_worker`) inside headless Chrome. To run them:
//!
//! ```text
//! cargo install wasm-bindgen-cli --version <the wasm-bindgen in Cargo.lock>
//! export CHROMEDRIVER=/path/to/chromedriver   # same major as the Chrome
//! export CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER=wasm-bindgen-test-runner
//! cargo test -p cratestack-sqlite --target wasm32-unknown-unknown --test opfs_store_wasm
//! ```
//!
//! (`just test-opfs` wraps the last two lines.) Chrome is found on `PATH`;
//! `wasm-bindgen-test-runner` also reads a `webdriver.json` for its flags
//! (`--no-sandbox` when running as root). Not in CI: no job has a driver yet.
#![cfg(target_arch = "wasm32")]

use cratestack::include_embedded_schema;
use cratestack::rusqlite_backend::bootstrap::{BootstrapError, BootstrapOutcome, stored_schema};
use cratestack::rusqlite_backend::opfs::{self, OpfsDeleteError};
mod opfs_support;
use opfs_support::{age, count, install, seed};
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_dedicated_worker);

include_embedded_schema!("tests/fixtures/store_bootstrap.cstack");

use cratestack_schema::{SCHEMA_SHA256, store};

#[wasm_bindgen_test]
async fn open_records_the_digest_and_persists_across_opens() {
    install().await;
    let digest = {
        let runtime = store::open("persist.db").unwrap();
        seed(&runtime);
        runtime
            .with_connection(|conn| Ok(stored_schema(conn)?.expect("digest recorded").sha256))
            .unwrap()
    };
    assert_eq!(digest, SCHEMA_SHA256);

    let again = store::open("persist.db").unwrap();
    assert_eq!(count(&again, "notebooks"), 1, "rows survive a re-open");
}

#[wasm_bindgen_test]
async fn a_different_digest_fails_open_and_changes_nothing() {
    install().await;
    {
        let runtime = store::open("mismatch.db").unwrap();
        seed(&runtime);
        age(&runtime);
    }
    let Err(error) = store::open("mismatch.db") else {
        panic!("a stale digest must not open");
    };
    let BootstrapError::SchemaMismatch(mismatch) = error else {
        panic!("expected a mismatch, got {error:?}");
    };
    assert_eq!(mismatch.stored.sha256, "old");
    assert_eq!(mismatch.expected_sha256, SCHEMA_SHA256);

    let kept = store::open_or_reset("mismatch.db").unwrap();
    assert_eq!(count(&kept, "notebooks"), 0, "reset wipes");
}

#[wasm_bindgen_test]
async fn open_or_reset_wipes_and_recreates_on_a_different_digest() {
    install().await;
    {
        let runtime = store::open("reset.db").unwrap();
        seed(&runtime);
        runtime
            .with_connection(|conn| Ok(conn.execute_batch("CREATE TABLE leftover (x)")?))
            .unwrap();
        age(&runtime);
    }
    let runtime = store::open_or_reset("reset.db").unwrap();
    assert_eq!(count(&runtime, "notebooks"), 0);
    runtime
        .with_connection(|conn| {
            let leftover: i64 = conn.query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name = 'leftover'",
                [],
                |r| r.get(0),
            )?;
            assert_eq!(leftover, 0, "the wipe drops tables the schema does not own");
            assert_eq!(stored_schema(conn)?.unwrap().sha256, SCHEMA_SHA256);
            Ok(())
        })
        .unwrap();
    drop(runtime);

    let plan = store::plan();
    let runtime = cratestack::RusqliteRuntime::open("reset.db").unwrap();
    let outcome = runtime
        .with_connection(|conn| {
            Ok(cratestack::rusqlite_backend::bootstrap::bootstrap(
                conn, &plan,
            ))
        })
        .unwrap()
        .unwrap();
    assert_eq!(outcome, BootstrapOutcome::UpToDate);
}

#[wasm_bindgen_test]
async fn delete_store_removes_the_database_and_every_sidecar() {
    let options = install().await;
    {
        let runtime = store::open("gone.db").unwrap();
        seed(&runtime);
    }
    // The pool keeps each name as its own file; create the sidecars a WAL or
    // a crashed rollback-journal writer would leave.
    for sidecar in ["gone.db-journal", "gone.db-wal", "gone.db-shm"] {
        let runtime = cratestack::RusqliteRuntime::open(sidecar).unwrap();
        runtime
            .with_connection(|conn| Ok(conn.execute_batch("CREATE TABLE s (x)")?))
            .unwrap();
    }

    opfs::delete_store("gone.db", &options).await.unwrap();
    opfs::delete_store("gone.db", &options)
        .await
        .expect("deleting a missing store is not an error");

    for file in ["gone.db", "gone.db-journal", "gone.db-wal", "gone.db-shm"] {
        let runtime = cratestack::RusqliteRuntime::open(file).unwrap();
        let tables: i64 = runtime
            .with_connection(|conn| {
                Ok(conn.query_row("SELECT COUNT(*) FROM sqlite_master", [], |r| r.get(0))?)
            })
            .unwrap();
        assert_eq!(tables, 0, "{file} survived the delete");
    }
    let reopened = store::open("gone.db").unwrap();
    assert_eq!(
        count(&reopened, "notebooks"),
        0,
        "a deleted store reopens empty"
    );
}

#[wasm_bindgen_test]
async fn delete_store_refuses_an_open_store_with_in_use() {
    let options = install().await;
    let runtime = store::open("busy.db").unwrap();
    seed(&runtime);

    match opfs::delete_store("busy.db", &options).await {
        Err(OpfsDeleteError::InUse(name)) => assert_eq!(name, "busy.db"),
        other => panic!("expected InUse, got {other:?}"),
    }
    assert_eq!(
        count(&runtime, "notebooks"),
        1,
        "a refused delete removes nothing"
    );

    drop(runtime);
    opfs::delete_store("busy.db", &options).await.unwrap();
}
