#![cfg(test)]
//! With `transport rpc packed`, every operation whose answer holds a list
//! says `@share` or `@no_share` (`@@share` or `@@no_share` on a model), and
//! `check` names all that do not in one run. Without the switch nothing is
//! demanded. No default, no list of exceptions.

use crate::parse_schema_diagnostics;

const PG: &str =
    "datasource db {\n  provider = \"postgresql\"\n  url = env(\"DATABASE_URL\")\n}\n\n";

fn errors(source: &str) -> Vec<String> {
    let (schema, errors) = parse_schema_diagnostics("s.cstack", source);
    assert_eq!(schema.is_none(), !errors.is_empty());
    errors.iter().map(ToString::to_string).collect()
}

#[track_caller]
fn clean(source: &str) {
    let found = errors(source);
    assert!(found.is_empty(), "{found:?}\n{source}");
}

const ROWS: &str = "type Row {\n  id Int\n}\n";

fn packed(body: &str) -> String {
    format!("transport rpc packed\n{ROWS}{body}")
}

#[test]
fn without_the_switch_nothing_is_demanded() {
    for head in ["", "transport rpc\n", "transport rest\n"] {
        clean(&format!(
            "{head}{ROWS}procedure rows(): Row[]\n  @allow(true)\n"
        ));
    }
}

#[test]
fn a_procedure_that_returns_a_list_must_answer_and_the_message_names_it_and_the_line() {
    let found = errors(&packed("procedure rows(): Row[]\n  @allow(true)\n"));
    assert_eq!(found.len(), 1, "{found:?}");
    for needle in [
        "packed is switched on (line 1 of `s.cstack`)",
        "`rows` must say `@share` or `@no_share`: it returns a list",
        "@share     all rows belong to the caller",
        "@no_share  everything else, and when you are not sure",
    ] {
        assert!(
            found[0].contains(needle),
            "missing `{needle}`: {}",
            found[0]
        );
    }
}

#[test]
fn either_answer_satisfies_it_for_every_shape_of_list() {
    for answer in ["@share", "@no_share"] {
        clean(&packed(&format!("procedure a(): Row[]\n  {answer}\n")));
        clean(&packed(&format!("procedure b(): String[]\n  {answer}\n")));
        clean(&packed(&format!("procedure c(): Page<Row>\n  {answer}\n")));
        clean(&packed(&format!(
            "procedure d(): Row[]\n  @stream\n  {answer}\n"
        )));
    }
}

#[test]
fn a_plain_list_and_a_page_and_a_stream_all_demand_an_answer() {
    for ret in ["String[]", "Int[]", "Page<Row>", "CursorPage<Row>"] {
        let found = errors(&packed(&format!("procedure p(): {ret}\n  @allow(true)\n")));
        assert_eq!(found.len(), 1, "{ret}: {found:?}");
    }
    let found = errors(&packed("procedure s(): Row[]\n  @stream\n  @allow(true)\n"));
    assert_eq!(found.len(), 1, "{found:?}");
}

#[test]
fn a_list_of_structs_deep_in_an_answer_demands_one_and_a_list_of_plain_values_does_not() {
    let nested = "type Member {\n  name String\n}\ntype Thread {\n  id Int\n  members Member[]\n}\n\
                  type Wrap {\n  thread Thread\n}\n";
    let found = errors(&packed(&format!(
        "{nested}procedure get(): Wrap\n  @allow(true)\n"
    )));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("the answer of procedure `get` holds a list at `thread.members`"),
        "{}",
        found[0]
    );
    // Only a list of plain values inside: no bits for equal values, no demand.
    clean(&packed(
        "type Tagged {\n  id Int\n  tags String[]\n}\nprocedure get(): Tagged\n  @allow(true)\n",
    ));
    // No list at all.
    clean(&packed("procedure one(): Row\n  @allow(true)\n"));
}

