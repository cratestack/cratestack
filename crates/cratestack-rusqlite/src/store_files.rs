//! Deleting a store's files on native targets (cratestack#1382).
//!
//! The browser counterpart is `opfs::delete_store`, in `opfs.rs`.

use std::ffi::OsString;
use std::io;
use std::path::Path;

/// SQLite's side files: the write-ahead log, its shared-memory index and the
/// rollback journal.
const SIDECARS: [&str; 3] = ["-wal", "-shm", "-journal"];

/// Delete the database file at `path` and its `-wal`, `-shm` and `-journal`
/// files. A file that is not there is not an error, so deleting a store
/// that was never created, or twice, succeeds.
///
/// Close every connection to the store first. Unix lets you unlink a file
/// another connection has open, which leaves that connection writing to a
/// file nothing can reach; Windows refuses and this returns the error. The
/// sidecars go first, so a failure leaves a main file that opens, not a
/// database whose log has vanished.
pub fn delete_store(path: impl AsRef<Path>) -> io::Result<()> {
    let path = path.as_ref();
    for suffix in SIDECARS {
        let mut name: OsString = path.as_os_str().to_owned();
        name.push(suffix);
        remove_if_present(Path::new(&name))?;
    }
    remove_if_present(path)
}

fn remove_if_present(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}
