//! One rule for a policy literal (cratestack#1392). The scanners read a
//! `"…"`/`'…'` literal whole, and a literal that holds `&&`, `||`, `==`,
//! `!=`, a parenthesis, a backslash or the other kind of quote does not
//! compile: the old readers took those differently (a parenthesis held a term
//! together, an operator divided it, a backslash was never unescaped), so
//! re-reading them could silently widen a policy on upgrade. The error names
//! the term and the offending character. A schema with none of those compiles
//! to what it always did.

use quote::quote;

use super::generate_policies_for_action;

fn lower(rule: &str) -> Result<String, String> {
    let schema = format!(
        r#"
auth SessionUser {{
  id String
  role String
  tier String
}}

model Q {{
  id Int @id
  label String
  x String
  published Boolean

  @@allow("read", {rule})
}}
"#
    );
    let parsed = cratestack_parser::parse_schema(&schema).expect("fixture schema should parse");
    let model = parsed.models.first().expect("fixture declares a model");
    generate_policies_for_action(
        model,
        &parsed.models,
        &parsed.types,
        &parsed.enums,
        parsed.auth.as_ref(),
        "read",
    )
    .map(|policies| policies.iter().map(ToString::to_string).collect())
}

/// `FieldEqLiteral` on `column` holding exactly `value` as a string.
fn field_eq(column: &str, value: &str) -> String {
    let value = quote! { #value }.to_string();
    format!(
        "FieldEqLiteral {{ column : \"{column}\" , value : :: cratestack :: PolicyLiteral :: String ({value}) , }}"
    )
}

/// The compile error for `rule` names its term and `token`.
fn refused(rule: &str, term: &str, token: &str) {
    let error = lower(rule).unwrap_err();
    assert!(
        error.contains(&format!("policy term `{term}` is ambiguous")),
        "{rule}: {error}"
    );
    assert!(
        error.contains(&format!("contains {token}")),
        "{rule}: {error}"
    );
}

/// M1: never the single comparison it used to be, never the OR it looks like.
#[test]
fn m1_parentheses_inside_literals_do_not_compile() {
    refused(
        r#"label == "(x" || published || label == ")""#,
        r#"label == "(x""#,
        "`(`",
    );
}

/// B1: a backslash was kept raw here and unescaped by `@regex`.
#[test]
fn b1_a_backslash_in_a_literal_does_not_compile() {
    refused(r#"label == "q\"x""#, r#"label == "q\"x""#, "`\\`");
    refused(r#"label == "a\\""#, r#"label == "a\\""#, "`\\`");
}

/// L2: the list splitter used to close the literal at the quote after the
/// backslash. The schema parser already reads the escape (it never closes the
/// attribute here), so the macro never sees the text; the shared list splitter
/// refuses it too, in `cratestack-policy`'s `in_list` tests.
#[test]
fn l2_an_escape_in_an_in_list_does_not_compile() {
    let error = cratestack_parser::parse_schema(
        "model Q {\n  id Int @id\n  label String\n  @@allow(\"read\", label in [\"q\\\", \"z\"])\n}\n",
    )
    .unwrap_err();
    assert!(format!("{error:?}").contains("never closed"), "{error:?}");
}

/// An operator inside a literal used to divide the term and blame a fragment.
#[test]
fn operators_inside_literals_do_not_compile() {
    refused(r#"x == "a||b""#, r#"x == "a||b""#, "`||`");
    refused(r#"x != "a == b""#, r#"x != "a == b""#, "`==`");
    refused(
        r#"auth().role == "a&&b""#,
        r#"auth().role == "a&&b""#,
        "`&&`",
    );
    refused(r#"label in ["a && b"]"#, r#"label in ["a && b"]"#, "`&&`");
    refused(
        r#"label in ["== auth().id"]"#,
        r#"label in ["== auth().id"]"#,
        "`==`",
    );
    refused(
        r#"label == "it's""#,
        r#"label == "it's""#,
        "a quote of the other kind",
    );
}

/// Everything that still compiles reads as it always did.
#[test]
fn an_unambiguous_literal_lowers_unchanged() {
    for (rule, value) in [
        (r#"label == "a=b""#, "a=b"),
        (r#"label == 'x[1], y'"#, "x[1], y"),
        (r#"label == "x in [y]""#, "x in [y]"),
    ] {
        let lowered = lower(rule).unwrap();
        assert!(
            lowered.contains(&field_eq("label", value)),
            "{rule}: {lowered}"
        );
    }
    let lowered = lower(r#"label == "a" || published"#).unwrap();
    assert_eq!(lowered.matches("FieldEqLiteral").count(), 1, "{lowered}");
    assert!(lowered.contains("FieldIsTrue"), "{lowered}");
    assert!(
        lower(r#"label in ["a,b", "c"]"#)
            .unwrap()
            .contains("InLiterals")
    );
}
