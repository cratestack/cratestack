//! cratestack#1452: with `postgres_min_version >= 18`, a `NOT NULL` or `CHECK`
//! added to an existing table is written `NOT VALID` and validated by a second
//! migration, instead of scaffolding `up.pre.sql`. Below 18, or unset, the
//! output is the scaffold it always was.

use super::super::{emit, emit_for};
use super::{schema, with_models};
use crate::diff::diff;
use crate::emit::EmittedMigration;

const BEFORE: &str = "model Member {\n  id Int @id\n  note String?\n  amount Int\n}\n";
const AFTER: &str = "model Member {\n  id Int @id\n  note String\n  \
                     amount Int @range(min: 0, max: 100) @db_enforce\n}\n";

fn ops() -> Vec<crate::ir::Op> {
    diff(&schema(&with_models(BEFORE)), &schema(&with_models(AFTER))).expect("diff")
}

fn at(version: Option<u32>) -> EmittedMigration {
    emit_for(&ops(), version)
}

#[test]
fn eighteen_adds_not_null_and_check_not_valid_and_validates_in_a_second_migration() {
    let migration = at(Some(18));
    assert!(
        migration.up.contains(
            "ALTER TABLE members ADD CONSTRAINT members_note_not_null NOT NULL note NOT VALID;"
        ),
        "{}",
        migration.up
    );
    assert!(
        migration.up.contains(
            "ALTER TABLE members ADD CONSTRAINT members_amount_range_check \
             CHECK (amount >= 0 AND amount <= 100) NOT VALID;"
        ),
        "{}",
        migration.up
    );
    assert!(!migration.up.contains("SET NOT NULL"), "{}", migration.up);
    assert!(!migration.up.contains("VALIDATE"), "{}", migration.up);
    // Nothing is left that needs preparing first, so the first migration is
    // not blocking and has no scaffold.
    assert!(!migration.has_blocking);
    assert!(migration.up_pre.is_none());
    assert!(!migration.up.contains("WARNING"), "{}", migration.up);

    let validate = migration.validate.expect("a validate migration");
    assert!(
        validate
            .up
            .contains("ALTER TABLE members VALIDATE CONSTRAINT members_note_not_null;")
    );
    assert!(
        validate
            .up
            .contains("ALTER TABLE members VALIDATE CONSTRAINT members_amount_range_check;")
    );
    // The backfill moves to the migration that needs it, comment-only so an
    // untouched scaffold is treated as absent.
    assert!(
        validate.up_pre.contains("members.note"),
        "{}",
        validate.up_pre
    );
    assert!(
        validate.up_pre.contains("UPDATE members SET note"),
        "{}",
        validate.up_pre
    );
    assert!(
        validate
            .up_pre
            .lines()
            .all(|l| l.trim().is_empty() || l.trim().starts_with("--"))
    );
    assert!(validate.down.lines().all(|l| l.trim().starts_with("--")));
}

#[test]
fn eighteen_keeps_the_first_down_a_plain_reversal() {
    let migration = at(Some(18));
    assert!(
        migration.down.contains("ALTER COLUMN note DROP NOT NULL"),
        "{}",
        migration.down
    );
    assert!(
        migration
            .down
            .contains("DROP CONSTRAINT members_amount_range_check"),
        "{}",
        migration.down
    );
}

#[test]
fn below_eighteen_and_unset_are_byte_for_byte_the_plain_emit() {
    let plain = emit(&ops());
    for version in [None, Some(16), Some(17)] {
        assert_eq!(at(version), plain, "postgres_min_version = {version:?}");
    }
    assert!(plain.validate.is_none());
    assert!(plain.up_pre.is_some());
    assert!(
        plain
            .up
            .contains("ALTER TABLE members ALTER COLUMN note SET NOT NULL;")
    );
    assert!(!plain.up.contains("NOT VALID"));
}

#[test]
fn a_new_required_column_still_scaffolds_up_pre_at_eighteen() {
    let next = "model Member {\n  id Int @id\n  note String?\n  amount Int\n  tier Int\n}\n";
    let ops = diff(&schema(&with_models(BEFORE)), &schema(&with_models(next))).expect("diff");
    let migration = emit_for(&ops, Some(18));
    assert!(migration.has_blocking && migration.up_pre.is_some());
    assert!(
        migration.validate.is_none(),
        "an ADD COLUMN has no NOT VALID form"
    );
}

#[test]
fn a_table_created_in_the_migration_gets_its_check_valid() {
    let next = with_models(AFTER);
    let ops = diff(&schema(&with_models("")), &schema(&next)).expect("diff");
    let migration = emit_for(&ops, Some(18));
    assert!(!migration.up.contains("NOT VALID"), "{}", migration.up);
    assert!(migration.validate.is_none());
}
