//! The policy expression grammar: a term runs to the next `&&`/`||` outside
//! every parenthesis and every string literal. A literal that holds a
//! parenthesis, an operator, a backslash or the other quote is refused with an
//! error naming the term (cratestack#1392): the old scanner read those
//! differently, so re-reading them could silently widen a policy.

use super::{PolicyAst, parse_policy_ast};

fn term(text: &str) -> PolicyAst {
    PolicyAst::Term(text.to_owned())
}

/// M1: this was one `FieldEqLiteral` against `(x" || published || label ==
/// ")`. It is neither that nor the three-way OR it looks like: it does not
/// compile.
#[test]
fn parentheses_inside_a_literal_are_refused() {
    let error = parse_policy_ast(r#"label == "(x" || published || label == ")""#).unwrap_err();
    assert!(error.contains(r#"policy term `label == "(x"`"#), "{error}");
    assert!(error.contains("contains `(`"), "{error}");
}

#[test]
fn operators_inside_a_literal_are_refused_naming_the_term() {
    for (rule, term, token) in [
        (r#"x == "a||b""#, r#"x == "a||b""#, "`||`"),
        (
            r#"auth().role == "a&&b""#,
            r#"auth().role == "a&&b""#,
            "`&&`",
        ),
        (r#"x != "a == b""#, r#"x != "a == b""#, "`==`"),
        (r#"label in ["a && b"]"#, r#"label in ["a && b"]"#, "`&&`"),
        (r#"a && x == "b != c""#, r#"x == "b != c""#, "`!=`"),
    ] {
        let error = parse_policy_ast(rule).unwrap_err();
        assert!(error.contains(&format!("policy term `{term}`")), "{error}");
        assert!(error.contains(&format!("contains {token}")), "{error}");
    }
}

#[test]
fn an_unterminated_literal_is_an_error() {
    let error = parse_policy_ast(r#"label == "abc"#).unwrap_err();
    assert!(error.contains("unterminated string literal"), "{error}");
}

#[test]
fn operators_outside_literals_split() {
    assert_eq!(
        parse_policy_ast("a == 1 && b"),
        Ok(PolicyAst::And(vec![term("a == 1"), term("b")]))
    );
    assert_eq!(
        parse_policy_ast(r#"label == "a=b" || (published && x != 'c')"#),
        Ok(PolicyAst::Or(vec![
            term(r#"label == "a=b""#),
            PolicyAst::And(vec![term("published"), term("x != 'c'")]),
        ]))
    );
}
