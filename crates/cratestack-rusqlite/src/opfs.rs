//! OPFS bootstrap for `wasm32-unknown-unknown`.
//!
//! `rusqlite` swaps its FFI to `sqlite-wasm-rs` on wasm32 transparently,
//! but it defaults to the in-memory VFS — persistent storage in the browser
//! requires installing the OPFS SAH-pool VFS first. This module wraps
//! [`sqlite_wasm_vfs::sahpool::install`] so callers don't need to depend on
//! the raw VFS crate directly.
//!
//! ## Worker requirement
//!
//! OPFS `SyncAccessHandle` is available **only inside a Dedicated Worker**
//! per the spec. Calling [`install_opfs_vfs`] from the main thread returns
//! [`OpfsInstallError::NotSupported`]. Browser apps wanting offline storage
//! must spawn a worker, run the runtime there, and `postMessage` between
//! main thread and worker.
//!
//! ## Usage
//!
//! ```ignore
//! # async fn run() -> Result<(), Box<dyn std::error::Error>> {
//! use cratestack_rusqlite::{RusqliteRuntime, opfs};
//!
//! opfs::install_opfs_vfs(&opfs::OpfsOptions::default()).await?;
//! let runtime = RusqliteRuntime::open("opfs-sahpool.db")?;
//! # Ok(()) }
//! ```
//!
//! The filename `"opfs-sahpool.db"` (or any name) maps to a file inside the
//! OPFS sub-directory configured by [`OpfsOptions::directory`]. The VFS is
//! registered as the default on first install, so subsequent `Connection::
//! open()` calls automatically route through it.

use sqlite_wasm_vfs::sahpool::{OpfsSAHPoolCfgBuilder, install as sahpool_install};

use sqlite_wasm_rs::WasmOsCallback;

/// Options for the OPFS SAH-pool VFS.
#[derive(Debug, Clone)]
pub struct OpfsOptions {
    /// VFS name as registered with sqlite. Defaults to `"opfs-sahpool"`.
    pub vfs_name: String,
    /// OPFS sub-directory the pool uses for metadata. Defaults to `".opfs-sahpool"`.
    pub directory: String,
    /// Pre-allocated SyncAccessHandle count. Each open DB file (main + journal)
    /// consumes one. Defaults to 6.
    pub initial_capacity: u32,
    /// Wipe the pool on init. Useful for tests and "logged out, clear data"
    /// flows. Defaults to false.
    pub clear_on_init: bool,
    /// Register this VFS as the sqlite default so plain
    /// `Connection::open(filename)` routes through it. Defaults to true.
    pub set_as_default: bool,
}

impl Default for OpfsOptions {
    fn default() -> Self {
        Self {
            vfs_name: "opfs-sahpool".into(),
            directory: ".opfs-sahpool".into(),
            initial_capacity: 6,
            clear_on_init: false,
            set_as_default: true,
        }
    }
}

/// Errors surfaced by [`install_opfs_vfs`].
#[derive(Debug)]
pub enum OpfsInstallError {
    /// The runtime context isn't a Dedicated Worker (OPFS `SyncAccessHandle`
    /// is worker-only).
    NotSupported,
    /// The VFS install failed for any other reason — see the inner string.
    Vfs(String),
}

impl std::fmt::Display for OpfsInstallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotSupported => {
                write!(f, "OPFS install requires a Dedicated Worker context")
            }
            Self::Vfs(message) => write!(f, "OPFS VFS install failed: {message}"),
        }
    }
}

impl std::error::Error for OpfsInstallError {}

/// Install the OPFS SAH-pool VFS so that `RusqliteRuntime::open(filename)`
/// persists across page reloads. Must run inside a Dedicated Worker.
pub async fn install_opfs_vfs(options: &OpfsOptions) -> Result<(), OpfsInstallError> {
    let cfg = OpfsSAHPoolCfgBuilder::new()
        .vfs_name(&options.vfs_name)
        .directory(&options.directory)
        .clear_on_init(options.clear_on_init)
        // `u32` -> `usize` is lossless on wasm32, the only target this module builds for.
        .initial_capacity(options.initial_capacity as usize)
        .build();
    sahpool_install::<WasmOsCallback>(&cfg, options.set_as_default)
        .await
        .map(|_| ())
        .map_err(classify_install)
}

/// Errors surfaced by [`delete_store`].
#[derive(Debug)]
pub enum OpfsDeleteError {
    /// A connection to the store is still open (in this worker, or the pool
    /// is held by another context), so the files cannot be removed. Close
    /// every connection first.
    InUse(String),
    /// Opening the pool failed, see [`OpfsInstallError`].
    Install(OpfsInstallError),
    /// Removal failed for any other reason.
    Vfs(String),
}

impl std::fmt::Display for OpfsDeleteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InUse(name) => write!(f, "OPFS store {name:?} is in use; close its connections"),
            Self::Install(error) => write!(f, "{error}"),
            Self::Vfs(message) => write!(f, "OPFS store delete failed: {message}"),
        }
    }
}

impl std::error::Error for OpfsDeleteError {}

/// Delete the OPFS store `name` with its `-journal`, `-wal` and `-shm`
/// sidecars. Missing files are ignored. Must run inside a Dedicated Worker.
///
/// The pool refuses to remove a file with an open connection, so deleting a
/// store that is still open (same worker) returns [`OpfsDeleteError::InUse`]
/// and removes nothing it cannot. A second tab cannot even acquire the pool's
/// exclusive handles; that surfaces as an install error, never a silent delete.
///
/// `options` must name the same `vfs_name` and `directory` the store was
/// opened with. This never wipes the pool and never changes the default VFS.
pub async fn delete_store(name: &str, options: &OpfsOptions) -> Result<(), OpfsDeleteError> {
    use rsqlite_vfs::VfsFilesManager;

    let cfg = OpfsSAHPoolCfgBuilder::new()
        .vfs_name(&options.vfs_name)
        .directory(&options.directory)
        .clear_on_init(false)
        .initial_capacity(options.initial_capacity as usize)
        .build();
    let util = sahpool_install::<WasmOsCallback>(&cfg, false)
        .await
        .map_err(|error| OpfsDeleteError::Install(classify_install(error)))?;
    // Sidecars first, so a failure never leaves a main file without them.
    for file in [
        format!("{name}-journal"),
        format!("{name}-wal"),
        format!("{name}-shm"),
        name.to_owned(),
    ] {
        util.remove(&file).map_err(|error| {
            let text = format!("{error:?}");
            if text.contains("FileInUse") {
                OpfsDeleteError::InUse(name.to_owned())
            } else {
                OpfsDeleteError::Vfs(text)
            }
        })?;
    }
    Ok(())
}

fn classify_install(error: impl std::fmt::Debug) -> OpfsInstallError {
    let text = format!("{error:?}");
    if text.contains("NotSupported") {
        OpfsInstallError::NotSupported
    } else {
        OpfsInstallError::Vfs(text)
    }
}
