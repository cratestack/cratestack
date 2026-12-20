//! Adding `@no_share` to a schema changes `SCHEMA_SHA256`, as any edit of the
//! schema does: the digest is taken over the whole schema, attributes
//! included. The tables are the same, yet an embedded store built from the
//! schema without it is refused by `bootstrap`, and `bootstrap_or_reset`
//! empties it. The per-op contract digests, which signed clients use, do not
//! move (`cratestack-parser/tests/op_contract_no_share.rs`).

use cratestack::rusqlite::Connection;
use cratestack_rusqlite::bootstrap::{BootstrapError, BootstrapOutcome};

mod without {
    cratestack::include_embedded_schema!("tests/fixtures/store_no_share_plain.cstack");
}
mod with {
    cratestack::include_embedded_schema!("tests/fixtures/store_no_share_marked.cstack");
}

fn rows(conn: &Connection) -> i64 {
    conn.query_row("SELECT COUNT(*) FROM notebooks", [], |r| r.get(0))
        .unwrap()
}

#[test]
fn the_digest_moves_so_bootstrap_refuses_and_reset_empties_the_store() {
    assert_ne!(
        without::cratestack_schema::SCHEMA_SHA256,
        with::cratestack_schema::SCHEMA_SHA256
    );
    let mut conn = Connection::open_in_memory().unwrap();
    without::cratestack_schema::store::bootstrap(&mut conn).unwrap();
    conn.execute("INSERT INTO notebooks VALUES (1, 'a')", [])
        .unwrap();
    assert_eq!(rows(&conn), 1);
    println!("rows before: {}", rows(&conn));

    let error = with::cratestack_schema::store::bootstrap(&mut conn).unwrap_err();
    assert!(
        matches!(error, BootstrapError::SchemaMismatch(_)),
        "{error:?}"
    );
    assert_eq!(rows(&conn), 1, "a refused bootstrap changes nothing");

    assert_eq!(
        with::cratestack_schema::store::bootstrap_or_reset(&mut conn).unwrap(),
        BootstrapOutcome::Reset
    );
    println!("rows after bootstrap_or_reset: {}", rows(&conn));
    assert_eq!(rows(&conn), 0);
}
