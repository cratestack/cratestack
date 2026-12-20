//! Every attribute that the parser accepts has been judged once: does it change a
//! byte of a body? If it does, the shape reads it; if it does not, it is dropped
//! from the shape; and an attribute that nobody has judged is reported in the
//! shape, so that it moves the digest until a person has looked at it.
//!
//! The list is the parser's own. The attributes of a field come from the parser's
//! exported lists, one for each kind of declaration that has fields (`FieldHost`:
//! model, view, mixin, type, auth block), so a kind that the parser adds is read
//! without an edit here. The places that have no exported list (the attributes of a
//! model, a view, a procedure, a subscription) are read from the message that refuses
//! a made-up attribute there, which names everything the place accepts. A new
//! attribute that the parser accepts and that no one has judged fails the first test
//! below.

use std::collections::BTreeSet;

use cratestack_core::wire_shape::{AttributeEffect, attribute_effect};
use cratestack_core::{wire_shape, wire_shapes};
use cratestack_parser::{FieldHost, field_attribute_names};

const BASE: &str = "transport rpc\nmodel Note {\n  id Int @id\n  body String\n}\n\
    type Args {\n  a Int\n}\n";

/// The places that take attributes, with a made-up one in each.
const PLACES: &[&str] = &[
    "model M {\n  id Int @id\n  @@zzz\n}\n",
    "model M {\n  id Int @id @zzz\n}\n",
    "type T {\n  a Int @zzz\n}\n",
    "procedure p(): Int\n  @zzz\n",
    "subscription procedure s(): Args\n  @zzz\n",
    "view V from Note {\n  id Int @id @from(Note.id)\n  @@zzz\n}\n",
    "view V from Note {\n  id Int @id @from(Note.id) @zzz\n}\n",
    "mixin S {\n  a Int @zzz\n}\n",
];

fn accepted_by(place: &str) -> BTreeSet<String> {
    let source = format!("{BASE}\n{place}");
    let message = cratestack_parser::parse_schema(&source)
        .expect_err("a made-up attribute is refused")
        .to_string();
    let (_, list) = message
        .split_once("accepts only")
        .unwrap_or_else(|| panic!("no list of accepted attributes in: {message}\n{place}"));
    list.split('`')
        .skip(1)
        .step_by(2)
        .filter(|name| name.starts_with('@'))
        .map(|name| name.split('(').next().unwrap_or(name).to_owned())
        .collect()
}

#[test]
fn every_attribute_that_the_parser_accepts_has_been_judged() {
    let mut all = BTreeSet::new();
    for place in PLACES {
        all.extend(accepted_by(place));
    }
    // The lists that the parser exports, for every kind of declaration that has fields.
    for host in FieldHost::ALL {
        all.extend(field_attribute_names(host).into_iter().map(str::to_owned));
    }
    assert!(
        all.len() > 50,
        "{} names: is the list of the parser still read?",
        all.len()
    );
    let unjudged: Vec<&String> = all
        .iter()
        .filter(|n| attribute_effect(n) == AttributeEffect::Reported)
        .collect();
    assert!(
        unjudged.is_empty(),
        "does it change a byte of a body? Judge it in `wire_shape/attrs.rs`: {unjudged:?}"
    );
}

/// The message that the places are read from lists what the parser exports, so
/// reading it is a faithful way to cover the places that export nothing.
#[test]
fn the_message_of_a_field_place_names_what_the_parser_exports() {
    let place = |host: FieldHost| -> Option<&str> {
        Some(match host {
            FieldHost::Model => PLACES[1],
            FieldHost::Type => PLACES[2],
            FieldHost::View => PLACES[6],
            FieldHost::Mixin => PLACES[7],
            _ => return None,
        })
    };
    for host in FieldHost::ALL {
        let Some(place) = place(host) else { continue };
        let exported: BTreeSet<String> = field_attribute_names(host)
            .into_iter()
            .map(str::to_owned)
            .collect();
        assert_eq!(accepted_by(place), exported, "{}", host.label());
    }
}

#[test]
fn the_ones_that_a_body_shows_are_read_and_a_made_up_one_is_reported() {
    for read in [
        "@id",
        "@default",
        "@computed",
        "@readonly",
        "@version",
        "@server_only",
        "@@paged",
        "@no_share",
    ] {
        assert_eq!(attribute_effect(read), AttributeEffect::Read, "{read}");
    }
    for dropped in [
        "@status",
        "@allow",
        "@@index",
        "@length",
        "@items",
        "@share",
        "@deprecated",
    ] {
        assert_eq!(
            attribute_effect(dropped),
            AttributeEffect::Dropped,
            "{dropped}"
        );
    }
    assert_eq!(attribute_effect("@zzz"), AttributeEffect::Reported);
}

#[test]
fn the_status_of_an_answer_is_no_byte_of_its_body() {
    let plain = "transport rest\ntype T {\n  a Int\n}\nprocedure make(): T\n";
    let with = "transport rest\ntype T {\n  a Int\n}\nprocedure make(): T\n  @status(201)\n";
    let shapes = |source: &str| {
        let schema = cratestack_parser::parse_schema(source).expect("parses");
        wire_shapes(&schema)
            .into_iter()
            .map(|(_, s)| s.expect("a shape"))
            .collect::<Vec<_>>()
    };
    let (a, b) = (shapes(plain), shapes(with));
    assert!(!b[0].canonical.contains("unreviewed"), "{}", b[0].canonical);
    assert_eq!(
        (&a[0].canonical, a[0].digest),
        (&b[0].canonical, b[0].digest)
    );
    let schema = cratestack_parser::parse_schema(with).expect("parses");
    let key = &b[0].key;
    assert_eq!(
        wire_shape(&schema, key).expect("a shape").digest,
        b[0].digest
    );
}

/// `@items(max: n)` is checked after the whole body is read, so it is no
/// byte of one. It is on the op contract's drop list, where `@length` is,
/// and the shape of a list type is the same with it, with another limit and
/// without it. A list is in the shape at all (the control).
#[test]
fn a_list_limit_is_no_byte_of_its_body() {
    let source = |attribute: &str| {
        format!(
            "transport rest\ntype T {{\n  a String[] {attribute}\n}}\nprocedure make(args: T): T\n"
        )
    };
    let shapes = |source: &str| {
        let schema = cratestack_parser::parse_schema(source).expect("parses");
        wire_shapes(&schema)
            .into_iter()
            .map(|(_, s)| s.expect("a shape"))
            .map(|s| (s.canonical, s.digest))
            .collect::<Vec<_>>()
    };
    let plain = shapes(&source(""));
    assert!(plain[0].0.contains("String"), "{}", plain[0].0);
    for attribute in ["@items(max: 3)", "@items(max: 300)"] {
        assert_eq!(shapes(&source(attribute)), plain, "{attribute}");
    }
}
