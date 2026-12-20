#![cfg(test)]
//! `@no_share` and `@@no_share`: where the parser takes them and where it
//! refuses them, and what the refusal says. An attribute does something or is
//! refused. Here "does something" means one thing: it changes the wire shape
//! (the `apart` node that `cratestack contract shape` prints) and the schema's own digest, and no byte of a body.
//! `@share` and `@@share` stay refused.

use super::parse_schema;

const PG: &str =
    "datasource db {\n  provider = \"postgresql\"\n  url = env(\"DATABASE_URL\")\n}\n\n";

#[track_caller]
fn accepted(source: &str) {
    parse_schema(source).unwrap_or_else(|e| panic!("refused: {e}\n{source}"));
}

#[track_caller]
fn refused(source: &str) -> String {
    match parse_schema(source) {
        Ok(_) => panic!("must be refused:\n{source}"),
        Err(error) => error.to_string(),
    }
}

#[test]
fn it_is_taken_on_a_field_of_a_model_a_type_and_a_mixin() {
    accepted(&format!(
        "{PG}model M {{\n  id Int @id\n  mail String @no_share\n}}\n"
    ));
    accepted(&format!(
        "{PG}model A {{\n  id Int @id\n  bs B[] @relation(fields: [id], references: [aId]) @no_share\n}}\n\
         model B {{\n  id Int @id\n  aId Int\n}}\n"
    ));
    accepted("type T {\n  mail String @no_share\n}\nprocedure p(): T\n");
    accepted(&format!(
        "{PG}mixin Who {{\n  mail String @no_share\n}}\nmodel M {{\n  @use(Who)\n  id Int @id\n}}\n"
    ));
}

#[test]
fn it_is_taken_on_a_procedure_with_or_without_a_list() {
    accepted("type T {\n  a Int\n}\nprocedure p(): T[]\n  @no_share\n");
    accepted("type T {\n  a Int\n}\nprocedure p(): T\n  @no_share\n");
    accepted("type T {\n  a Int\n}\nmutation procedure p(): T[]\n  @no_share\n");
    accepted("transport rpc\ntype T {\n  a Int\n}\nsubscription procedure s(): T\n  @no_share\n");
}

#[test]
fn double_at_is_taken_on_a_model() {
    accepted(&format!(
        "{PG}model M {{\n  id Int @id\n  mail String\n  @@no_share\n}}\n"
    ));
}

/// What a refusal says: where the attribute may stand, and what "does
/// something" means for it.
#[track_caller]
fn says_where_it_may_stand(message: &str) {
    for needle in [
        "a field of a model, a type or a mixin",
        "a procedure",
        "`@@no_share` on a model",
        "shows in the wire shape",
        "the schema's own digest",
        "changes no byte of any body",
    ] {
        assert!(message.contains(needle), "missing `{needle}`: {message}");
    }
}

#[test]
fn it_is_refused_where_no_shape_holds_it_and_the_message_says_where_it_may_stand() {
    for source in [
        // A view has no wire shape; an auth block is not sent.
        format!(
            "{PG}model A {{\n  id Int @id\n}}\nview V from A {{\n  id Int @id @no_share\n  @@sql(\"SELECT 1\")\n}}\n"
        ),
        "auth Ctx {\n  id Int @no_share\n}\n".to_owned(),
        // `@@` on a view; a single `@` is a field attribute.
        format!(
            "{PG}model A {{\n  id Int @id\n}}\nview V from A {{\n  id Int @id\n  @@sql(\"SELECT 1\")\n  @@no_share\n}}\n"
        ),
        // A query block has no shape of its own.
        format!(
            "{PG}type Totals {{\n  total Int\n}}\nquery totals(userId: String): Totals\n  @@sql(\"SELECT 1 AS total WHERE a = $1\")\n  @allow(auth() != null)\n  @no_share\n"
        ),
    ] {
        says_where_it_may_stand(&refused(&source));
    }
}

#[test]
fn double_at_is_refused_on_a_procedure_and_single_at_beside_a_model_name() {
    let procedure = refused("type T {\n  a Int\n}\nprocedure p(): T\n  @@no_share\n");
    says_where_it_may_stand(&procedure);
    let model = refused(&format!("{PG}model M {{\n  id Int @id\n  @no_share\n}}\n"));
    says_where_it_may_stand(&model);
}

#[test]
fn it_takes_no_arguments() {
    let message = refused("type T {\n  a Int @no_share(x)\n}\nprocedure p(): T\n");
    assert!(message.contains("does not take arguments"), "{message}");
}

/// A `@server_only` field is on no wire, so nothing could be `apart` there.
#[test]
fn it_is_refused_on_a_field_that_is_on_no_wire() {
    let message = refused(&format!(
        "{PG}model M {{\n  id Int @id\n  token String @server_only @no_share\n}}\n"
    ));
    assert!(
        message.contains("`M.token`") && message.contains("@server_only"),
        "{message}"
    );
    assert!(message.contains("on no wire"), "{message}");
}

#[test]
fn share_and_double_share_stay_refused_and_say_they_come_with_the_packed_format() {
    for source in [
        format!("{PG}model M {{\n  id Int @id\n  mail String @share\n}}\n"),
        "type T {\n  a Int @share\n}\nprocedure p(): T\n".to_owned(),
        "type T {\n  a Int\n}\nprocedure p(): T[]\n  @share\n".to_owned(),
        format!("{PG}model M {{\n  id Int @id\n  @@share\n}}\n"),
    ] {
        let message = refused(&source);
        assert!(message.contains("packed format"), "{message}");
        assert!(!message.contains("`@share` may stand"), "{message}");
    }
}

/// Neither spelling takes arguments, on a model, a procedure or a field.
#[test]
fn no_spelling_takes_arguments() {
    for source in [
        format!("{PG}model M {{\n  id Int @id\n  @@no_share(x)\n}}\n"),
        "type T {\n  a Int\n}\nprocedure p(): T\n  @no_share(x)\n".to_owned(),
        "transport rpc\ntype T {\n  a Int\n}\nsubscription procedure s(): T\n  @no_share(x)\n"
            .to_owned(),
        format!("{PG}model M {{\n  id Int @id\n  mail String @no_share(x)\n}}\n"),
    ] {
        let message = refused(&source);
        assert!(message.contains("does not take arguments"), "{message}");
    }
}

/// A computed value is sent like any other, so leaving it out of `@no_share`
/// would be a decision made by accident: it stays refused for now (the ADR page
/// lists it among the open points), and `@@no_share` or a procedure's
/// `@no_share` covers it.
#[test]
fn a_computed_field_refuses_it_for_now() {
    let message = refused("type T {\n  a Int\n  b Int @computed @no_share\n}\nprocedure p(): T\n");
    assert!(message.contains("@computed"), "{message}");
}
