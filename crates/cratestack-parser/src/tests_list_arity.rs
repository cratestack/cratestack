#![cfg(test)]
//! List-valued model fields (#229 refused them, #1448 stores the scalar
//! ones as Postgres array columns). `parse_schema` runs the exact
//! `validate::validate_schema` path `cratestack-cli check` calls into.

use super::parse_schema;

fn schema(provider: &str, field_ty: &str) -> String {
    format!(
        r#"
datasource db {{
  provider = "{provider}"
  url = env("DATABASE_URL")
}}

enum MyEnum {{
  first
  second
}}

model Tagged {{
  id Int @id
  tags {field_ty}
}}
"#
    )
}

fn refusal(provider: &str, field_ty: &str) -> String {
    parse_schema(&schema(provider, field_ty))
        .expect_err("should be refused")
        .to_string()
}

#[test]
fn accepts_every_array_element_scalar_on_postgres() {
    for ty in [
        "String[]",
        "Cuid[]",
        "Int[]",
        "BigInt[]",
        "Float[]",
        "Boolean[]",
        "Uuid[]",
        "DateTime[]",
    ] {
        parse_schema(&schema("postgresql", ty))
            .unwrap_or_else(|error| panic!("`{ty}` should be accepted: {error}"));
    }
}

#[test]
fn refuses_enum_arrays_naming_model_field_and_type() {
    let message = refusal("postgresql", "MyEnum[]");
    for needle in ["Tagged", "tags", "MyEnum[]", "enum arrays"] {
        assert!(message.contains(needle), "missing `{needle}`: {message}");
    }
}

#[test]
fn refuses_array_of_types_without_an_array_bind() {
    for ty in ["Decimal[]", "Bytes[]", "Json[]"] {
        let message = refusal("postgresql", ty);
        assert!(message.contains(ty), "{message}");
        assert!(
            message.contains("Tagged") && message.contains("tags"),
            "{message}"
        );
    }
}

#[test]
fn refuses_arrays_on_a_sqlite_datasource() {
    let message = refusal("sqlite", "String[]");
    assert!(
        message.contains("sqlite") && message.contains("Tagged"),
        "{message}"
    );
    assert!(message.contains("no array type"), "{message}");
}

/// Negative control, proving the fix is scoped correctly rather than a
/// blanket ban: a schema with **no** `datasource` is only ever consumed via
/// `include_client_schema!`, which never binds SQL values, so a list-arity
/// scalar/enum model field is genuinely fine there. This mirrors
/// `crates/cratestack-client-dart/tests/fixtures/enums.cstack`'s
/// `model User { roles Role[] }`, which is exercised as a passing test
/// today (`generates_real_dart_enums_for_schema_enum_fields_and_procedures`)
/// — a version of this fix that rejected list arity unconditionally would
/// have broken that test.
#[test]
fn accepts_list_arity_field_on_client_only_schema_without_datasource() {
    parse_schema(
        r#"
enum Role {
  admin
  member
}

model User {
  id Int @id
  roles Role[]
}
"#,
    )
    .expect("list-arity field on a schema with no datasource (client-only) should still parse");
}

/// Negative control for the relation carve-out: a to-many `@relation` field
/// is also `TypeArity::List` at the IR level (see
/// `cratestack-macros/src/relation/types.rs`'s `is_to_many`), and has real,
/// working codegen support unrelated to `SqlValue`. It must remain
/// accepted even on a `datasource`-bearing schema.
#[test]
fn accepts_to_many_relation_list_field_on_datasource_backed_model() {
    parse_schema(
        r#"
datasource db {
  provider = "postgresql"
  url = env("DATABASE_URL")
}

model User {
  id Int @id
  sessions Session[] @relation(fields:[id],references:[userId])
}

model Session {
  id Int @id
  userId Int
}
"#,
    )
    .expect("a to-many @relation list field should remain accepted");
}
