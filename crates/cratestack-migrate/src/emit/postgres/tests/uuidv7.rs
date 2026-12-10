//! cratestack#1452: `@default(uuidv7())` renders `DEFAULT uuidv7()`
//! (PostgreSQL 18), and `uuid()` keeps `gen_random_uuid()` beside it.

use super::super::emit;
use super::schema;
use crate::diff::diff;

fn up(setting: &str) -> String {
    let source = format!(
        "datasource db {{\n  provider = \"postgresql\"\n  url = env(\"DATABASE_URL\")\n  \
         {setting}\n}}\n\nmodel Event {{\n  id Uuid @id @default(uuidv7())\n  \
         ref String @default(uuid())\n  tag String @default(\"x\")\n}}\n"
    );
    let empty = schema("");
    emit(&diff(&empty, &schema(&source)).expect("diff should succeed")).up
}

#[test]
fn uuidv7_renders_as_the_postgres_eighteen_function() {
    let up = up("postgres_min_version = 18");
    assert!(up.contains("id UUID NOT NULL DEFAULT uuidv7()"), "{up}");
    assert!(
        up.contains("ref TEXT NOT NULL DEFAULT gen_random_uuid()"),
        "uuid() is unchanged: {up}"
    );
}

#[test]
fn without_the_setting_the_schema_is_refused_before_it_reaches_the_emitter() {
    let source = "datasource db {\n  provider = \"postgresql\"\n  url = env(\"DATABASE_URL\")\n}\n\
                  \nmodel Event {\n  id Uuid @id @default(uuidv7())\n}\n";
    let error = cratestack_parser::parse_schema(source)
        .expect_err("needs postgres_min_version")
        .to_string();
    assert!(
        error.contains("Event.id") && error.contains("postgres_min_version"),
        "{error}"
    );
}
