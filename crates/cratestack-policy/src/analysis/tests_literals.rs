//! The analysis reads a policy exactly as the generated server does
//! (cratestack#1388, #1392): one literal reader, so a literal that holds
//! `&&`, `||`, `==`, `!=`, a parenthesis, a backslash or the other quote is a
//! compile error on the server and `unanalysed` here (never a guess, and never reported as needing a principal). Anything
//! else in a literal is a value.

use super::{PolicyDialect, analyse_op_policy};

fn model(rule: &str) -> super::OpPolicyAnalysis {
    analyse_op_policy(PolicyDialect::Model, &[rule], &[])
}

fn procedure(rule: &str) -> super::OpPolicyAnalysis {
    analyse_op_policy(PolicyDialect::Procedure, &[rule], &[])
}

#[test]
fn membership_over_plain_literals_is_analysed() {
    for rule in [
        r#"label in ["a", "public"]"#,
        r#"label not in ['x']"#,
        r#"label in ["a,b", "c"]"#,
        r#"label in ["a=b", "[x]"]"#,
    ] {
        let verdict = model(rule);
        assert!(!verdict.requires_principal, "{rule}");
        assert!(verdict.unanalysed.is_empty(), "{rule}");
    }
}

/// A literal that holds an operator is refused, as the server refuses it, so
/// the list is reported rather than guessed at.
#[test]
fn a_list_literal_holding_an_operator_is_unanalysed() {
    for rule in [
        r#"label in ["== auth().id", "public"]"#,
        r#"label not in ["!= auth().tier"]"#,
        r#"label in ['== auth().id']"#,
        r#"label in ["q\", "z"]"#,
    ] {
        let verdict = model(rule);
        assert!(!verdict.requires_principal, "{rule}");
        assert!(!verdict.unanalysed.is_empty(), "{rule}");
    }
}

/// A bracket inside a literal does not turn a comparison into a membership.
#[test]
fn a_bracket_inside_a_literal_is_a_value() {
    let verdict = model(r#"label == "x in [y]""#);
    assert!(verdict.unanalysed.is_empty());
    assert!(!verdict.requires_principal);
}

#[test]
fn a_list_the_macros_refuse_is_unanalysed() {
    for rule in [r#"label in []"#, r#"label in ["a",]"#, r#"label in ["a]"#] {
        assert!(!model(rule).unanalysed.is_empty(), "{rule}");
    }
}

/// M1 and the operator cases: refused on the server, so unanalysed here (and
/// not `requires_principal`, the existing reading of an unanalysed rule).
#[test]
fn ambiguous_literals_are_unanalysed_as_the_server_refuses_them() {
    for rule in [
        r#"label == "(x" || published || label == ")""#,
        r#"x == "a||b""#,
        r#"label == "a && b""#,
        r#"x != "a == b""#,
        r#"auth().tier != "a == b""#,
        r#"label == "q\" && z""#,
        r#"label == "q\"x""#,
        r#"label == "a\\""#,
    ] {
        for verdict in [model(rule), procedure(rule)] {
            assert!(!verdict.unanalysed.is_empty(), "{rule}");
            assert!(!verdict.requires_principal, "{rule}");
        }
    }
}

#[test]
fn a_real_auth_comparison_still_needs_a_principal() {
    assert!(model(r#"label == auth().id"#).requires_principal);
    assert!(model(r#"auth().tier != "free""#).requires_principal);
}
