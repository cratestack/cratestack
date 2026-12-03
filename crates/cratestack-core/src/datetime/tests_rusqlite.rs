//! SQLite TEXT storage for `DateTime`, through a real in-memory database.

use rusqlite::Connection;

use super::DateTime;

fn connection() -> Connection {
    let connection = Connection::open_in_memory().unwrap();
    // BLOB affinity, as the embedded backend declares every column.
    connection
        .execute_batch("CREATE TABLE t (id INTEGER PRIMARY KEY, v BLOB);")
        .unwrap();
    connection
}

#[test]
fn a_date_time_is_stored_as_six_digit_rfc_3339_text() {
    let connection = connection();
    let value = DateTime::from_unix(1_767_323_045, 120_000_000).unwrap();
    connection
        .execute("INSERT INTO t (id, v) VALUES (1, ?1)", (value,))
        .unwrap();
    let (read, text, storage): (DateTime, String, String) = connection
        .query_row("SELECT v, v, typeof(v) FROM t WHERE id = 1", [], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .unwrap();
    assert_eq!(read, value);
    assert_eq!(text, "2026-01-02T03:04:05.120000Z");
    assert_eq!(storage, "text");
}

#[test]
fn a_row_written_with_another_offset_reads_as_utc() {
    let connection = connection();
    connection
        .execute(
            "INSERT INTO t (id, v) VALUES (1, '2026-01-02T05:04:05+02:00')",
            (),
        )
        .unwrap();
    let read: DateTime = connection
        .query_row("SELECT v FROM t WHERE id = 1", [], |row| row.get(0))
        .unwrap();
    assert_eq!(read.to_string(), "2026-01-02T03:04:05Z");
}

#[test]
fn an_integer_column_is_refused() {
    let connection = connection();
    connection
        .execute("INSERT INTO t (id, v) VALUES (1, 1767323045)", ())
        .unwrap();
    let read = connection.query_row("SELECT v FROM t WHERE id = 1", [], |row| {
        row.get::<_, DateTime>(0)
    });
    assert!(read.is_err());
}
