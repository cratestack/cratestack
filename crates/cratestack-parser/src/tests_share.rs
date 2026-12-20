#![cfg(test)]
//! `@share` and `@@share`, the counterpart of `@no_share`: accepted with or
//! without the packed switch (`transport rpc packed`), no effect on any request
//! until packed is served, and, like any attribute, part of the schema's own
//! digest. `@share` stands on a procedure, `@@share` on a model; not on a field
//! (only `@no_share` is for fields: sharing is the default there).

use super::parse_schema;

// The other tests of the share family, declared here so that `lib.rs` stays at
// the file-length ceiling.
#[path = "tests_no_share.rs"]
mod no_share;
#[path = "tests_packed_switch.rs"]
mod packed_switch;
#[path = "tests_share_demand.rs"]
mod share_demand;
#[path = "tests_share_demand_models.rs"]
mod share_demand_models;
#[path = "tests_share_demand_shape.rs"]
mod share_demand_shape;
#[path = "tests_share_demand_table.rs"]
mod share_demand_table;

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
fn share_is_taken_on_a_procedure_with_or_without_a_list_and_without_the_switch() {
    for head in [
        "",
        "transport rpc\n",
        "transport rpc packed\n",
        "transport rest packed\n",
    ] {
        accepted(&format!(
            "{head}type T {{\n  a Int\n}}\nprocedure p(): T[]\n  @share\n"
        ));
        accepted(&format!(
            "{head}type T {{\n  a Int\n}}\nmutation procedure p(): T[]\n  @share\n"
        ));
    }
    accepted("transport rpc\ntype T {\n  a Int\n}\nsubscription procedure s(): T\n  @share\n");
    // Without the switch, `@share` is accepted even where no list stands.
    accepted("transport rpc\ntype T {\n  a Int\n}\nprocedure p(): T\n  @share\n");
}

#[test]
fn double_share_is_taken_on_a_model() {
    accepted(&format!(
        "{PG}model M {{\n  id Int @id\n  mail String\n  @@share\n}}\n"
    ));
    accepted(&format!(
        "transport rpc packed\n{PG}model M {{\n  id Int @id\n  @@share\n}}\n"
    ));
}

#[test]
fn it_takes_no_arguments_anywhere() {
    for source in [
        format!("{PG}model M {{\n  id Int @id\n  @@share(x)\n}}\n"),
        "type T {\n  a Int\n}\nprocedure p(): T\n  @share(x)\n".to_owned(),
        "transport rpc\ntype T {\n  a Int\n}\nsubscription procedure s(): T\n  @share(x)\n"
            .to_owned(),
    ] {
        assert!(refused(&source).contains("does not take arguments"));
    }
}

#[track_caller]
fn says_where_it_may_stand(message: &str) {
    for needle in [
        "`@share` may stand on a procedure",
        "`@@share` on a model",
        "no effect on any request until packed is served",
        "the schema's own digest",
    ] {
        assert!(message.contains(needle), "missing `{needle}`: {message}");
    }
}

#[test]
fn it_is_refused_on_a_field_a_view_an_auth_block_a_query_and_a_type_and_says_where_it_may_stand() {
    for source in [
        format!("{PG}model M {{\n  id Int @id\n  mail String @share\n}}\n"),
        "type T {\n  a Int @share\n}\nprocedure p(): T\n".to_owned(),
        "auth Ctx {\n  id Int @share\n}\n".to_owned(),
        format!(
            "{PG}model A {{\n  id Int @id\n}}\nview V from A {{\n  id Int @id\n  @@sql(\"SELECT 1\")\n  @@share\n}}\n"
        ),
        format!(
            "{PG}type Totals {{\n  total Int\n}}\nquery totals(userId: String): Totals\n  @@sql(\"SELECT 1 AS total WHERE a = $1\")\n  @allow(auth() != null)\n  @share\n"
        ),
        "type T {\n  a Int\n}\nprocedure p(): T\n  @@share\n".to_owned(),
        format!("{PG}model M {{\n  id Int @id\n  @share\n}}\n"),
    ] {
        says_where_it_may_stand(&refused(&source));
    }
}
