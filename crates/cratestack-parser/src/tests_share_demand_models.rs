#![cfg(test)]
//! The models and views of the table of what `check` asks for
//! (`tests_share_demand_table.rs`): the same hand-written expectations, one row
//! for each kind of model and each operation that can hold a list.

use super::share_demand_table::{PG, TYPES, asked, internal, set};
use crate::parse_schema_diagnostics;

fn model(body: &str, kept: &[&str]) -> String {
    format!(
        "{PG}transport rpc packed\n{TYPES}model M {{\n  id Int @id\n{body}{}}}\n",
        internal(kept)
    )
}

const COMPUTED: &str = "  h H @computed\n";
const H: &str = "type H {\n  bs Badge[]\n}\n";
const RELATION: &str = "  comments Comment[] @relation(fields: [id], references: [mId])\n";
const COMMENT: &str = "model Comment {\n  id Int @id\n  mId Int\n  @@internal(\"list\")\n  @@internal(\"detail\")\n  @@internal(\"create\")\n  @@internal(\"update\")\n  @@internal(\"delete\")\n}\n";

#[test]
fn a_model_is_asked_for_each_operation_whose_answer_holds_a_list() {
    let with_h = |kept: &[&str]| format!("{}{}", H, model(COMPUTED, kept));
    let table: Vec<(&str, String, Vec<&str>)> = vec![
        ("a simple key: list", model("", &["list"]), vec!["model M"]),
        (
            "a simple key with every operation but list",
            model("", &["detail", "create", "update", "delete"]),
            vec![],
        ),
        (
            "to-many relation: get",
            format!("{COMMENT}{}", model(RELATION, &["detail"])),
            vec!["model M"],
        ),
        (
            "to-many relation: create, update and delete do not count",
            format!(
                "{COMMENT}{}",
                model(RELATION, &["create", "update", "delete"])
            ),
            vec![],
        ),
        ("a computed list: get", with_h(&["detail"]), vec!["model M"]),
        (
            "a computed list: only create is open",
            with_h(&["create"]),
            vec!["model M"],
        ),
        (
            "a computed list: only update is open",
            with_h(&["update"]),
            vec!["model M"],
        ),
        (
            "a computed list: only delete is open",
            with_h(&["delete"]),
            vec!["model M"],
        ),
    ];
    for (what, source, expected) in table {
        assert_eq!(asked(&source), set(&expected), "{what}\n{source}");
    }
}

#[test]
fn a_models_subscribe_is_asked_when_a_to_many_relation_can_be_included() {
    let source = format!(
        "{COMMENT}{}",
        model(RELATION, &[]).replace(
            "  @@internal(\"list\")",
            "  @@subscribe\n  @@emit(created)\n  @@internal(\"list\")"
        )
    );
    assert_eq!(asked(&source), set(&["model M"]), "{source}");
}

/// A composite key has no packed shape yet. It is asked all the same, and the
/// message says why; where nothing can be told, it is asked.
#[test]
fn a_model_with_a_composite_key_is_asked_and_the_message_says_it_has_no_shape_yet() {
    let pair = |kept: &[&str]| {
        format!(
            "{PG}transport rpc packed\nmodel Pair {{\n  a Int\n  b Int\n  @@id([a, b])\n{}}}\n",
            internal(kept)
        )
    };
    for kept in [vec!["list"], vec!["detail"], vec!["create"], vec!["delete"]] {
        assert_eq!(asked(&pair(&kept)), set(&["model Pair"]), "{kept:?}");
    }
    // Nothing exposed at all (every action is internal): there is nothing to answer.
    assert_eq!(asked(&pair(&[])), set(&[]));
    let (_, errors) = parse_schema_diagnostics("s.cstack", &pair(&["list"]));
    let message = errors[0].to_string();
    for needle in [
        "no packed shape yet",
        "other encodings only",
        "must say `@@share` or `@@no_share`",
    ] {
        assert!(message.contains(needle), "missing `{needle}`: {message}");
    }
    // Answered, it is accepted.
    let answered = pair(&["list"]).replace("@@id([a, b])\n", "@@id([a, b])\n  @@no_share\n");
    assert_eq!(asked(&answered), set(&[]));
}

#[test]
fn a_view_is_no_operation_and_is_not_asked() {
    let source = format!(
        "{PG}transport rpc packed\nmodel A {{\n  id Int @id\n  @@no_share\n}}\nview V from A {{\n  id Int @id\n  @@sql(\"SELECT 1\")\n}}\n"
    );
    assert_eq!(asked(&source), set(&[]));
}
