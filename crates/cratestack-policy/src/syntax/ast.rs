//! The policy expression grammar: `||` of `&&` of parenthesised groups and
//! opaque terms. Shared by the macros, which lower each term to a runtime
//! predicate, and by [`crate::analysis`], which classifies each one, so the
//! two read every rule's structure the same way.
//!
//! A term runs to the next `&&` or `||` at parenthesis depth zero. A string
//! literal is read whole by [`super::literal::Items`], so a parenthesis or
//! operator inside one is never counted. The old scanner counted them, so a
//! literal holding one is refused with an error naming the term rather than
//! re-read (see [`super::literal`] and the changelog).

use super::literal::{Item, Items, refusal, unterminated};

/// A parsed policy expression.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum PolicyAst {
    /// One opaque term (`hasRole("a")`, `x == 1`, `auth() != null`).
    Term(String),
    /// `a && b && ..`: every child must hold.
    And(Vec<PolicyAst>),
    /// `a || b || ..`: any child may hold.
    Or(Vec<PolicyAst>),
}

/// Split `expression` into its [`PolicyAst`]; `Err` carries the message the
/// macros turn into a compile error.
pub fn parse_policy_ast(expression: &str) -> Result<PolicyAst, String> {
    PolicyExpressionParser::new(expression).parse()
}

struct PolicyExpressionParser<'a> {
    input: &'a str,
    cursor: usize,
}

impl<'a> PolicyExpressionParser<'a> {
    fn new(input: &'a str) -> Self {
        Self { input, cursor: 0 }
    }

    fn parse(mut self) -> Result<PolicyAst, String> {
        let expr = self.parse_or()?;
        self.skip_whitespace();
        if !self.is_eof() {
            return Err(format!(
                "unexpected trailing policy expression near '{}'",
                &self.input[self.cursor..]
            ));
        }
        Ok(expr)
    }

    fn parse_or(&mut self) -> Result<PolicyAst, String> {
        let mut nodes = vec![self.parse_and()?];
        loop {
            self.skip_whitespace();
            if !self.consume_str("||") {
                break;
            }
            nodes.push(self.parse_and()?);
        }
        Ok(if nodes.len() == 1 {
            nodes.pop().expect("or node should exist")
        } else {
            PolicyAst::Or(nodes)
        })
    }

    fn parse_and(&mut self) -> Result<PolicyAst, String> {
        let mut nodes = vec![self.parse_factor()?];
        loop {
            self.skip_whitespace();
            if !self.consume_str("&&") {
                break;
            }
            nodes.push(self.parse_factor()?);
        }
        Ok(if nodes.len() == 1 {
            nodes.pop().expect("and node should exist")
        } else {
            PolicyAst::And(nodes)
        })
    }

    fn parse_factor(&mut self) -> Result<PolicyAst, String> {
        self.skip_whitespace();
        if self.consume_char('(') {
            let expr = self.parse_or()?;
            self.skip_whitespace();
            if !self.consume_char(')') {
                return Err("unterminated parenthesized policy expression".to_owned());
            }
            return Ok(expr);
        }

        self.parse_term()
    }

    fn parse_term(&mut self) -> Result<PolicyAst, String> {
        let start = self.cursor;
        let rest = &self.input[start..];
        let mut end = rest.len();
        let mut depth = 0usize;
        let mut refused = None;
        let mut open_quote = false;
        for item in Items::new(rest) {
            match item {
                Item::Char(_, '(') => {
                    depth += 1;
                }
                Item::Char(index, ')') => {
                    if depth == 0 {
                        end = index;
                        break;
                    }
                    depth -= 1;
                }
                Item::Char(index, _) => {
                    let here = &rest[index..];
                    if depth == 0 && (here.starts_with("&&") || here.starts_with("||")) {
                        end = index;
                        break;
                    }
                }
                Item::Literal {
                    start: from,
                    end: to,
                    refused: Some(token),
                } => refused = refused.or(Some((&rest[from..to], token))),
                Item::Literal { .. } => {}
                Item::Unterminated(_) => open_quote = true,
            }
        }
        self.cursor = start + end;

        let term = rest[..end].trim();
        if term.is_empty() {
            return Err("policy expression contains an empty term".to_owned());
        }
        if let Some((literal, token)) = refused {
            return Err(refusal(term, literal, token));
        }
        if open_quote {
            return Err(unterminated(term));
        }
        Ok(PolicyAst::Term(term.to_owned()))
    }

    fn consume_str(&mut self, expected: &str) -> bool {
        if self.input[self.cursor..].starts_with(expected) {
            self.cursor += expected.len();
            true
        } else {
            false
        }
    }

    fn consume_char(&mut self, expected: char) -> bool {
        match self.peek() {
            Some(ch) if ch == expected => {
                self.cursor += ch.len_utf8();
                true
            }
            _ => false,
        }
    }

    fn skip_whitespace(&mut self) {
        while let Some(ch) = self.peek() {
            if !ch.is_whitespace() {
                break;
            }
            self.cursor += ch.len_utf8();
        }
    }

    fn peek(&self) -> Option<char> {
        self.input[self.cursor..].chars().next()
    }

    fn is_eof(&self) -> bool {
        self.cursor >= self.input.len()
    }
}
