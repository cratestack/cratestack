#![cfg(test)]
//! `@@no_share` in `cratestack diff`: it is internal-only (no served body
//! changes), but the message must not say that it has no tracked effect: it
//! moves the wire shape and the schema's own digest.

use super::Severity;
use super::test_support::{categories, diff};

const PLAIN: &str = "model M {\n  id Int @id\n}\n";
const MARKED: &str = "model M {\n  id Int @id\n\n  @@no_share\n}\n";

#[test]
fn adding_and_removing_it_is_internal_and_names_what_it_moves() {
    for (prev, next, verb) in [(PLAIN, MARKED, "gained"), (MARKED, PLAIN, "lost")] {
        let result = diff(prev, next);
        assert!(!result.has_breaking());
        assert_eq!(categories(&result, Severity::Internal).len(), 1);
        let message = &result.changes[0].message;
        assert!(
            message.contains(&format!("{verb} `@@no_share`")),
            "{message}"
        );
        assert!(
            !message.contains("no tracked wire-shape effect"),
            "{message}"
        );
        assert!(
            message.contains("wire shape") && message.contains("schema's own digest"),
            "{message}"
        );
        assert!(message.contains("no served body"), "{message}");
    }
}
