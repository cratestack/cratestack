#![cfg(test)]
//! What `cratestack check` asks for in a schema that switches packed on, as a
//! table written by hand: for each kind of operation and of model, whether an
//! answer (`@share` or `@no_share`) is demanded. The expectations are written
//! out, not computed from the shape's text, so a reader that skips what it cannot
//! read cannot pass them. A model's operation that has no packed shape yet (a
//! composite key) is asked all the same: no shape is never silence.

use std::collections::BTreeSet;

use crate::parse_schema_diagnostics;

pub(super) const PG: &str =
    "datasource db {\n  provider = \"postgresql\"\n  url = env(\"DATABASE_URL\")\n}\n\n";
pub(super) const TYPES: &str = "type Badge {\n  label String\n}\ntype Row {\n  id Int\n}\n";

/// `@@internal` for every action but the ones kept.
pub(super) fn internal(actions: &[&str]) -> String {
    ["list", "detail", "create", "update", "delete"]
        .iter()
        .filter(|a| !actions.contains(a))
        .map(|a| format!("  @@internal(\"{a}\")\n"))
        .collect()
}

pub(super) fn asked(source: &str) -> BTreeSet<String> {
    let (_, errors) = parse_schema_diagnostics("s.cstack", source);
    errors
        .iter()
        .map(ToString::to_string)
        .filter(|m| m.contains("must say"))
        .map(|m| {
            let kind = if m.contains("model `") {
                "model"
            } else {
                "procedure"
            };
            let after = m.split(&format!("{kind} `")).nth(1).expect("a name");
            format!("{kind} {}", &after[..after.find('`').unwrap()])
        })
        .collect()
}

pub(super) fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn procedure(returns: &str, extra: &str) -> String {
    format!("{PG}transport rpc packed\n{TYPES}{extra}procedure p(): {returns}\n  @allow(true)\n")
}

#[test]
fn a_procedure_is_asked_for_each_form_of_answer_that_holds_a_list() {
    let holder = "type W {\n  bs Badge[]\n}\n";
    let table: [(&str, String, &[&str]); 12] = [
        ("a scalar", procedure("Int", ""), &[]),
        ("a struct", procedure("Row", ""), &[]),
        (
            "a list of structs",
            procedure("Row[]", ""),
            &["procedure p"],
        ),
        (
            "a list of plain values",
            procedure("String[]", ""),
            &["procedure p"],
        ),
        ("a page", procedure("Page<Row>", ""), &["procedure p"]),
        (
            "a cursor page",
            procedure("CursorPage<Row>", ""),
            &["procedure p"],
        ),
        (
            "a stream",
            procedure("Row[]", "").replace("  @allow(true)\n", "  @stream\n  @allow(true)\n"),
            &["procedure p"],
        ),
        (
            "a struct holding a list of structs",
            procedure("W", holder),
            &["procedure p"],
        ),
        (
            "a struct holding only a list of plain values",
            procedure("T", "type T {\n  tags String[]\n}\n"),
            &[],
        ),
        (
            "a struct whose computed field holds a list",
            procedure(
                "W",
                "type H {\n  bs Badge[]\n}\ntype W {\n  id Int\n  h H @computed\n}\n",
            ),
            &["procedure p"],
        ),
        (
            "a list behind an optional field",
            procedure("W", "type H {\n  bs Badge[]\n}\ntype W {\n  h H?\n}\n"),
            &["procedure p"],
        ),
        (
            "a list behind `@no_share` (`apart`)",
            procedure("W", "type W {\n  bs Badge[] @no_share\n}\n"),
            &["procedure p"],
        ),
    ];
    for (what, source, expected) in table {
        assert_eq!(asked(&source), set(expected), "{what}");
    }
}

#[test]
fn a_subscription_is_asked_only_for_a_list_inside_one_event() {
    let head = format!("transport rpc packed\n{TYPES}");
    let plain = format!("{head}subscription procedure s(): Row\n  @allow(true)\n");
    assert_eq!(asked(&plain), set(&[]));
    let inner = format!(
        "{head}type E {{\n  bs Badge[]\n}}\nsubscription procedure s(): E\n  @allow(true)\n"
    );
    assert_eq!(asked(&inner), set(&["procedure s"]));
}
