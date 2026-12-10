//! Relation-traversing reads (cratestack#1447): latest row per parent
//! (`DISTINCT ON`), a filter over the winners, and a row-value keyset
//! bound, all under the read policy and soft-delete scope and on the
//! caller's transaction.

mod support;

use cratestack::include_server_schema;
use cratestack::sqlx::query;
use cratestack::{CratestackContext, IntoSqlValue, SortDirection, Value};
use support::pg;

include_server_schema!("tests/fixtures/relation_reads.cstack", db = Postgres);

fn ctx(owner: i64) -> CratestackContext {
    CratestackContext::authenticated([("id".to_owned(), Value::Int(owner))])
}

async fn reset_and_seed(pool: &cratestack::sqlx::PgPool) {
    query("DROP TABLE IF EXISTS shape_transitions")
        .execute(pool)
        .await
        .expect("drop");
    query(
        "CREATE TABLE shape_transitions (
            id BIGINT PRIMARY KEY, subject_id BIGINT NOT NULL, seq BIGINT NOT NULL,
            status TEXT NOT NULL, owner_id BIGINT NOT NULL, stamp BIGINT NOT NULL,
            deleted_at TIMESTAMPTZ
        )",
    )
    .execute(pool)
    .await
    .expect("create");
    // (id, subject, seq, status, owner, stamp, deleted)
    let rows: &[(i64, i64, i64, &str, i64, i64, bool)] = &[
        (1, 10, 1, "new", 1, 100, false),
        (2, 10, 2, "pending", 1, 100, false),
        (3, 10, 3, "done", 1, 200, true), // newest, but soft-deleted
        (4, 20, 1, "new", 1, 100, false),
        (5, 20, 2, "done", 2, 300, false), // newest, but another owner's
        (6, 30, 1, "pending", 1, 200, false),
        (7, 30, 2, "pending", 1, 200, false),
    ];
    for (id, subject, seq, status, owner, stamp, deleted) in rows {
        let del = if *deleted { "NOW()" } else { "NULL" };
        query(cratestack::sqlx::AssertSqlSafe(format!(
            "INSERT INTO shape_transitions VALUES ($1, $2, $3, $4, $5, $6, {del})"
        )))
        .bind(id)
        .bind(subject)
        .bind(seq)
        .bind(*status)
        .bind(owner)
        .bind(stamp)
        .execute(pool)
        .await
        .expect("seed");
    }
}

fn ids(rows: &[cratestack_schema::ShapeTransition]) -> Vec<i64> {
    rows.iter().map(|row| row.id).collect()
}

#[tokio::test]
async fn latest_per_parent_applies_policy_soft_delete_and_filters_on_the_winners() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let pool = &test_pg.pool;
    reset_and_seed(pool).await;
    let db = cratestack_schema::Cratestack::builder(pool.clone()).build();
    use cratestack_schema::shape_transition as t;

    let mut tx = pool.begin().await.expect("begin");
    let latest = db
        .shape_transition()
        .bind(ctx(1))
        .find_many()
        .latest_per(t::subjectId(), t::seq())
        .run_in_tx(&mut tx)
        .await
        .expect("latest per subject");
    // 10: the tombstone is skipped, id 2 wins. 20: owner 2's row is
    // hidden, id 4 wins. 30: id 7 has the highest seq.
    assert_eq!(ids(&latest), vec![2, 4, 7]);

    // A filter over the winners: subjects whose latest row is pending.
    let pending = db
        .shape_transition()
        .bind(ctx(1))
        .find_many()
        .latest_per(t::subjectId(), t::seq())
        .where_latest(t::status().eq("pending").into())
        .run_in_tx(&mut tx)
        .await
        .expect("latest pending");
    assert_eq!(ids(&pending), vec![2, 7]);

    // A plain where_ decides which rows compete, so subject 10 falls
    // back to its previous row.
    let competing = db
        .shape_transition()
        .bind(ctx(1))
        .find_many()
        .where_(t::status().ne("pending"))
        .latest_per(t::subjectId(), t::seq())
        .limit(2)
        .run_in_tx(&mut tx)
        .await
        .expect("competing rows");
    assert_eq!(ids(&competing), vec![1, 4]);

    // The other owner sees only its own row.
    let other = db
        .shape_transition()
        .bind(ctx(2))
        .find_many()
        .distinct_on([t::subjectId()])
        .order_by(t::seq().desc())
        .run_in_tx(&mut tx)
        .await
        .expect("other owner");
    assert_eq!(ids(&other), vec![5]);
    tx.rollback().await.expect("rollback");

    // A row lock cannot combine with the shaped read; neither can a
    // latest-filter without a distinct.
    let locked = db
        .shape_transition()
        .bind(ctx(1))
        .find_many()
        .for_update()
        .latest_per(t::subjectId(), t::seq())
        .preview_scoped_sql();
    assert!(locked.is_err());
    let orphan = db
        .shape_transition()
        .bind(ctx(1))
        .find_many()
        .shaped()
        .where_latest(t::status().eq("new").into())
        .preview_scoped_sql();
    assert!(orphan.is_err());
}

#[tokio::test]
async fn tuple_keyset_pages_without_gaps_and_stays_scoped() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let pool = &test_pg.pool;
    reset_and_seed(pool).await;
    let db = cratestack_schema::Cratestack::builder(pool.clone()).build();
    use cratestack_schema::shape_transition as t;

    // Owner 1 sees ids 1, 2, 4, 6, 7 ordered by (stamp, id).
    let mut seen = Vec::new();
    let mut cursor: Option<(i64, i64)> = None;
    loop {
        let mut find = db.shape_transition().bind(ctx(1)).find_many().shaped();
        if let Some((stamp, id)) = cursor {
            find = find.after_tuple(
                [t::stamp().column_name(), t::id().column_name()],
                [stamp.into_sql_value(), id.into_sql_value()],
                SortDirection::Asc,
            );
        } else {
            find = find.order_by(t::stamp().asc()).order_by(t::id().asc());
        }
        let page = find.limit(2).run().await.expect("page");
        let Some(last) = page.last() else { break };
        cursor = Some((last.stamp, last.id));
        seen.extend(ids(&page));
    }
    assert_eq!(seen, vec![1, 2, 4, 6, 7]);

    let sql = db
        .shape_transition()
        .bind(ctx(1))
        .find_many()
        .after_tuple(
            [t::stamp().column_name(), t::id().column_name()],
            [100_i64.into_sql_value(), 2_i64.into_sql_value()],
            SortDirection::Asc,
        )
        .preview_scoped_sql()
        .expect("sql");
    assert!(sql.contains("(stamp, id) > ($1, $2)"), "{sql}");
    assert!(sql.contains("deleted_at IS NULL"), "{sql}");

    let null = db
        .shape_transition()
        .bind(ctx(1))
        .find_many()
        .after_tuple(
            [t::stamp().column_name()],
            [cratestack::SqlValue::NullInt],
            SortDirection::Asc,
        )
        .preview_scoped_sql();
    assert!(null.is_err(), "a NULL cursor value is refused");
}
