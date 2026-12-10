use super::*;

fn items(text: &str) -> Vec<Item> {
    Items::new(text).collect()
}

#[test]
fn a_literal_is_one_item_and_hides_its_contents() {
    assert_eq!(
        items(r#"a "x,y" b"#),
        vec![
            Item::Char(0, 'a'),
            Item::Char(1, ' '),
            Item::Literal {
                start: 2,
                end: 7,
                refused: None
            },
            Item::Char(7, ' '),
            Item::Char(8, 'b'),
        ]
    );
}

#[test]
fn what_the_old_readers_took_differently_is_flagged() {
    for (text, token) in [
        (r#""a&&b""#, "`&&`"),
        (r#""a||b""#, "`||`"),
        (r#""a==b""#, "`==`"),
        (r#""a!=b""#, "`!=`"),
        (r#""(x""#, "`(`"),
        (r#"")""#, "`)`"),
        (r#""q\"x""#, "`\\`"),
        (r#""it's""#, "a quote of the other kind"),
        (r#"'say "hi"'"#, "a quote of the other kind"),
    ] {
        match items(text).as_slice() {
            [Item::Literal { refused, .. }] => assert_eq!(*refused, Some(token), "{text}"),
            other => panic!("{text}: {other:?}"),
        }
    }
}

#[test]
fn plain_literals_pass_and_an_open_quote_is_reported() {
    for text in [
        r#""a=b""#,
        r#""a&b""#,
        r#""a|b""#,
        r#"'admin'"#,
        r#""x[1], y""#,
    ] {
        assert!(
            matches!(
                items(text).as_slice(),
                [Item::Literal { refused: None, .. }]
            ),
            "{text}"
        );
    }
    assert_eq!(items(r#"x "abc"#).last(), Some(&Item::Unterminated(2)));
}
