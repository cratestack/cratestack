//! Helpers for `opfs_store_wasm.rs` (wasm32 only).
#![cfg(target_arch = "wasm32")]

use cratestack::rusqlite_backend::opfs::{self, OpfsOptions};

/// Install the pool once per worker. Each test uses its own file names, so
/// the order the tests run in does not matter.
pub async fn install() -> OpfsOptions {
    let options = OpfsOptions {
        clear_on_init: true,
        // Every file (database, journal, wal, shm) takes a handle and the pool never grows.
        initial_capacity: 40,
        ..OpfsOptions::default()
    };
    if let Err(error) = opfs::install_opfs_vfs(&options).await {
        panic!("OPFS install failed (is this a dedicated worker?): {error}");
    }
    options
}

pub fn count(runtime: &cratestack::RusqliteRuntime, table: &str) -> i64 {
    runtime
        .with_connection(|conn| {
            Ok(conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))?)
        })
        .unwrap()
}

pub fn seed(runtime: &cratestack::RusqliteRuntime) {
    runtime
        .with_connection(|conn| {
            conn.execute("INSERT INTO notebooks VALUES (1, 'a', 't')", [])?;
            Ok(())
        })
        .unwrap();
}

/// Records a digest the build does not have, as a store from an older schema would.
pub fn age(runtime: &cratestack::RusqliteRuntime) {
    runtime
        .with_connection(|conn| {
            conn.execute(
                "UPDATE _cratestack_store SET value = 'old' WHERE key = 'schema_sha256'",
                [],
            )?;
            Ok(())
        })
        .unwrap();
}
