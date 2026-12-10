#![cfg(test)]
//! cratestack#1448: `@identity` and `@generated("<expr>")` are accepted
//! where a migration can write them and refused everywhere else.

use super::parse_schema;

fn model_with(field: &str) -> String {
    format!("model T {{\n  id Int @id\n  a Int\n  f {field}\n}}\n")
}

#[track_caller]
fn refused(field: &str) -> String {
    match parse_schema(&model_with(field)) {
        Ok(_) => panic!("`{field}` must be refused"),
        Err(error) => error.to_string(),
    }
}

#[test]
fn both_attributes_are_accepted_in_their_forms() {
    for field in [
        "Int @identity",
        "BigInt @identity(by_default)",
        "Int @generated(\"a * 2\")",
        "String? @generated(\"a::text\")",
        "Int @generated(\"coalesce(a, 0) + (1)\")",
    ] {
        parse_schema(&model_with(field)).unwrap_or_else(|e| panic!("`{field}`: {e}"));
    }
    parse_schema("model T {\n  id Int @id @identity\n}\n").expect("an identity key");
}

#[test]
fn identity_is_an_integer_and_not_null() {
    for field in [
        "String @identity",
        "Int? @identity",
        "Int[] @identity",
        "Decimal @identity",
    ] {
        assert!(
            refused(field).contains("required `Int` or `BigInt`"),
            "{field}"
        );
    }
    for field in [
        "Int @identity(always)",
        "Int @identity()",
        "Int @identity(by_default, x)",
    ] {
        let message = refused(field);
        assert!(
            message.contains("not `@identity` or `@identity(by_default)`")
                || message.contains("@identity"),
            "{field}: {message}"
        );
    }
}

#[test]
fn generated_takes_one_quoted_expression_on_a_scalar() {
    for field in [
        "Int @generated(a + 1)",
        "Int @generated(\"\")",
        "Int @generated(\"  \")",
    ] {
        assert!(refused(field).contains("one quoted, non-empty"), "{field}");
    }
    assert!(refused("Int[] @generated(\"a\")").contains("list column"));
}

#[test]
fn a_database_filled_column_has_one_source_for_its_value() {
    for field in [
        "Int @identity @default(1)",
        "Int @generated(\"a\") @default(1)",
        "Int @identity @generated(\"a\")",
        "Int @identity @version",
    ] {
        let message = refused(field);
        assert!(
            message.contains("cannot be combined") || message.contains("cannot both"),
            "{field}: {message}"
        );
    }
    // `@computed` has its own, earlier refusal.
    refused("Int @generated(\"a\") @computed");
    let on_key = "model T {\n  id Int @id @generated(\"1\")\n}\n";
    assert!(parse_schema(on_key).is_err(), "a generated key is refused");
}

#[test]
fn neither_attribute_goes_on_a_type_or_view_field() {
    assert!(parse_schema("type P {\n  a Int @identity\n}\n").is_err());
    assert!(parse_schema("type P {\n  a Int @generated(\"1\")\n}\n").is_err());
}
