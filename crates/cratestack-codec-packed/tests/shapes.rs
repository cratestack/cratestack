//! Every canonical shape of `vectors.json`: parse, write the text again,
//! compare, and hash.

mod support;

use cratestack_codec_packed::{Shape, ShapeError};
use support::{array, text, to_hex};

#[test]
fn the_fourteen_shapes_have_their_text_and_their_digest() {
    let data = support::load();
    let shapes = array(&data, "shapes");
    assert_eq!(shapes.len(), 14);
    for entry in shapes {
        let canonical = text(entry, "canonical");
        let shape = Shape::from_canonical(canonical).expect("a canonical shape");
        assert_eq!(
            shape.canonical(),
            canonical,
            "{}: the text again",
            entry["id"]
        );
        assert_eq!(
            to_hex(&shape.digest()),
            text(entry, "digest"),
            "{}: digest",
            entry["id"]
        );
        assert_eq!(shape.key(), text(entry, "op"), "{}: key", entry["id"]);
        assert_eq!(
            shape.prefix(),
            shape.digest()[..8],
            "{}: prefix",
            entry["id"]
        );
    }
}

#[test]
fn every_shape_that_an_entry_carries_is_read_and_written_again() {
    let data = support::load();
    let mut seen = std::collections::BTreeSet::new();
    for section in ["vectors", "counterexamples"] {
        for entry in array(&data, section) {
            for s in array(entry, "shapes") {
                let canonical = text(s, "canonical");
                let shape = Shape::from_canonical(canonical).expect("a canonical shape");
                assert_eq!(shape.canonical(), canonical);
                seen.insert(canonical.to_owned());
            }
        }
    }
    assert_eq!(
        seen.len(),
        70,
        "the distinct shapes of the examples and the refusals"
    );
}

#[test]
fn another_spelling_of_a_shape_is_refused() {
    let data = support::load();
    let canonical = text(&array(&data, "shapes")[0], "canonical").to_owned();
    let spaced = canonical.replacen(",\"kind\"", ", \"kind\"", 1);
    assert_eq!(
        Shape::from_canonical(&spaced).unwrap_err(),
        ShapeError::NotCanonical
    );
    let reordered = format!(
        "{{\"kind\":\"unary\",{}",
        canonical[1..].replacen("\"kind\":\"unary\",", "", 1)
    );
    assert!(Shape::from_canonical(&reordered).is_err());
    assert!(Shape::from_canonical("[]").is_err());
    assert!(Shape::from_canonical("{").is_err());
}

#[test]
fn the_digest_moves_with_the_text_and_with_nothing_else() {
    let data = support::load();
    let a = text(&array(&data, "shapes")[0], "canonical");
    let b = a.replacen("\"selectable\":true", "\"selectable\":false", 1);
    let (a, b) = (Shape::from_canonical(a), Shape::from_canonical(&b));
    assert_ne!(a.expect("a").digest(), b.expect("b").digest());
}

#[test]
fn the_header_of_a_batch_is_made_by_the_crate() {
    use cratestack_codec_packed::{batch_header_value, check_batch_header};
    let header = batch_header_value();
    assert_eq!(header, "SbzzP4qhQoo");
    assert!(check_batch_header(Some(&header)).is_ok());
}
