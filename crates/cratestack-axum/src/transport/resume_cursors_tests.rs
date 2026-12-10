use super::resume_cursors_for;

#[derive(serde::Deserialize)]
struct Row {
    n: i64,
}

fn cursor(row: &Row) -> Option<Vec<u8>> {
    (row.n >= 0).then(|| row.n.to_be_bytes().to_vec())
}

fn cbor(value: &impl serde::Serialize) -> Vec<u8> {
    minicbor_serde::to_vec(value).expect("encodes")
}

#[test]
fn the_cursor_is_read_off_the_decoded_item() {
    let cursors = resume_cursors_for::<Row>(cursor);
    let item = cbor(&serde_json::json!({ "n": 7 }));
    assert_eq!(
        cursors.cursor_of(&item).as_deref(),
        Some(&7i64.to_be_bytes()[..])
    );
}

#[test]
fn an_item_without_a_cursor_or_that_does_not_decode_has_none() {
    let cursors = resume_cursors_for::<Row>(cursor);
    assert!(
        cursors
            .cursor_of(&cbor(&serde_json::json!({ "n": -1 })))
            .is_none()
    );
    assert!(cursors.cursor_of(&cbor(&"not a row")).is_none());
    assert!(cursors.cursor_of(&[0xff]).is_none());
}
