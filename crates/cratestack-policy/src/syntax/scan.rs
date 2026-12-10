//! Dividing a policy term at its comparison operator.
//!
//! The term is divided at the first `==` outside a string literal, else at the
//! first `!=` outside one. A literal is read by [`super::literal::Items`], the
//! same reader every other policy scanner uses, so `x != "a == b"` is a
//! comparison of `x` with a literal, not an `==` with a garbled left side. A
//! literal that holds an operator is refused when the expression is parsed
//! (see [`super::literal`]), so by the time a term gets here that is moot for
//! every schema that compiles.

use super::literal::{Item, Items};

/// Byte offset of the first `op` (two characters) outside every literal.
fn find_outside_literals(term: &str, op: &str) -> Option<usize> {
    Items::new(term).find_map(|item| match item {
        Item::Char(index, _) if term[index..].starts_with(op) => Some(index),
        _ => None,
    })
}

/// Split `term` at its first `==` (else its first `!=`) outside a literal
/// into `(lhs, rhs, negate)`, both sides trimmed.
///
/// `==` is looked for first, as both dialects always have: a term with both
/// operators divides at the `==`.
pub(crate) fn split_comparison(term: &str) -> Option<(&str, &str, bool)> {
    if let Some(at) = find_outside_literals(term, "==") {
        return Some((term[..at].trim(), term[at + 2..].trim(), false));
    }
    let at = find_outside_literals(term, "!=")?;
    Some((term[..at].trim(), term[at + 2..].trim(), true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comparison_splits_at_the_first_equals_else_the_first_not_equals() {
        assert_eq!(split_comparison("a == b"), Some(("a", "b", false)));
        assert_eq!(split_comparison("a != b"), Some(("a", "b", true)));
        assert_eq!(
            split_comparison("a != b == c"),
            Some(("a != b", "c", false))
        );
        assert_eq!(split_comparison("a"), None);
    }

    /// A literal is not searched for operators.
    #[test]
    fn an_operator_inside_a_literal_does_not_divide_the_term() {
        assert_eq!(
            split_comparison(r#"x != "a == b""#),
            Some(("x", r#""a == b""#, true))
        );
        assert_eq!(
            split_comparison(r#"x == "a == b""#),
            Some(("x", r#""a == b""#, false))
        );
        assert_eq!(split_comparison(r#"x in ["a == b"]"#), None);
    }
}
