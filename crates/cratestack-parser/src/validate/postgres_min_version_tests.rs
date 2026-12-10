//! `postgres_min_version` and `@default(uuidv7())` (cratestack#1452).

use crate::parse_schema;

fn schema(provider: &str, setting: &str, field: &str) -> String {
    format!(
        "datasource db {{\n  provider = \"{provider}\"\n  url = env(\"DATABASE_URL\")\n  \
         {setting}\n}}\n\nmodel Widget {{\n  {field}\n}}\n"
    )
}

fn refused(provider: &str, setting: &str, field: &str) -> String {
    parse_schema(&schema(provider, setting, field))
        .expect_err(setting)
        .to_string()
}

const ID: &str = "id Uuid @id @default(uuid())";
const V7: &str = "id Uuid @id @default(uuidv7())";

#[test]
fn the_setting_is_optional_and_accepts_sixteen_and_up() {
    parse_schema(&schema("postgresql", "", ID)).expect("unset");
    for version in ["16", "17", "18", "19"] {
        parse_schema(&schema(
            "postgresql",
            &format!("postgres_min_version = {version}"),
            ID,
        ))
        .unwrap_or_else(|e| panic!("{version}: {e}"));
    }
}

#[test]
fn a_version_below_sixteen_or_not_an_integer_is_refused() {
    for value in ["15", "9", "0", "18.1", "\"18\"", "latest", "-18"] {
        let message = refused("postgresql", &format!("postgres_min_version = {value}"), ID);
        assert!(
            message.contains("postgres_min_version"),
            "{value}: {message}"
        );
    }
    let below = refused("postgresql", "postgres_min_version = 15", ID);
    assert!(below.contains("16"), "{below}");
}

#[test]
fn the_setting_is_refused_on_a_sqlite_datasource() {
    let message = refused("sqlite", "postgres_min_version = 18", ID);
    assert!(
        message.contains("postgres_min_version") && message.contains("sqlite"),
        "{message}"
    );
}

#[test]
fn uuidv7_is_accepted_from_postgres_eighteen() {
    for version in ["18", "19"] {
        parse_schema(&schema(
            "postgresql",
            &format!("postgres_min_version = {version}"),
            V7,
        ))
        .unwrap_or_else(|e| panic!("{version}: {e}"));
    }
    parse_schema(&schema(
        "postgresql",
        "postgres_min_version = 18",
        "id String @id @default(uuidv7())",
    ))
    .expect("String is allowed too");
}

#[test]
fn uuidv7_without_the_setting_or_below_eighteen_names_the_field_and_the_setting() {
    for setting in ["", "postgres_min_version = 17", "postgres_min_version = 16"] {
        let message = refused("postgresql", setting, V7);
        for needle in ["Widget.id", "uuidv7()", "postgres_min_version = 18"] {
            assert!(message.contains(needle), "{setting}: {message}");
        }
    }
}

#[test]
fn uuidv7_is_refused_on_sqlite_and_on_the_wrong_type() {
    let sqlite = refused("sqlite", "", V7);
    assert!(
        sqlite.contains("Widget.id") && sqlite.contains("SQLite"),
        "{sqlite}"
    );
    let wrong = refused(
        "postgresql",
        "postgres_min_version = 18",
        "id Int @id @default(uuidv7())",
    );
    assert!(
        wrong.contains("generates a single `Uuid` or `String`"),
        "{wrong}"
    );
    let argument = refused(
        "postgresql",
        "postgres_min_version = 18",
        "id Uuid @id @default(uuidv7(1))",
    );
    assert!(argument.contains("takes no argument"), "{argument}");
}
