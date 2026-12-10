//! The one reader of string literals in a policy expression.
//!
//! Every scanner that walks policy text (the `&&`/`||` splitter, the
//! comparison split, the `in [...]` bracket and element splits) goes through
//! [`Items`], so they agree on what a literal is: a `"…"` or `'…'` run whose
//! closing quote is not escaped by a backslash. Text inside a literal is
//! never an operator, a parenthesis, a bracket or a comma.
//!
//! Until literals are unescaped the way `@regex` does (cratestack#1392,
//! step 2), a literal that holds anything the old scanners read differently
//! is *refused*, not re-read: reading `label == "(x" || published || label ==
//! ")"` as the three-way OR it looks like would silently widen access on
//! upgrade. So [`Items`] flags every literal containing `&&`, `||`, `==`,
//! `!=`, `(`, `)`, a backslash or the other kind of quote, and the consumers
//! turn the flag into a compile error naming the term. A policy that still
//! compiles reads the same under the old and the new scanner.

/// The two-character operators a literal may not hold, as spelled for the
/// error message. Single characters are matched in [`Items::next`].
const OPERATORS: [(&str, &str); 4] = [
    ("&&", "`&&`"),
    ("||", "`||`"),
    ("==", "`==`"),
    ("!=", "`!=`"),
];

/// One step of a walk over policy text.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Item {
    /// A character outside every literal, at this byte offset.
    Char(usize, char),
    /// A whole literal, quotes included: `start..end` bytes. `refused` names
    /// the first thing in it that the old readers took differently.
    Literal {
        start: usize,
        end: usize,
        refused: Option<&'static str>,
    },
    /// A quote at this offset that never closes.
    Unterminated(usize),
}

/// Iterator over the [`Item`]s of a text.
pub(crate) struct Items<'a> {
    text: &'a str,
    cursor: usize,
}

impl<'a> Items<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        Self { text, cursor: 0 }
    }
}

impl Iterator for Items<'_> {
    type Item = Item;

    fn next(&mut self) -> Option<Item> {
        let start = self.cursor;
        let ch = self.text[start..].chars().next()?;
        if ch != '"' && ch != '\'' {
            self.cursor += ch.len_utf8();
            return Some(Item::Char(start, ch));
        }
        let mut refused = None;
        let mut index = start + 1;
        while let Some(current) = self.text[index..].chars().next() {
            let here = &self.text[index..];
            if current == ch {
                self.cursor = index + 1;
                return Some(Item::Literal {
                    start,
                    end: self.cursor,
                    refused,
                });
            }
            let hit = match current {
                '\\' => Some("`\\`"),
                '"' | '\'' => Some("a quote of the other kind"),
                '(' => Some("`(`"),
                ')' => Some("`)`"),
                _ => OPERATORS
                    .iter()
                    .find(|(op, _)| here.starts_with(op))
                    .map(|(_, shown)| *shown),
            };
            refused = refused.or(hit);
            // A backslash takes the next character with it, so `\"` does not
            // close the literal (the refusal above still fires).
            index += current.len_utf8();
            if current == '\\' {
                index += self.text[index..].chars().next().map_or(0, char::len_utf8);
            }
        }
        self.cursor = self.text.len();
        Some(Item::Unterminated(start))
    }
}

/// The compile error for a literal `literal` of `term` holding `refused`.
pub(crate) fn refusal(term: &str, literal: &str, refused: &str) -> String {
    format!(
        "policy term `{term}` is ambiguous: its string literal {literal} contains \
         {refused}, which older versions read differently (parentheses and operators \
         inside a literal divided the term; a backslash was never unescaped). Reword \
         the literal without it; cratestack#1392 tracks making these spellings legal"
    )
}

/// The compile error for a quote in `term` that is never closed.
pub(crate) fn unterminated(term: &str) -> String {
    format!("unterminated string literal in policy term `{term}`")
}

#[cfg(test)]
#[path = "literal_tests.rs"]
mod tests;
