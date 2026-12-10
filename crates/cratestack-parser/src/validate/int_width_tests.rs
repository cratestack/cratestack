//! `Int @db.SmallInt` / `Int @db.Integer` (cratestack#1448): a model field
//! bound to an existing 16- or 32-bit Postgres column.

use crate::parse_schema;
use cratestack_core::schema::int_width::IntWidth;

fn schema(provider: &str, field: &str) -> String {
    format!(
        r#"
datasource db {{
  provider = "{provider}"
  url = env("DATABASE_URL")
}}

model Reading {{
  id Int @id
  {field}
}}
"#
    )
}

fn refusal(provider: &str, field: &str) -> String {
    parse_schema(&schema(provider, field))
        .expect_err("should be refused")
        .to_string()
}

#[test]
fn records_the_width_on_the_field_type() {
    let parsed = parse_schema(&schema(
        "postgresql",
        "kind Int @db.SmallInt\n  version Int? @db.Integer\n  plain Int",
    ))
    .expect("accepted");
    let fields = &parsed.models[0].fields;
    let width = |name: &str| {
        fields
            .iter()
            .find(|f| f.name == name)
            .and_then(|f| f.ty.int_width())
    };
    assert_eq!(width("kind"), Some(IntWidth::Small));
    assert_eq!(width("version"), Some(IntWidth::Medium));
    assert_eq!(width("plain"), None);
    assert_eq!(width("id"), None);
}

#[test]
fn accepts_a_default_and_other_attributes_beside_the_width() {
    parse_schema(&schema(
        "postgresql",
        "kind Int @db.SmallInt @default(3) @range(min: 0, max: 9)",
    ))
    .expect("accepted");
}

#[test]
fn refuses_the_width_on_other_types_and_lists() {
    let message = refusal("postgresql", "label String @db.SmallInt");
    assert!(message.contains("goes on an `Int` field"), "{message}");
    let message = refusal("postgresql", "big BigInt @db.Integer");
    assert!(message.contains("goes on an `Int` field"), "{message}");
    let message = refusal("postgresql", "kinds Int[] @db.SmallInt");
    assert!(message.contains("not supported on `Int[]`"), "{message}");
}

#[test]
fn refuses_the_width_on_sqlite_naming_why() {
    let message = refusal("sqlite", "kind Int @db.SmallInt");
    assert!(message.contains("64-bit"), "{message}");
    assert!(message.contains("kind"), "{message}");
}

#[test]
fn refuses_both_widths_a_version_and_an_out_of_range_default() {
    let message = refusal("postgresql", "kind Int @db.SmallInt @db.Integer");
    assert!(message.contains("cannot both"), "{message}");
    let message = refusal("postgresql", "rev Int @db.SmallInt @version");
    assert!(message.contains("@version"), "{message}");
    let message = refusal("postgresql", "kind Int @db.SmallInt @default(40000)");
    assert!(message.contains("SMALLINT"), "{message}");
    parse_schema(&schema("postgresql", "n Int @db.Integer @default(40000)")).expect("fits i32");
}

#[test]
fn int_with_an_argument_is_not_a_type() {
    let message = refusal("postgresql", "kind Int(16)");
    assert!(message.contains("is not a type"), "{message}");
}

#[test]
fn the_attribute_is_refused_off_a_model_field_and_misspellings_are_named() {
    let message = refusal("postgresql", "kind Int @db.Smallint");
    assert!(message.contains("@db.Smallint"), "{message}");
    let message = refusal("postgresql", "kind Int @db.SmallInt(3)");
    assert!(message.contains("does not take arguments"), "{message}");
    let source = "type Reading {\n  kind Int @db.SmallInt\n}\n";
    assert!(parse_schema(source).is_err());
}
