use super::*;

#[test]
fn strips_a_single_trailing_type_cast() {
    assert_eq!(strip_trailing_cast("'active'::text"), "'active'");
    assert_eq!(strip_trailing_cast("0::bigint"), "0");
}

#[test]
fn classifies_function_calls_vs_literals() {
    assert_eq!(
        parse_default("now()"),
        ColumnDefault::Generated(GeneratedDefault::Now)
    );
    assert_eq!(
        parse_default("gen_random_uuid()"),
        ColumnDefault::Generated(GeneratedDefault::Uuid)
    );
    assert_eq!(
        parse_default("my_fn()"),
        ColumnDefault::Function("my_fn()".into())
    );
    assert_eq!(
        parse_default("'pending'::text"),
        ColumnDefault::Literal("'pending'".into())
    );
    assert_eq!(
        parse_default("0::bigint"),
        ColumnDefault::Literal("0".into())
    );
    assert_eq!(parse_default("true"), ColumnDefault::Literal("true".into()));
}
