#![cfg(test)]
//! The packed answer is asked by the wire shape: an operation must answer when
//! the shape of its answer holds a list, wherever the list stands (a computed
//! field, a type behind an optional field, a relation behind a relation, a
//! subscription's event), and `@share` is refused when the shape holds none.
//! The shape is the one source of truth: there is no second idea of where lists
//! are.

use crate::parse_schema_diagnostics;

const PG: &str =
    "datasource db {\n  provider = \"postgresql\"\n  url = env(\"DATABASE_URL\")\n}\n\n";

fn errors(source: &str) -> Vec<String> {
    let (_, errors) = parse_schema_diagnostics("s.cstack", source);
    errors.iter().map(ToString::to_string).collect()
}

#[track_caller]
fn clean(source: &str) {
    let found = errors(source);
    assert!(found.is_empty(), "{found:?}\n{source}");
}

#[track_caller]
fn names(source: &str, what: &str) -> Vec<String> {
    let found = errors(source);
    assert!(
        found.iter().any(|m| m.contains(what)),
        "`{what}` missing: {found:?}"
    );
    found
}

const BADGE: &str = "type Badge {\n  label String\n}\n";

/// A list inside a model's own `@computed` field is asked for, even where `list` is internal.
#[test]
fn a_computed_list_in_a_model_is_asked_for_even_when_list_is_internal() {
    let source = format!(
        "{PG}transport rpc packed\n{BADGE}type H {{\n  bs Badge[]\n}}\n\
         model M {{\n  id Int @id\n  h H @computed\n  @@internal(\"list\")\n}}\n"
    );
    let found = names(&source, "model `M` answers lists");
    assert!(found.iter().any(|m| m.contains("at `h.bs`")), "{found:?}");
    // And the answer is accepted, not refused as "answers no list".
    for answer in ["@@share", "@@no_share"] {
        clean(&source.replace(
            "  @@internal(\"list\")",
            &format!("  @@internal(\"list\")\n  {answer}"),
        ));
    }
}

#[test]
fn a_computed_list_behind_a_to_one_model_is_asked_for_on_get() {
    let source = format!(
        "{PG}transport rpc packed\n{BADGE}type H {{\n  bs Badge[]\n}}\n\
         model Owner {{\n  id Int @id\n  h H @computed\n  @@internal(\"list\")\n  @@share\n}}\n\
         model M {{\n  id Int @id\n  ownerId Int\n  owner Owner @relation(fields: [ownerId], references: [id])\n  @@internal(\"list\")\n}}\n"
    );
    names(&source, "model `M` answers lists");
}

#[test]
fn lists_a_shape_holds_are_found_in_every_place_they_can_stand() {
    let cases = [
        // a list of models inside a type
        (
            "type W {\n  ms Badge[]\n}\nprocedure p(): W\n  @allow(true)\n",
            "holds a list at `ms`",
        ),
        // behind an optional field
        (
            "type In {\n  bs Badge[]\n}\ntype W {\n  inner In?\n}\nprocedure p(): W\n  @allow(true)\n",
            "holds a list at `inner.bs`",
        ),
        // a computed list in a type
        (
            "type H {\n  bs Badge[]\n}\ntype W {\n  id Int\n  h H @computed\n}\nprocedure p(): W\n  @allow(true)\n",
            "holds a list at `h.bs`",
        ),
    ];
    for (body, what) in cases {
        let source = format!("transport rpc packed\n{BADGE}{body}");
        let found = names(&source, what);
        assert_eq!(found.len(), 1, "{found:?}");
    }
}

#[test]
fn a_relation_behind_a_relation_and_a_models_subscribe_are_asked_for() {
    let relations = "model Comment {\n  id Int @id\n  postId Int\n}\n\
        model Post {\n  id Int @id\n  comments Comment[] @relation(fields: [id], references: [postId])\n  @@internal(\"list\")\n  @@internal(\"create\")\n  @@internal(\"update\")\n  @@internal(\"delete\")\n}\n\
        model Reply {\n  id Int @id\n  postId Int\n  post Post @relation(fields: [postId], references: [id])\n  @@internal(\"list\")\n  @@internal(\"create\")\n  @@internal(\"update\")\n  @@internal(\"delete\")\n}\n";
    let source = format!("{PG}transport rpc packed\n{relations}");
    // `Reply.get` includes `post`, whose `comments` is a to-many relation.
    let found = names(
        &source,
        "model `Reply` answers lists (`get` at `post.comments`)",
    );
    assert!(
        found
            .iter()
            .any(|m| m.contains("model `Post` answers lists (`get` at `comments`)")),
        "{found:?}"
    );
    // Only `subscribe` is left: it holds the list on its own.
    let only_subscribe = source.replace("  @@internal(\"update\")\n  @@internal(\"delete\")\n}\nmodel Reply", "  @@internal(\"update\")\n  @@internal(\"delete\")\n  @@internal(\"detail\")\n  @@subscribe\n  @@emit(created)\n}\nmodel Reply");
    names(
        &only_subscribe,
        "model `Post` answers lists (`subscribe` at `data.comments`)",
    );
}

#[test]
fn a_useless_double_share_is_refused_and_an_answer_on_a_model_with_a_list_is_not() {
    let source = format!(
        "{PG}transport rpc packed\nmodel M {{\n  id Int @id\n  @@internal(\"list\")\n  @@share\n}}\n"
    );
    names(
        &source,
        "model `M` answers no list, so `@@share` has no effect. Remove it",
    );
}

/// Both answers on one operation are refused with or without the switch.
#[test]
fn share_and_no_share_together_are_refused_always() {
    for head in ["", "transport rpc\n", "transport rpc packed\n"] {
        let found = errors(&format!(
            "{head}type T {{\n  a Int\n}}\nprocedure p(): T[]\n  @share\n  @no_share\n"
        ));
        assert!(
            found
                .iter()
                .any(|m| m.contains("`p` says both `@share` and `@no_share`")),
            "{head}: {found:?}"
        );
        let model = errors(&format!(
            "{head}{PG}model M {{\n  id Int @id\n  @@share\n  @@no_share\n}}\n"
        ));
        assert!(
            model.iter().any(|m| m.contains("model `M` says both")),
            "{head}: {model:?}"
        );
    }
}

#[test]
fn the_message_names_the_file_beside_the_line() {
    let found =
        errors("transport rpc packed\ntype T {\n  a Int\n}\nprocedure p(): T[]\n  @allow(true)\n");
    assert!(
        found[0].contains("packed is switched on (line 1 of `s.cstack`)"),
        "{}",
        found[0]
    );
}
