//! `handle_diff` with `postgres_min_version = 18` writes the `NOT VALID`
//! migration and a `_validate` one after it (cratestack#1452).

use std::fs;
use std::path::Path;

use tempfile::TempDir;

use super::diff_cmd::handle_diff;
use crate::cli_types::MigrateBackendArg;

fn schema(setting: &str, note: &str) -> String {
    format!(
        "datasource db {{\n  provider = \"postgresql\"\n  url = env(\"DATABASE_URL\")\n  \
         {setting}\n}}\n\nmodel Member {{\n  id Int @id\n  note {note}\n}}\n"
    )
}

fn diff(dir: &Path, source: &str, name: &str) {
    let path = dir.join("schema.cstack");
    fs::write(&path, source).unwrap();
    handle_diff(
        path,
        dir.join("migrations"),
        MigrateBackendArg::Postgres,
        name.to_owned(),
        false,
    )
    .expect("diff");
}

fn dir_named(dir: &Path, suffix: &str) -> Option<std::path::PathBuf> {
    fs::read_dir(dir.join("migrations/postgres"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.to_string_lossy().ends_with(suffix))
}

#[test]
fn eighteen_writes_a_not_valid_migration_and_a_validate_migration() {
    let dir = TempDir::new().expect("tempdir");
    diff(
        dir.path(),
        &schema("postgres_min_version = 18", "String?"),
        "initial",
    );
    diff(
        dir.path(),
        &schema("postgres_min_version = 18", "String"),
        "require_note",
    );

    let first = dir_named(dir.path(), "_require_note").expect("first migration");
    let validate = dir_named(dir.path(), "_require_note_validate").expect("validate migration");
    assert!(first.file_name().unwrap() < validate.file_name().unwrap());
    let up = fs::read_to_string(first.join("up.sql")).unwrap();
    assert!(
        up.contains("ADD CONSTRAINT members_note_not_null NOT NULL note NOT VALID;"),
        "{up}"
    );
    assert!(!first.join("up.pre.sql").exists());
    let validate_up = fs::read_to_string(validate.join("up.sql")).unwrap();
    assert!(
        validate_up.contains("VALIDATE CONSTRAINT members_note_not_null;"),
        "{validate_up}"
    );
    assert!(validate.join("up.pre.sql").exists());
    assert!(validate.join("down.sql").exists());
}

#[test]
fn unset_keeps_the_up_pre_scaffold_and_writes_no_validate_migration() {
    let dir = TempDir::new().expect("tempdir");
    diff(dir.path(), &schema("", "String?"), "initial");
    diff(dir.path(), &schema("", "String"), "require_note");

    let first = dir_named(dir.path(), "_require_note").expect("migration");
    assert!(first.join("up.pre.sql").exists());
    assert!(dir_named(dir.path(), "_validate").is_none());
}
