//! `@@open` on an enum (the generated Rust client decodes an unknown ordinal
//! as `Unrecognized(n)`): the syntax and the rule that it needs ordinals.

use cratestack_parser::parse_schema;

fn enum_of(body: &str) -> String {
    format!("enum Plan {{\n{body}\n}}\n")
}

#[test]
fn open_reads_into_the_ir_and_defaults_to_closed() {
    let open = parse_schema(&enum_of("  Free = 1\n  Pro = 2\n  @@reserved(3)\n  @@open")).unwrap();
    assert!(open.enums[0].open);
    assert_eq!(open.enums[0].reserved.as_ref().unwrap().values, vec![3]);

    // Either order, and a trailing comment, parse.
    let flipped = parse_schema(&enum_of("  @@open // tolerate new values\n  Free = 1")).unwrap();
    assert!(flipped.enums[0].open);

    let closed = parse_schema(&enum_of("  Free = 1\n  Pro = 2")).unwrap();
    assert!(!closed.enums[0].open);
    let json = serde_json::to_string(&closed.enums[0]).unwrap();
    assert!(!json.contains("open"), "closed IR is unchanged: {json}");
}

#[test]
fn open_needs_ordinals() {
    let error = parse_schema(&enum_of("  Free\n  Pro\n  @@open"))
        .expect_err("a string enum cannot be open")
        .to_string();
    assert!(
        error.contains("`@@open`") && error.contains("needs ordinals"),
        "{error}"
    );
}

#[test]
fn open_takes_no_arguments_and_only_once() {
    for line in ["@@open(true)", "@@open true", "@@opened"] {
        let error = parse_schema(&enum_of(&format!("  Free = 1\n  {line}")))
            .expect_err(line)
            .to_string();
        assert!(
            error.contains("an enum accepts no attribute but"),
            "{line}: {error}"
        );
    }
    let error = parse_schema(&enum_of("  Free = 1\n  @@open\n  @@open"))
        .expect_err("twice")
        .to_string();
    assert!(error.contains("at most once"), "{error}");
}
