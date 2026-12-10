//! cratestack#1447: `FilterExpr::relation_none` (`NOT EXISTS`) applies the
//! related model's read scope, so a related row the caller cannot read
//! (another owner's, or soft-deleted) does not count as present. Only
//! SQL-render unit tests covered this before; this runs it on Postgres.
//!
//! Skips quietly without a database (see `tests/support/pg.rs`).

mod support;

use cratestack::include_server_schema;
use cratestack::sqlx::{PgPool, query};
use cratestack::{CratestackContext, FilterExpr, RelatedReadScope, Value};
use support::pg;

include_server_schema!("tests/fixtures/relation_none_scope.cstack", db = Postgres);

use cratestack_schema::models::NONE_NOTE_MODEL;
use cratestack_schema::none_note;

fn ctx(owner: i64) -> CratestackContext {
    CratestackContext::authenticated([("id".to_owned(), Value::Int(owner))])
}

async fn seed(pool: &PgPool) {
    for table in ["none_notes", "none_alerts"] {
        query(cratestack::sqlx::AssertSqlSafe(format!(
            "DROP TABLE IF EXISTS {table}"
        )))
        .execute(pool)
        .await
        .expect("drop");
    }
    query("CREATE TABLE none_alerts (id BIGINT PRIMARY KEY, title TEXT NOT NULL)")
        .execute(pool)
        .await
        .expect("alerts");
    query(
        "CREATE TABLE none_notes (id BIGINT PRIMARY KEY, alert_id BIGINT NOT NULL, \
         kind TEXT NOT NULL, owner_id BIGINT NOT NULL, deleted_at TIMESTAMPTZ)",
    )
    .execute(pool)
    .await
    .expect("notes");
    for id in 1..=5_i64 {
        query("INSERT INTO none_alerts VALUES ($1, 'alert')")
            .bind(id)
            .execute(pool)
            .await
            .expect("alert");
    }
    // (id, alert, kind, owner, deleted)
    let notes: &[(i64, i64, &str, i64, bool)] = &[
        (1, 1, "ack", 1, false),   // readable by owner 1
        (2, 2, "ack", 2, false),   // owner 2's: hidden from owner 1
        (3, 3, "ack", 1, true),    // soft-deleted: hidden from everyone
        (5, 5, "other", 1, false), // readable, but not an ack
    ];
    for (id, alert, kind, owner, deleted) in notes {
        let del = if *deleted { "NOW()" } else { "NULL" };
        query(cratestack::sqlx::AssertSqlSafe(format!(
            "INSERT INTO none_notes VALUES ($1, $2, $3, $4, {del})"
        )))
        .bind(id)
        .bind(alert)
        .bind(kind)
        .bind(owner)
        .execute(pool)
        .await
        .expect("note");
    }
}

fn no_ack(scope: RelatedReadScope) -> FilterExpr {
    FilterExpr::relation_none(
        "none_alerts",
        "id",
        "none_notes",
        "alert_id",
        none_note::kind().eq("ack").into(),
        scope,
    )
}

async fn alerts_without_ack(
    db: &cratestack_schema::Cratestack,
    owner: i64,
    scope: RelatedReadScope,
) -> Vec<i64> {
    db.none_alert()
        .bind(ctx(owner))
        .find_many()
        .where_expr(no_ack(scope))
        .order_by(cratestack_schema::none_alert::id().asc())
        .run()
        .await
        .expect("anti-join")
        .iter()
        .map(|a| a.id)
        .collect()
}

#[tokio::test]
async fn relation_none_ignores_related_rows_the_caller_cannot_read() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let pool = &test_pg.pool;
    seed(pool).await;
    let db = cratestack_schema::Cratestack::builder(pool.clone()).build();
    let scope = NONE_NOTE_MODEL.related_read_scope();

    // Owner 1 can read ack 1 only: alert 1 is excluded. Alert 2's ack is
    // owner 2's and alert 3's is soft-deleted, so neither counts and both
    // alerts read as having no ack, like 4 (no notes) and 5 (not an ack).
    assert_eq!(alerts_without_ack(&db, 1, scope).await, vec![2, 3, 4, 5]);
    // Owner 2 reads ack 2 only, so alert 1 comes back and alert 2 goes.
    assert_eq!(alerts_without_ack(&db, 2, scope).await, vec![1, 3, 4, 5]);

    // Control: with no related scope the same anti-join sees every ack,
    // owner 2's and the soft-deleted one too, and excludes alerts 1-3.
    // This is what the scope above changes.
    let unscoped = alerts_without_ack(&db, 1, RelatedReadScope::Unscoped).await;
    assert_eq!(unscoped, vec![4, 5]);

    let sql = db
        .none_alert()
        .bind(ctx(1))
        .find_many()
        .where_expr(no_ack(scope))
        .preview_scoped_sql();
    assert!(sql.contains("NOT EXISTS"), "{sql}");
}
