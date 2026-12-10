//! The SQLite `OfflineQueueStore` (ADR 0006 §5, §7; Q4 decided SQLite for `window`).
//!
//! One transaction advances the counter and inserts the item, so a crash
//! leaves both or neither. The counter lives in its own table, apart from
//! the items, so deleting delivered items never lowers it. The default
//! rollback journal with `synchronous=FULL` makes a committed transaction
//! durable before `COMMIT` returns.

use cratestack_core::{
    CratestackError, Enqueued, OfflineQueueStore, QueueItem, QueueStatus, QueuedRequest,
};
use rusqlite::{Connection, OptionalExtension, params};

use crate::bootstrap::sqlite_error;
use crate::store::SqliteStateStore;

pub(crate) const OFFLINE_SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS offline_counter (
      kid BLOB PRIMARY KEY,
      last INTEGER NOT NULL
    );
    CREATE TABLE IF NOT EXISTS offline_queue (
      kid BLOB NOT NULL,
      counter INTEGER NOT NULL,
      method TEXT NOT NULL,
      url TEXT NOT NULL,
      body BLOB NOT NULL,
      status INTEGER NOT NULL DEFAULT 0,
      http_status INTEGER,
      PRIMARY KEY (kid, counter)
    );
    CREATE TABLE IF NOT EXISTS offline_queue_header (
      kid BLOB NOT NULL,
      counter INTEGER NOT NULL,
      idx INTEGER NOT NULL,
      name TEXT NOT NULL,
      value TEXT NOT NULL,
      PRIMARY KEY (kid, counter, idx)
    );
";

const fn code(status: QueueStatus) -> i64 {
    match status {
        QueueStatus::Pending => 0,
        QueueStatus::Delivered => 1,
        QueueStatus::Rejected => 2,
    }
}

fn last(connection: &Connection, kid: &[u8]) -> Result<u32, CratestackError> {
    let last = connection
        .query_row(
            "SELECT last FROM offline_counter WHERE kid = ?1",
            [kid],
            |row| row.get::<_, u32>(0),
        )
        .optional()
        .map_err(sqlite_error)?;
    Ok(last.unwrap_or(0))
}

impl OfflineQueueStore for SqliteStateStore {
    fn last_counter(&self, kid: &[u8]) -> Result<u32, CratestackError> {
        self.with_connection(|connection| last(connection, kid))
    }

    fn enqueue(
        &self,
        kid: &[u8],
        counter: u32,
        request: &QueuedRequest,
    ) -> Result<Enqueued, CratestackError> {
        self.with_connection(|connection| {
            // IMMEDIATE takes the write lock now, so another process cannot
            // move the counter between the check and the update.
            let tx = connection
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(sqlite_error)?;
            if last(&tx, kid)?.checked_add(1) != Some(counter) {
                return Ok(Enqueued::CounterMoved);
            }
            tx.execute(
                "INSERT INTO offline_counter (kid, last) VALUES (?1, ?2)
                 ON CONFLICT(kid) DO UPDATE SET last = excluded.last",
                params![kid, counter],
            )
            .map_err(sqlite_error)?;
            tx.execute(
                "INSERT INTO offline_queue (kid, counter, method, url, body) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![kid, counter, request.method, request.url, request.body],
            )
            .map_err(sqlite_error)?;
            for (idx, (name, value)) in request.headers.iter().enumerate() {
                tx.execute(
                    "INSERT INTO offline_queue_header (kid, counter, idx, name, value) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![kid, counter, idx, name, value],
                )
                .map_err(sqlite_error)?;
            }
            tx.commit().map_err(sqlite_error)?;
            Ok(Enqueued::Stored)
        })
    }

    fn items(&self, kid: &[u8], status: QueueStatus) -> Result<Vec<QueueItem>, CratestackError> {
        self.with_connection(|connection| {
            let mut select = connection
                .prepare(
                    "SELECT counter, method, url, body, http_status FROM offline_queue
                     WHERE kid = ?1 AND status = ?2 ORDER BY counter ASC",
                )
                .map_err(sqlite_error)?;
            let mut headers = connection
                .prepare(
                    "SELECT name, value FROM offline_queue_header
                     WHERE kid = ?1 AND counter = ?2 ORDER BY idx ASC",
                )
                .map_err(sqlite_error)?;
            let rows = select
                .query_map(params![kid, code(status)], |row| {
                    Ok((
                        row.get::<_, u32>(0)?,
                        QueuedRequest {
                            method: row.get(1)?,
                            url: row.get(2)?,
                            headers: Vec::new(),
                            body: row.get(3)?,
                        },
                        row.get::<_, Option<u16>>(4)?,
                    ))
                })
                .map_err(sqlite_error)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(sqlite_error)?;
            let mut items = Vec::with_capacity(rows.len());
            for (counter, mut request, http_status) in rows {
                request.headers = headers
                    .query_map(params![kid, counter], |row| Ok((row.get(0)?, row.get(1)?)))
                    .map_err(sqlite_error)?
                    .collect::<Result<_, _>>()
                    .map_err(sqlite_error)?;
                items.push(QueueItem {
                    counter,
                    request,
                    status,
                    http_status,
                });
            }
            Ok(items)
        })
    }

    fn resolve(
        &self,
        kid: &[u8],
        counter: u32,
        status: QueueStatus,
        http_status: Option<u16>,
    ) -> Result<(), CratestackError> {
        self.with_connection(|connection| {
            connection
                .execute(
                    "UPDATE offline_queue SET status = ?3, http_status = ?4 WHERE kid = ?1 AND counter = ?2",
                    params![kid, counter, code(status), http_status],
                )
                .map(|_| ())
                .map_err(sqlite_error)
        })
    }

    fn purge_delivered(&self, kid: &[u8]) -> Result<u64, CratestackError> {
        self.with_connection(|connection| {
            let tx = connection.transaction().map_err(sqlite_error)?;
            let delivered = "SELECT counter FROM offline_queue WHERE kid = ?1 AND status = 1";
            tx.execute(
                &format!(
                    "DELETE FROM offline_queue_header WHERE kid = ?1 AND counter IN ({delivered})"
                ),
                [kid],
            )
            .map_err(sqlite_error)?;
            let removed = tx
                .execute(
                    "DELETE FROM offline_queue WHERE kid = ?1 AND status = 1",
                    [kid],
                )
                .map_err(sqlite_error)?;
            tx.commit().map_err(sqlite_error)?;
            Ok(removed as u64)
        })
    }
}
