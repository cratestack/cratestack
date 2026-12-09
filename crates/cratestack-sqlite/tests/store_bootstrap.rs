//! The generated `store` module (cratestack#1382): tables, indexes, the
//! recorded digest, the mismatch path and its reset, and `delete_store`.
//! Real SQLite, in memory and in a temp dir; no skip path.

use cratestack::include_embedded_schema;
use cratestack::rusqlite::Connection;
use cratestack_rusqlite::bootstrap::{
    BootstrapError, BootstrapOutcome, CRATESTACK_VERSION, stored_schema,
};

include_embedded_schema!("tests/fixtures/store_bootstrap.cstack");

use cratestack_schema::{CreateNotebookInput, NOTEBOOK_MODEL, SCHEMA_SHA256, store};

fn names(conn: &Connection, kind: &str) -> Vec<String> {
    let mut statement = conn
        .prepare(
            "SELECT name FROM sqlite_master WHERE type = ?1 \
             AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' ORDER BY name",
        )
        .unwrap();
    statement
        .query_map([kind], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

#[test]
fn bootstrap_creates_every_table_and_index_and_records_the_digest() {
    let mut conn = Connection::open_in_memory().unwrap();
    assert_eq!(
        store::bootstrap(&mut conn).unwrap(),
        BootstrapOutcome::Created
    );

    assert_eq!(
        names(&conn, "table"),
        ["_cratestack_store", "entries", "notebooks"]
    );
    let indexes = names(&conn, "index");
    assert_eq!(
        indexes.len(),
        3,
        "unique slug, unique pair, plain topic: {indexes:?}"
    );
    let stored = stored_schema(&conn).unwrap().expect("digest recorded");
    assert_eq!(stored.sha256, SCHEMA_SHA256);
    assert_eq!(stored.version.as_deref(), Some(CRATESTACK_VERSION));
}

#[test]
fn a_unique_constraint_from_the_schema_is_enforced() {
    let mut conn = Connection::open_in_memory().unwrap();
    store::bootstrap(&mut conn).unwrap();
    let insert = "INSERT INTO notebooks (id, notebook_slug, title) VALUES (?1, 'a', 't')";
    conn.execute(insert, [1]).unwrap();
    assert!(
        conn.execute(insert, [2]).is_err(),
        "@unique must be a real index"
    );
}

#[test]
fn bootstrapping_twice_is_up_to_date_and_keeps_the_rows() {
    let runtime = cratestack::RusqliteRuntime::open_in_memory().unwrap();
    runtime
        .with_connection(|conn| {
            store::bootstrap(conn).unwrap();
            conn.execute("INSERT INTO notebooks VALUES (1, 'a', 't')", [])?;
            assert_eq!(store::bootstrap(conn).unwrap(), BootstrapOutcome::UpToDate);
            let count: i64 = conn.query_row("SELECT COUNT(*) FROM notebooks", [], |r| r.get(0))?;
            assert_eq!(count, 1);
            Ok(())
        })
        .unwrap();
}

/// Rewrites the recorded digest, as a store built from an older schema would carry.
fn age(conn: &Connection) {
    conn.execute(
        "UPDATE _cratestack_store SET value = 'old' WHERE key = 'schema_sha256'",
        [],
    )
    .unwrap();
}

#[test]
fn a_different_digest_is_an_error_that_changes_nothing() {
    let mut conn = Connection::open_in_memory().unwrap();
    store::bootstrap(&mut conn).unwrap();
    conn.execute("INSERT INTO notebooks VALUES (1, 'a', 't')", [])
        .unwrap();
    age(&conn);

    let error = store::bootstrap(&mut conn).unwrap_err();
    let BootstrapError::SchemaMismatch(mismatch) = error else {
        panic!("expected a mismatch, got {error:?}");
    };
    assert_eq!(mismatch.stored.sha256, "old");
    assert_eq!(mismatch.expected_sha256, SCHEMA_SHA256);
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM notebooks", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 1, "a refused bootstrap must not touch the data");
}

#[test]
fn bootstrap_or_reset_wipes_and_recreates_on_a_different_digest() {
    let mut conn = Connection::open_in_memory().unwrap();
    store::bootstrap(&mut conn).unwrap();
    conn.execute("INSERT INTO notebooks VALUES (1, 'a', 't')", [])
        .unwrap();
    conn.execute_batch("CREATE TABLE leftover (x)").unwrap();
    age(&conn);

    assert_eq!(
        store::bootstrap_or_reset(&mut conn).unwrap(),
        BootstrapOutcome::Reset
    );
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM notebooks", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 0);
    assert_eq!(
        names(&conn, "table"),
        ["_cratestack_store", "entries", "notebooks"]
    );
    assert_eq!(stored_schema(&conn).unwrap().unwrap().sha256, SCHEMA_SHA256);
    assert_eq!(
        store::bootstrap(&mut conn).unwrap(),
        BootstrapOutcome::UpToDate
    );
}

#[test]
fn a_store_made_with_the_generated_ddl_by_hand_is_adopted_with_its_rows() {
    let mut conn = Connection::open_in_memory().unwrap();
    for statement in &store::plan().statements[..2] {
        conn.execute_batch(statement).unwrap();
    }
    conn.execute("INSERT INTO notebooks VALUES (1, 'a', 't')", [])
        .unwrap();

    assert_eq!(
        store::bootstrap(&mut conn).unwrap(),
        BootstrapOutcome::Created
    );
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM notebooks", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 1);
}

#[test]
fn a_failing_statement_rolls_the_whole_bootstrap_back() {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut plan = store::plan();
    plan.statements
        .push("CREATE INDEX broken ON no_such_table (x)".into());
    assert!(cratestack_rusqlite::bootstrap::bootstrap(&mut conn, &plan).is_err());
    assert!(
        names(&conn, "table").is_empty(),
        "one transaction: all or nothing"
    );
}

#[test]
fn open_persists_and_delete_store_removes_every_sidecar() {
    let dir = std::env::temp_dir().join(format!("cratestack-store-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("cache.db");
    {
        let runtime = store::open(&path).unwrap();
        let notebooks = cratestack_rusqlite::ModelDelegate::new(&runtime, &NOTEBOOK_MODEL);
        notebooks
            .create(CreateNotebookInput {
                id: 1,
                slug: "a".into(),
                title: "t".into(),
            })
            .run()
            .unwrap();
        // WAL mode keeps the log and index files while the connection is open.
        assert!(dir.join("cache.db-wal").exists());
        assert!(dir.join("cache.db-shm").exists());
    }
    // A rollback-journal leftover, which a crashed non-WAL writer leaves.
    std::fs::write(dir.join("cache.db-journal"), b"x").unwrap();
    std::fs::write(dir.join("cache.db-wal"), b"x").unwrap();
    std::fs::write(dir.join("cache.db-shm"), b"x").unwrap();

    cratestack_rusqlite::delete_store(&path).unwrap();
    for file in [
        "cache.db",
        "cache.db-wal",
        "cache.db-shm",
        "cache.db-journal",
    ] {
        assert!(!dir.join(file).exists(), "{file} survived");
    }
    cratestack_rusqlite::delete_store(&path).expect("deleting a missing store is not an error");

    let reopened = store::open(&path).unwrap();
    reopened
        .with_connection(|conn| {
            let count: i64 = conn.query_row("SELECT COUNT(*) FROM notebooks", [], |r| r.get(0))?;
            assert_eq!(count, 0, "a deleted store reopens empty");
            Ok(())
        })
        .unwrap();
    drop(reopened);
    cratestack_rusqlite::delete_store(&path).unwrap();
    let _ = std::fs::remove_dir(&dir);
}