#[test]
fn a_cycle_through_a_list_terminates_and_demands_once() {
    let found = errors(&packed(
        "type Node {\n  id Int\n  children Node[]\n}\nprocedure tree(): Node\n  @allow(true)\n",
    ));
    assert_eq!(found.len(), 1, "{found:?}");
}

#[test]
fn every_missing_answer_is_named_in_one_run() {
    let source = format!(
        "{PG}transport rpc packed\n{ROWS}\
         model Post {{\n  id Int @id\n  comments Comment[] @relation(fields: [id], references: [postId])\n}}\n\
         model Comment {{\n  id Int @id\n  postId Int\n}}\n\
         procedure a(): Row[]\n  @allow(true)\n\nprocedure b(): Page<Row>\n  @allow(true)\n"
    );
    let found = errors(&source);
    let joined = found.join("\n");
    for name in ["`a`", "`b`", "model `Post`", "model `Comment`"] {
        assert!(joined.contains(name), "{name} missing: {joined}");
    }
    assert!(found.len() >= 4, "{found:?}");
}

#[test]
fn a_model_answers_lists_through_list_and_through_a_to_many_relation_and_says_so() {
    let source = format!(
        "{PG}transport rpc packed\n\
         model Post {{\n  id Int @id\n  comments Comment[] @relation(fields: [id], references: [postId])\n}}\n\
         model Comment {{\n  id Int @id\n  postId Int\n}}\n"
    );
    let found = errors(&source).join("\n");
    assert!(
        found.contains("model `Post` answers lists (`list`; `get` at `comments`). It must say `@@share` or `@@no_share`"),
        "{found}"
    );
    for answer in ["@@share", "@@no_share"] {
        let fixed = source
            .replace("model Comment {", &format!("model Comment {{\n  {answer}"))
            .replace(
                "model Post {\n  id Int @id\n",
                &format!("model Post {{\n  id Int @id\n  {answer}\n"),
            );
        clean(&fixed);
    }
}

#[test]
fn a_subscription_demands_an_answer_only_for_a_list_inside_one_event() {
    let ok = "transport rpc packed\n".to_owned()
        + "type Tick {\n  n Int\n}\nsubscription procedure ticks(): Tick\n  @allow(true)\n";
    clean(&ok);
    let bad = "transport rpc packed\ntype Item {\n  n Int\n}\ntype Tick {\n  items Item[]\n}\n\
               subscription procedure ticks(): Tick\n  @allow(true)\n";
    let found = errors(bad);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("the events of subscription procedure `ticks` hold a list at `items`"),
        "{}",
        found[0]
    );
}

#[test]
fn a_batch_and_the_arguments_of_an_operation_need_nothing() {
    // The inputs come from one person: a list argument demands nothing.
    clean(&packed("procedure put(rows: Row[]): Row\n  @allow(true)\n"));
}

#[test]
fn both_answers_on_one_operation_and_a_share_that_has_no_effect_are_errors() {
    let found = errors(&packed("procedure p(): Row[]\n  @share\n  @no_share\n"));
    assert!(
        found
            .iter()
            .any(|m| m.contains("`p` says both `@share` and `@no_share`. Keep one")),
        "{found:?}"
    );
    let found = errors(&packed("procedure me(): Row\n  @share\n"));
    assert!(
        found
            .iter()
            .any(|m| m.contains("`me` returns no list, so `@share` has no effect. Remove it")),
        "{found:?}"
    );
    // `@no_share` is the safe side: allowed where no list stands.
    clean(&packed("procedure me(): Row\n  @no_share\n"));
}

#[test]
fn a_model_with_both_or_a_useless_share_is_an_error_too() {
    let both = format!(
        "{PG}transport rpc packed\nmodel M {{\n  id Int @id\n  @@share\n  @@no_share\n}}\n"
    );
    assert!(
        errors(&both)
            .iter()
            .any(|m| m.contains("model `M` says both `@@share` and `@@no_share`"))
    );
}
