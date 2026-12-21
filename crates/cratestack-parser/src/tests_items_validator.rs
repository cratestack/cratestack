#![cfg(test)]
//! `@items(max: n)`: the most items a list field may hold. The parser side:
//! where it is accepted, and each way it is refused with a message that says
//! what is valid. The runtime side is in `cratestack-macros` and the
//! `cratestack-api` transport tests.

use super::parse_schema;

const PG: &str =
    "datasource db {\n  provider = \"postgresql\"\n  url = env(\"DATABASE_URL\")\n}\n\n";

fn type_with(field: &str) -> String {
    format!("type T {{\n  f {field}\n}}\nprocedure p(args: T): T\n")
}

#[track_caller]
fn refused_type(field: &str) -> String {
    match parse_schema(&type_with(field)) {
        Ok(_) => panic!("`{field}` must be refused"),
        Err(error) => error.to_string(),
    }
}

#[test]
fn items_is_accepted_on_a_list_of_a_scalar_or_a_type() {
    for field in [
        "String[] @items(max: 3)",
        "Int[] @items(max: 1)",
        "Tag[] @items(max: 200)",
        "String[] @items( max : 4294967295 )",
    ] {
        let source = format!("type Tag {{\n  n Int\n}}\n{}", type_with(field));
        parse_schema(&source).unwrap_or_else(|e| panic!("`{field}` refused: {e}"));
    }
}

#[test]
fn items_is_accepted_on_a_model_list_and_a_mixin_list() {
    parse_schema(&format!(
        "{PG}model M {{\n  id Int @id\n  tags String[] @items(max: 5)\n}}\n"
    ))
    .expect("model list column");
    parse_schema(&format!(
        "{PG}mixin Tagged {{\n  tags String[] @items(max: 5)\n}}\nmodel M {{\n  @use(Tagged)\n  id Int @id\n}}\n"
    ))
    .expect("mixin list column");
}

#[test]
fn min_is_refused_and_the_message_says_only_max_is_valid() {
    for field in [
        "String[] @items(min: 1)",
        "String[] @items(min: 1, max: 3)",
        "String[] @items(max: 3, min: 1)",
    ] {
        let message = refused_type(field);
        assert!(
            message.contains("@items takes only `max`") && message.contains("@items(max: 200)"),
            "`{field}`: {message}"
        );
    }
}

#[test]
fn a_bad_bound_is_refused_with_its_own_message() {
    for (field, needle) in [
        ("String[] @items(max: 0)", "at least 1"),
        ("String[] @items(max: -1)", "at least 1"),
        ("String[] @items(max: 99999999999)", "does not fit"),
        ("String[] @items(max: 2.5)", "whole number"),
        ("String[] @items(max: x)", "whole number"),
        ("String[] @items(max: 1, max: 2)", "more than once"),
        ("String[] @items()", "requires `max`"),
        ("String[] @items(other: 1)", "takes only `max`"),
    ] {
        let message = refused_type(field);
        assert!(message.contains(needle), "`{field}`: {message}");
    }
}

#[test]
fn items_without_arguments_or_twice_is_refused() {
    assert!(refused_type("String[] @items").contains("@items requires"));
    let message = refused_type("String[] @items(max: 1) @items(max: 2)");
    assert!(
        message.contains("@items") && message.contains("more than once"),
        "{message}"
    );
}

#[test]
fn items_on_a_field_that_is_not_a_list_is_refused() {
    for field in [
        "String @items(max: 3)",
        "Tag @items(max: 3)",
        "String? @items(max: 3)",
    ] {
        let source = format!("type Tag {{\n  n Int\n}}\n{}", type_with(field));
        let message = parse_schema(&source).expect_err(field).to_string();
        assert!(
            message.contains("@items on `T.f` is only valid on a list field"),
            "`{field}`: {message}"
        );
    }
    let model = parse_schema(&format!(
        "{PG}model M {{\n  id Int @id\n  name String @items(max: 3)\n}}\n"
    ))
    .expect_err("scalar model field")
    .to_string();
    assert!(model.contains("only valid on a list field"), "{model}");
}

#[test]
fn items_on_a_to_many_relation_is_refused() {
    let source = format!(
        "{PG}model A {{\n  id Int @id\n  bs B[] @relation(fields: [id], references: [aId]) @items(max: 3)\n}}\nmodel B {{\n  id Int @id\n  aId Int\n}}\n"
    );
    let message = parse_schema(&source).expect_err("relation").to_string();
    assert!(
        message.contains("@items on `A.bs`") && message.contains("to-many relation"),
        "{message}"
    );
}

/// The issue asked for `@length` on a list. The attribute is `@items`, so
/// the refusal of `@length` says so, for a list of types, of scalars, on a
/// `type` and on a model.
#[test]
fn length_on_a_list_names_items() {
    for field in ["Line[] @length(max: 200)", "String[] @length(max: 3)"] {
        let source = format!("type Line {{\n  n Int\n}}\n{}", type_with(field));
        let message = parse_schema(&source).expect_err(field).to_string();
        assert!(message.contains("@items(max: n)"), "`{field}`: {message}");
    }
    let model = parse_schema(&format!(
        "{PG}model M {{\n  id Int @id\n  tags String[] @length(max: 3)\n}}\n"
    ))
    .expect_err("@length on a model list")
    .to_string();
    assert!(model.contains("@items(max: n)"), "{model}");
}

#[test]
fn items_on_a_type_no_client_reaches_is_refused() {
    let message = parse_schema("type T {\n  f String[] @items(max: 3)\n}\nprocedure p(): T\n")
        .expect_err("return-only type")
        .to_string();
    assert!(message.contains("no client input reaches `T`"), "{message}");
}

#[test]
fn items_is_application_only_so_db_enforce_alone_is_refused() {
    let message = parse_schema(&format!(
        "{PG}model M {{\n  id Int @id\n  tags String[] @items(max: 3) @db_enforce\n}}\n"
    ))
    .expect_err("no SQL form")
    .to_string();
    assert!(
        message.contains("the validator on it, `@items`, has no SQL form"),
        "{message}"
    );
}

/// A subscription procedure's arguments are decoded from a client and validated
/// (`transport/subscription_module/procedure_feed.rs`), so a `type` that only a
/// subscription takes is reached: `@length` and `@items` on it are accepted.
#[test]
fn a_type_only_a_subscription_takes_is_reached_by_a_client() {
    for field in [
        "names String[] @items(max: 2)",
        "name String @length(min: 1)",
    ] {
        let source = format!(
            "type Filter {{\n  {field}\n}}\ntype Tick {{\n  n Int\n}}\n\
             subscription procedure ticks(args: Filter): Tick\n  @allow(true)\n"
        );
        parse_schema(&source).unwrap_or_else(|e| panic!("`{field}` refused: {e}"));
    }
}

/// `@items` is refused on a to-many relation, so a `@length` there must not
/// point at it: the message says the rows are not part of the input.
#[test]
fn length_on_a_to_many_relation_does_not_suggest_items() {
    let source = format!(
        "{PG}model A {{\n  id Int @id\n  bs B[] @relation(fields: [id], references: [aId]) @length(max: 3)\n}}\nmodel B {{\n  id Int @id\n  aId Int\n}}\n"
    );
    let message = parse_schema(&source).expect_err("relation").to_string();
    assert!(
        message.contains("@length on `A.bs`") && message.contains("to-many relation"),
        "{message}"
    );
    assert!(!message.contains("@items"), "{message}");
}
