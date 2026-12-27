//! The retypes of a `String` that keep its older clients, and those that do not.
//! Old is `tests_compat::base()`.

use super::classify;
use super::tests::ty;
use super::tests_compat::*;
use crate::schema::TypeArity;

const CREATE: &str = "model.Widget.create";
const PING: &str = "procedure.ping";

/// A text that became the type whose text it was keeps its older clients.
#[test]
fn a_string_may_become_a_uuid_or_a_date_time_outside_models() {
    let old = contract(&base(), PING);
    for to in ["Uuid", "DateTime"] {
        let retype = |s: &mut crate::schema::Schema| {
            type_mut(s, "Ping").fields[0].ty = ty(to);
        };
        compatible(PING, retype);
        // Never back: what the old side sends or reads was narrower.
        let mut now = base();
        retype(&mut now);
        assert!(
            !classify(&contract(&now, PING), &old).is_compatible(),
            "{to}"
        );
    }
    breaking(PING, "changed from String to Int", |s| {
        type_mut(s, "Ping").fields[0].ty = ty("Int");
    });
    breaking(PING, "changed from String to Uuid?", |s| {
        let mut to = ty("Uuid");
        to.arity = TypeArity::Optional;
        type_mut(s, "Ping").fields[0].ty = to;
    });
    // A model's field is a column and a filter too.
    breaking(CREATE, "changed from String to Uuid", |s| {
        s.models[0].fields[1].ty = ty("Uuid");
    });
}

/// `CursorPage` answers keep their names and have no table for the texts.
#[test]
fn a_new_uuid_in_a_cursor_page_is_breaking() {
    let paged = |note: &str| {
        let mut s = base();
        type_mut(&mut s, "Ping").fields[0].ty = ty(note);
        let mut page = ty("CursorPage");
        page.generic_args = vec![ty("Ping")];
        s.procedures[0].return_type = page;
        contract(&s, PING)
    };
    let verdict = classify(&paged("String"), &paged("Uuid"));
    assert!(verdict.reasons()[0].contains("CursorPage"), "{verdict:?}");
    assert!(classify(&paged("String"), &paged("DateTime")).is_compatible());
}
