// `.cstack` schemas use camelCase field names by convention; the generated
// model struct mirrors that, and `NoteView` shadows it for the JS side. Allow
// the case mismatch crate-wide rather than renaming through the wire.
#![allow(non_snake_case)]

//! Browser-targeted embedded SQLite example.
//!
//! Same `.cstack` schema and same `include_embedded_schema!`-driven
//! `ModelDelegate` API as the native `embedded-cli` example — only the
//! runtime open path and the JS-facing surface differ. The Rust code below
//! compiles to `wasm32-unknown-unknown`; the JS side (in `web/`) loads the
//! resulting wasm bundle inside a Dedicated Worker, installs OPFS for
//! persistence, and calls these exports over a `postMessage` RPC.
//!
//! The `#[cfg(target_arch = "wasm32")]` gates around the wasm-bindgen
//! surface let the same crate `cargo check` cleanly on native (without
//! pulling wasm-bindgen) so the workspace stays green on every platform.

use cratestack_macros::include_embedded_schema;
use serde::{Deserialize, Serialize};

include_embedded_schema!("schema.cstack");

/// Shape of `add_note(...)`'s JS-side argument.
#[derive(Debug, Clone, Deserialize)]
pub struct NewNote {
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub pinned: bool,
}

/// Shape of the JS-side view of a `Note` row. Mirrors the generated model
/// struct but uses string `id` (uuid-as-text) for JSON-friendly transport.
#[derive(Debug, Clone, Serialize)]
pub struct NoteView {
    pub id: String,
    pub title: String,
    pub body: String,
    pub pinned: bool,
    pub completed: bool,
    pub createdAt: String,
    pub updatedAt: String,
}

impl From<cratestack_schema::Note> for NoteView {
    fn from(value: cratestack_schema::Note) -> Self {
        Self {
            id: value.id.hyphenated().to_string(),
            title: value.title,
            body: value.body,
            pinned: value.pinned,
            completed: value.completed,
            createdAt: value.createdAt.to_rfc3339(),
            updatedAt: value.updatedAt.to_rfc3339(),
        }
    }
}

// -----------------------------------------------------------------------------
// wasm-bindgen surface
// -----------------------------------------------------------------------------

