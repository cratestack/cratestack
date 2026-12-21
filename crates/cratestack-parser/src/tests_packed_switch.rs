#![cfg(test)]
//! `transport rpc packed` and `transport rest packed`: the switch that turns
//! packed on for a whole service. The line takes more than one option, in any
//! order, each once; only the main file may write it (`load::part_rules` and
//! `load::import_rules`, tested in `tests/multi_file_*`).

use crate::parse_schema;

#[track_caller]
fn refused(line: &str) -> String {
    match parse_schema(&format!("{line}\n")) {
        Ok(_) => panic!("`{line}` must be refused"),
        Err(error) => error.to_string(),
    }
}

#[track_caller]
fn flags(line: &str) -> (bool, bool) {
    let schema = parse_schema(&format!("{line}\n")).unwrap_or_else(|e| panic!("`{line}`: {e}"));
    (schema.cbor_only, schema.packed)
}

#[test]
fn the_switch_is_a_word_on_the_transport_line() {
    assert_eq!(flags("transport rpc packed"), (false, true));
    assert_eq!(flags("transport rest packed"), (false, true));
    assert_eq!(flags("transport rpc"), (false, false));
    assert_eq!(flags("transport rest"), (false, false));
}

#[test]
fn the_options_come_in_any_order_each_once() {
    assert_eq!(flags("transport rpc packed cbor_only"), (true, true));
    assert_eq!(flags("transport rpc cbor_only packed"), (true, true));
    assert_eq!(flags("transport rpc cbor_only"), (true, false));
    assert_eq!(flags("transport   rpc   packed   cbor_only"), (true, true));
}

#[test]
fn a_repeated_or_unknown_option_is_refused_and_the_message_says_what_is_valid() {
    for line in [
        "transport rpc packed packed",
        "transport rpc cbor_only cbor_only",
        "transport rpc packed cbor_only packed",
    ] {
        let message = refused(line);
        assert!(message.contains("more than once"), "`{line}`: {message}");
    }
    for line in ["transport rpc fast", "transport rest packed fast"] {
        let message = refused(line);
        assert!(
            message.contains("`packed`") && message.contains("`cbor_only`"),
            "`{line}`: {message}"
        );
    }
}

#[test]
fn cbor_only_stays_an_option_of_rpc_alone() {
    for line in [
        "transport rest cbor_only",
        "transport rest packed cbor_only",
    ] {
        let message = refused(line);
        assert!(
            message.contains("`cbor_only` is an option of `transport rpc`"),
            "{message}"
        );
    }
}

#[test]
fn a_style_is_still_required_and_checked() {
    assert!(refused("transport packed").contains("unknown transport style"));
    assert!(refused("transport").contains("expected transport style"));
}

/// A schema with no `transport` line is REST and cannot be packed: the word
/// needs a line, so it is written `transport rest packed`.
#[test]
fn no_transport_line_means_no_switch() {
    let schema = parse_schema("type T {\n  a Int\n}\n").unwrap();
    assert!(!schema.packed);
}

/// Nothing serves packed yet, so everything that would serve or call it
/// refuses a schema that switches it on, with one plain sentence; the parser and
/// `check` do know the switch.
#[test]
fn a_switched_schema_is_refused_with_one_plain_sentence_by_those_that_would_serve_it() {
    let off = parse_schema("transport rpc\n").unwrap();
    assert_eq!(off.refuse_packed(), Ok(()));
    let on = parse_schema("transport rpc packed\n").unwrap();
    let message = on.refuse_packed().unwrap_err();
    assert_eq!(message, cratestack_core::schema::PACKED_NOT_SERVED);
    assert!(
        message.contains("packed is not served by this version yet"),
        "{message}"
    );
    assert!(!message.contains('\n'), "one sentence");
}
