use super::*;

#[test]
fn identity_reads_both_forms_and_nothing_else() {
    assert_eq!(parse_identity("@identity"), Some(IdentityKind::Always));
    assert_eq!(
        parse_identity("@identity(by_default)"),
        Some(IdentityKind::ByDefault)
    );
    for raw in [
        "@identity()",
        "@identity(always)",
        "@identityx",
        "@identity ",
    ] {
        assert_eq!(parse_identity(raw), None, "{raw}");
    }
}

#[test]
fn generated_reads_one_quoted_expression() {
    assert_eq!(
        parse_generated(r#"@generated("a + (b * 2)")"#).as_deref(),
        Some("a + (b * 2)")
    );
    for raw in [
        "@generated",
        "@generated()",
        r#"@generated("")"#,
        "@generated(a + b)",
    ] {
        assert_eq!(parse_generated(raw), None, "{raw}");
    }
}
