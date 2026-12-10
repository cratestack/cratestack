use super::{in_memory_columns, like, matches};
use crate::filter::{Filter, FilterExpr, FilterOp};
use crate::values::FilterValue;
use crate::{SqlColumnValue, SqlValue};

fn filter(column: &'static str, op: FilterOp, value: FilterValue) -> FilterExpr {
    FilterExpr::Filter(Filter { column, op, value })
}

fn eq(column: &'static str, value: SqlValue) -> FilterExpr {
    filter(column, FilterOp::Eq, FilterValue::Single(value))
}

fn record() -> Vec<SqlColumnValue> {
    vec![
        SqlColumnValue {
            column: "status",
            value: SqlValue::String("open".into()),
        },
        SqlColumnValue {
            column: "amount",
            value: SqlValue::BigInt(42),
        },
        SqlColumnValue {
            column: "note",
            value: SqlValue::NullString,
        },
    ]
}

#[test]
fn comparisons_follow_sql() {
    let r = record();
    assert!(matches(&eq("status", SqlValue::String("open".into())), &r));
    assert!(!matches(
        &eq("status", SqlValue::String("closed".into())),
        &r
    ));
    // `BigInt` and `Int` compare numerically.
    assert!(matches(
        &filter(
            "amount",
            FilterOp::Gt,
            FilterValue::Single(SqlValue::Int(40))
        ),
        &r
    ));
    assert!(matches(
        &filter(
            "amount",
            FilterOp::In,
            FilterValue::Many(vec![SqlValue::Int(1), SqlValue::Int(42)])
        ),
        &r
    ));
}

#[test]
fn null_is_unknown_and_a_where_keeps_only_true() {
    let r = record();
    let note_is_x = eq("note", SqlValue::String("x".into()));
    assert!(!matches(&note_is_x, &r));
    // NOT (NULL = 'x') is still unknown, so the row is not kept either.
    assert!(!matches(&FilterExpr::Not(Box::new(note_is_x.clone())), &r));
    // Unknown OR true is true.
    assert!(matches(
        &FilterExpr::Any(vec![note_is_x, eq("amount", SqlValue::Int(42))]),
        &r
    ));
    assert!(matches(
        &filter("note", FilterOp::IsNull, FilterValue::None),
        &r
    ));
    assert!(matches(
        &filter(
            "note",
            FilterOp::EqOrNull,
            FilterValue::Single(SqlValue::String("y".into()))
        ),
        &r
    ));
}

#[test]
fn is_not_distinct_from_treats_null_as_a_value() {
    let r = record(); // `note` is NULL, `amount` is 42
    let nd = |column, value| {
        filter(
            column,
            FilterOp::IsNotDistinctFrom,
            FilterValue::Single(value),
        )
    };
    assert!(matches(&nd("note", SqlValue::NullString), &r));
    assert!(!matches(&nd("note", SqlValue::String("x".into())), &r));
    assert!(!matches(&nd("amount", SqlValue::NullInt), &r));
    assert!(matches(&nd("amount", SqlValue::Int(42)), &r));
    assert!(!matches(&nd("amount", SqlValue::Int(7)), &r));
}

#[test]
fn a_column_the_record_lacks_never_matches() {
    assert!(!matches(&eq("missing", SqlValue::Int(1)), &record()));
}

#[test]
fn like_patterns() {
    assert!(like("hello world", "%lo w%"));
    assert!(like("hello", "he%"));
    assert!(like("hello", "h_llo"));
    assert!(!like("hello", "h_lo"));
    assert!(like("", "%"));
    assert!(!like("abc", "abd%"));
}

#[test]
fn only_the_scalar_subset_is_decidable_in_memory() {
    let expr = FilterExpr::All(vec![
        eq("status", SqlValue::String("open".into())),
        FilterExpr::Not(Box::new(eq("amount", SqlValue::Int(1)))),
    ]);
    assert_eq!(in_memory_columns(&expr), Ok(vec!["amount", "status"]));
}

#[test]
fn array_filters_decide_like_sql_any() {
    use crate::SqlArray;
    let row = vec![
        SqlColumnValue {
            column: "tags",
            value: SqlValue::Array(SqlArray::String(vec!["a".into(), "b".into()])),
        },
        SqlColumnValue {
            column: "status",
            value: SqlValue::String("open".into()),
        },
    ];
    let has = |value: &str| {
        filter(
            "tags",
            FilterOp::ArrayHas,
            FilterValue::Single(SqlValue::String(value.into())),
        )
    };
    assert!(matches(&has("b"), &row));
    assert!(!matches(&has("z"), &row));
    let any_of = |values: &[&str]| {
        filter(
            "status",
            FilterOp::AnyOf,
            FilterValue::Single(SqlValue::Array(SqlArray::String(
                values.iter().map(|v| (*v).to_owned()).collect(),
            ))),
        )
    };
    assert!(matches(&any_of(&["x", "open"]), &row));
    assert!(!matches(&any_of(&[]), &row), "= ANY('{{}}') is false");
}
