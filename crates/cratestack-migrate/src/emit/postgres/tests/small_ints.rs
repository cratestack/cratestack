//! cratestack#1448: `Int @db.SmallInt` is a `SMALLINT` column and
//! `Int @db.Integer` an `INTEGER` one; a plain `Int` stays `BIGINT`.

use super::super::emit;
use super::{schema, with_models};
use crate::diff::diff;

fn up(models: &str) -> String {
    emit(&diff(&schema(&with_models("")), &schema(&with_models(models))).expect("diff")).up
}

#[test]
fn create_table_emits_the_narrow_column_types() {
    let up = up(
        "model Reading {\n  id Int @id\n  kind Int @db.SmallInt\n  seq Int @db.Integer\n  \
                  note Int? @db.SmallInt\n  big Int\n  capped Int @db.SmallInt @default(7)\n}\n",
    );
    for clause in [
        "kind SMALLINT NOT NULL",
        "seq INTEGER NOT NULL",
        "note SMALLINT",
        "big BIGINT NOT NULL",
        "capped SMALLINT NOT NULL DEFAULT 7",
    ] {
        assert!(up.contains(clause), "missing `{clause}` in:\n{up}");
    }
    assert!(!up.contains("note SMALLINT NOT NULL"), "{up}");
}

#[test]
fn narrowing_a_column_alters_its_type_and_an_unchanged_one_has_no_drift() {
    let wide = schema(&with_models("model R {\n  id Int @id\n  n Int\n}\n"));
    let narrow = schema(&with_models(
        "model R {\n  id Int @id\n  n Int @db.Integer\n}\n",
    ));
    let migration = emit(&diff(&wide, &narrow).expect("diff"));
    assert!(migration.up.contains("TYPE INTEGER"), "{}", migration.up);
    assert!(
        migration.down.contains("destructive"),
        "narrowing can lose values, so it is forward-only: {}",
        migration.down
    );
    let ops = diff(&narrow, &narrow).expect("diff");
    assert!(emit(&ops).up.trim().is_empty() || emit(&ops).up.contains("-- no changes"));
}

#[test]
fn a_live_smallint_is_not_drift_from_an_ordinal_enum() {
    let ordinal = schema(&with_models(
        "enum Kind {\n  A = 1\n  B = 2\n}\nmodel R {\n  id Int @id\n  k Kind\n}\n",
    ));
    let live = schema(&with_models(
        "model R {\n  id Int @id\n  k Int @db.SmallInt\n}\n",
    ));
    let ops = diff(&live, &ordinal).expect("diff");
    assert!(
        ops.iter()
            .all(|op| !matches!(op, crate::ir::Op::AlterColumnType(_))),
        "{ops:?}"
    );
}
