//! `aggregate().group_by(..).select(..).having(..)` on the embedded
//! backend (cratestack#1446): per-group rows, `FILTER`, `HAVING` with
//! bound values, soft-delete scope, and the caller's connection.

use cratestack_rusqlite::{
    FromRusqliteRow, HavingExpr, ModelDelegate, RusqliteError, RusqliteRuntime, agg,
};
use cratestack_sql::{FieldRef, ModelColumn, ModelDescriptor};
use rusqlite::Row;

struct Job;

#[derive(Debug, PartialEq)]
struct Census {
    kind: String,
    count: i64,
    overdue: i64,
}

impl FromRusqliteRow for Census {
    fn from_rusqlite_row(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            kind: row.get("kind")?,
            count: row.get("count")?,
            overdue: row.get("overdue")?,
        })
    }
}

struct Pair(String, i64);

impl FromRusqliteRow for Pair {
    fn from_rusqlite_row(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self(row.get(0)?, row.get(1)?))
    }
}

const COLUMNS: &[ModelColumn] = &[
    ModelColumn {
        rust_name: "id",
        sql_name: "id",
    },
    ModelColumn {
        rust_name: "kind",
        sql_name: "kind",
    },
    ModelColumn {
        rust_name: "due_at",
        sql_name: "due_at",
    },
    ModelColumn {
        rust_name: "amount",
        sql_name: "amount",
    },
    ModelColumn {
        rust_name: "deleted_at",
        sql_name: "deleted_at",
    },
];

static JOB: ModelDescriptor<Job, i64> = ModelDescriptor::new(
    "Job",
    "grouped_sqlite_jobs",
    COLUMNS,
    "id",
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    None,
    false,
    &[],
    &[],
    Some("deleted_at"),
    None,
    &[],
);

fn setup() -> RusqliteRuntime {
    let runtime = RusqliteRuntime::open_in_memory().expect("open");
    runtime
        .with_connection(|conn| {
            conn.execute_batch(
                "CREATE TABLE grouped_sqlite_jobs (id INTEGER PRIMARY KEY, kind TEXT NOT NULL,
                    due_at INTEGER NOT NULL, amount INTEGER NOT NULL, deleted_at TEXT);
                 INSERT INTO grouped_sqlite_jobs VALUES
                    (1, 'rent', 50, 100, NULL), (2, 'rent', 10, 200, NULL),
                    (3, 'rent', 5, 1, '2026-01-01'), (4, 'fee', 30, 7, NULL);",
            )
            .expect("seed");
            Ok(())
        })
        .unwrap();
    runtime
}

fn due() -> FieldRef<Job, i64> {
    FieldRef::new("due_at")
}

#[test]
fn grouped_census_with_filter_and_soft_delete_scope() {
    let runtime = setup();
    let delegate = ModelDelegate::new(&runtime, &JOB);
    let rows: Vec<Census> = delegate
        .aggregate()
        .group_by(["kind"])
        .select([
            agg::count_all(),
            agg::count_all().filter(due().lt(20i64)).alias("overdue"),
        ])
        .run()
        .expect("grouped");
    assert_eq!(
        rows,
        vec![
            Census {
                kind: "fee".into(),
                count: 1,
                overdue: 0
            },
            Census {
                kind: "rent".into(),
                count: 2,
                overdue: 1
            },
        ],
        "tombstone excluded, groups ordered",
    );
}

#[test]
fn having_binds_values_and_combines() {
    let runtime = setup();
    let delegate = ModelDelegate::new(&runtime, &JOB);
    let grouped = || {
        delegate
            .aggregate()
            .group_by(["kind"])
            .select([agg::count_all()])
    };

    let busy: Vec<Pair> = grouped().having(agg::count_all().gt(1i64)).run().unwrap();
    assert_eq!(busy.len(), 1);
    assert_eq!((busy[0].0.as_str(), busy[0].1), ("rent", 2));

    let anded: Vec<Pair> = grouped()
        .having(agg::count_all().gte(1i64))
        .having(agg::sum("amount").gt(250i64))
        .run()
        .unwrap();
    assert_eq!(anded.len(), 1, "rent sums to 300 without the tombstone");

    let either: Vec<Pair> = grouped()
        .having(HavingExpr::any([
            agg::count_all().gt(1i64),
            agg::min("due_at").eq(30i64),
        ]))
        .run()
        .unwrap();
    assert_eq!(either.len(), 2);

    let none: Vec<Pair> = grouped()
        .having(agg::min("kind").eq("x'; DROP TABLE grouped_sqlite_jobs; --"))
        .run()
        .unwrap();
    assert!(none.is_empty());

    let (sql, binds) = grouped()
        .where_(due().gt(0i64))
        .having(agg::count_all().gt(1i64))
        .render()
        .unwrap();
    assert!(sql.contains("GROUP BY kind HAVING COUNT(*) > ?"), "{sql}");
    assert!(sql.ends_with("ORDER BY kind"), "{sql}");
    assert_eq!(binds.len(), 2);
}

#[test]
fn no_group_by_having_and_validation() {
    let runtime = setup();
    let delegate = ModelDelegate::new(&runtime, &JOB);
    let rows: Vec<Pair2> = delegate
        .aggregate()
        .group_by(Vec::<&'static str>::new())
        .select([agg::count_all()])
        .having(agg::count_all().gt(100i64))
        .run()
        .unwrap();
    assert!(rows.is_empty());

    let empty = delegate.aggregate().group_by(["kind"]).render();
    assert!(matches!(empty, Err(RusqliteError::Validation(_))));
    let dup = delegate
        .aggregate()
        .group_by(["kind"])
        .select([agg::count_all(), agg::count_all()])
        .render();
    assert!(matches!(dup, Err(RusqliteError::Validation(_))));

    // On the caller's connection.
    let rows: Vec<Pair> = runtime
        .with_connection(|conn| {
            delegate
                .aggregate()
                .group_by(["kind"])
                .select([agg::count_all()])
                .run_in_tx(conn)
        })
        .unwrap();
    assert_eq!(rows.len(), 2);
}

struct Pair2;

impl FromRusqliteRow for Pair2 {
    fn from_rusqlite_row(_: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self)
    }
}
