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
        parse_default("uuidv7()"),
        ColumnDefault::Generated(GeneratedDefault::UuidV7)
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

#[test]
fn a_not_null_array_maps_to_its_element_scalar_and_a_nullable_one_does_not() {
    for (typname, scalar) in [
        ("_text", "String"),
        ("_uuid", "Uuid"),
        ("_int8", "Int"),
        ("_bool", "Boolean"),
        ("_float8", "Float"),
        ("_timestamptz", "DateTime"),
    ] {
        assert_eq!(map_array_element(typname, true), Some(scalar), "{typname}");
        assert_eq!(
            map_array_element(typname, false),
            None,
            "{typname} nullable"
        );
    }
    // `int4[]` is not what `Int[]` emits, like a bare `int4`.
    assert_eq!(map_array_element("_int4", true), None);
    assert_eq!(
        map_array_element("text", true),
        None,
        "not an array type name"
    );
}