#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::*;
    // Same pre-existing gap `examples/embedded-browser-vite/src/lib.rs`
    // already fixed (issue #287), back-ported here: this module never
    // actually compiled to wasm32 — there is no CI coverage for that target
    // — and was missing the same imports the `tests` module below already
    // has for the identical types (`create_table_sql`, `DateTime`, `Uuid`,
    // `ModelDelegate`). The two files are otherwise byte-identical, so the
    // fix landed on one and not the other. `cargo check` on the host does
    // not catch this; only a wasm32 build does.
    use cratestack::DateTime;
    use cratestack_rusqlite::opfs;
    use cratestack_rusqlite::*;
    use std::cell::RefCell;
    use uuid::Uuid;
    use wasm_bindgen::prelude::*;

    thread_local! {
        static RUNTIME: RefCell<Option<RusqliteRuntime>> = RefCell::new(None);
    }

    /// Install the panic hook so Rust panics produce useful browser
    /// console output. Call once on worker startup.
    #[wasm_bindgen]
    pub fn init_panic_hook() {
        console_error_panic_hook::set_once();
    }

    /// Install the OPFS SAH-pool VFS. **Must be called inside a Dedicated
    /// Worker** — OPFS `SyncAccessHandle` is worker-only by spec.
    #[wasm_bindgen]
    pub async fn install_opfs() -> Result<(), JsValue> {
        opfs::install_opfs_vfs(&opfs::OpfsOptions::default())
            .await
            .map_err(|error| JsValue::from_str(&format!("opfs install failed: {error}")))
    }

    /// Open (or create) the database file. Pass a name like `"notes.db"`;
    /// the SAH-pool VFS persists it under its OPFS metadata directory.
    /// Bootstraps the `Note` table on first call.
    #[wasm_bindgen]
    pub fn open_db(filename: &str) -> Result<(), JsValue> {
        // Creates the schema, or wipes and re-creates it when the stored
        // digest differs: the local cache is rebuilt from the server.
        let runtime = cratestack_schema::store::open_or_reset(filename)
            .map_err(|error| JsValue::from_str(&format!("open failed: {error}")))?;
        RUNTIME.with(|cell| {
            *cell.borrow_mut() = Some(runtime);
        });
        Ok(())
    }

    /// Open an in-memory database. Useful when OPFS is unavailable (e.g.
    /// when the host page isn't running this code inside a worker).
    #[wasm_bindgen]
    pub fn open_in_memory() -> Result<(), JsValue> {
        let runtime = cratestack_schema::store::open(":memory:")
            .map_err(|error| JsValue::from_str(&format!("open_in_memory failed: {error}")))?;
        RUNTIME.with(|cell| {
            *cell.borrow_mut() = Some(runtime);
        });
        Ok(())
    }

    /// Close the open database and delete `filename` from OPFS with its
    /// `-journal`, `-wal` and `-shm` files (sign-out). Another tab holding
    /// the store makes this fail rather than delete under it.
    #[wasm_bindgen]
    pub async fn delete_db(filename: &str) -> Result<(), JsValue> {
        RUNTIME.with(|cell| cell.borrow_mut().take());
        opfs::delete_store(filename, &opfs::OpfsOptions::default())
            .await
            .map_err(|error| JsValue::from_str(&format!("delete failed: {error}")))
    }

    fn with_runtime<R>(
        f: impl FnOnce(&RusqliteRuntime) -> Result<R, cratestack_rusqlite::RusqliteError>,
    ) -> Result<R, JsValue> {
        RUNTIME.with(|cell| match cell.borrow().as_ref() {
            Some(runtime) => f(runtime).map_err(|error| JsValue::from_str(&error.to_string())),
            None => Err(JsValue::from_str(
                "database not open — call open_db / open_in_memory first",
            )),
        })
    }

    #[wasm_bindgen]
    pub fn add_note(input: JsValue) -> Result<JsValue, JsValue> {
        let parsed: NewNote = serde_wasm_bindgen::from_value(input)
            .map_err(|error| JsValue::from_str(&format!("invalid input: {error}")))?;
        let now = DateTime::now();
        let id = Uuid::new_v4();
        with_runtime(|runtime| {
            let notes = ModelDelegate::new(runtime, &cratestack_schema::NOTE_MODEL);
            notes
                .create(
                    cratestack_schema::CreateNoteInput::builder()
                        .id(id)
                        .title(parsed.title)
                        .body(parsed.body)
                        .pinned(parsed.pinned)
                        .completed(false)
                        .createdAt(now)
                        .updatedAt(now)
                        .build(),
                )
                .run()
        })
        .and_then(|note| {
            serde_wasm_bindgen::to_value(&NoteView::from(note))
                .map_err(|error| JsValue::from_str(&format!("serialize: {error}")))
        })
    }

    #[wasm_bindgen]
    pub fn list_notes(only_open: bool) -> Result<JsValue, JsValue> {
        with_runtime(|runtime| {
            let notes = ModelDelegate::new(runtime, &cratestack_schema::NOTE_MODEL);
            let mut query = notes
                .find_many()
                .order_by(cratestack_schema::note::createdAt().desc())
                .limit(200);
            if only_open {
                query = query.where_(cratestack_schema::note::completed().is_false());
            }
            query.run()
        })
        .and_then(|rows| {
            let views: Vec<NoteView> = rows.into_iter().map(NoteView::from).collect();
            serde_wasm_bindgen::to_value(&views)
                .map_err(|error| JsValue::from_str(&format!("serialize: {error}")))
        })
    }

    #[wasm_bindgen]
    pub fn mark_done(id: &str) -> Result<JsValue, JsValue> {
        let uuid = Uuid::parse_str(id)
            .map_err(|error| JsValue::from_str(&format!("bad uuid: {error}")))?;
        with_runtime(|runtime| {
            let notes = ModelDelegate::new(runtime, &cratestack_schema::NOTE_MODEL);
            notes
                .update(uuid)
                .set(
                    cratestack_schema::UpdateNoteInput::builder()
                        .completed(true)
                        .updatedAt(DateTime::now())
                        .build(),
                )
                .run()
        })
        .and_then(|note| {
            serde_wasm_bindgen::to_value(&NoteView::from(note))
                .map_err(|error| JsValue::from_str(&format!("serialize: {error}")))
        })
    }

    #[wasm_bindgen]
    pub fn delete_note(id: &str) -> Result<JsValue, JsValue> {
        let uuid = Uuid::parse_str(id)
            .map_err(|error| JsValue::from_str(&format!("bad uuid: {error}")))?;
        with_runtime(|runtime| {
            let notes = ModelDelegate::new(runtime, &cratestack_schema::NOTE_MODEL);
            notes.delete(uuid).run()
        })
        .and_then(|note| {
            serde_wasm_bindgen::to_value(&NoteView::from(note))
                .map_err(|error| JsValue::from_str(&format!("serialize: {error}")))
        })
    }
}

// Re-export the wasm exports at crate root so wasm-bindgen sees them.
#[cfg(target_arch = "wasm32")]
pub use wasm::*;

// -----------------------------------------------------------------------------
// Native test: same delegate paths exercised in-memory. Catches schema /
// macro regressions without needing a browser.
// -----------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use cratestack::{DateTime, delete_store};
    use cratestack_rusqlite::*;
    use uuid::Uuid;

    #[test]
    fn store_survives_reopen_and_delete_store_removes_it() {
        let dir = std::env::temp_dir().join(format!("tauri-web-store-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("notes.db");
        drop(cratestack_schema::store::open_or_reset(&path).unwrap());
        // A second open finds the recorded digest and changes nothing.
        drop(cratestack_schema::store::open_or_reset(&path).unwrap());
        assert!(path.exists());
        delete_store(&path).unwrap();
        assert!(!path.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn in_memory_crud_round_trip() {
        let runtime = cratestack_schema::store::open(":memory:").unwrap();
        let notes = ModelDelegate::new(&runtime, &cratestack_schema::NOTE_MODEL);
        let now = DateTime::now();
        let created = notes
            .create(cratestack_schema::CreateNoteInput {
                id: Uuid::new_v4(),
                title: "First note".into(),
                body: "Hello from wasm".into(),
                pinned: true,
                completed: false,
                createdAt: now,
                updatedAt: now,
            })
            .run()
            .unwrap();
        let view: NoteView = created.into();
        assert_eq!(view.title, "First note");
        assert!(view.pinned);
        assert!(!view.completed);

        let listed = notes.find_many().run().unwrap();
        assert_eq!(listed.len(), 1);
    }
}
