use super::*;

#[test]
fn only_the_leading_tag_decides() {
    assert_eq!(
        StreamFrameKind::of(&[0xd9, 0xbf, 0x05, 0xd2, 0x84]),
        StreamFrameKind::Checkpoint
    );
    assert_eq!(
        StreamFrameKind::of(&[0xd9, 0xbf, 0x04, 0xa0]),
        StreamFrameKind::Error
    );
}

#[test]
fn an_item_that_is_a_cose_sign1_is_an_item() {
    // Tag 18 (COSE_Sign1) is not tag 48901.
    assert_eq!(
        StreamFrameKind::of(&[0xd2, 0x84, 0x40, 0xa0, 0x40, 0x40]),
        StreamFrameKind::Item
    );
    assert_eq!(StreamFrameKind::of(&[0x01]), StreamFrameKind::Item);
    assert_eq!(StreamFrameKind::of(&[]), StreamFrameKind::Item);
    // A neighbouring tag and a nested checkpoint are items too.
    assert_eq!(
        StreamFrameKind::of(&[0xd9, 0xbf, 0x06, 0x00]),
        StreamFrameKind::Item
    );
    assert_eq!(
        StreamFrameKind::of(&[0x81, 0xd9, 0xbf, 0x05, 0x00]),
        StreamFrameKind::Item
    );
}

#[test]
fn a_checkpoint_body_is_what_follows_the_tag() {
    assert_eq!(
        checkpoint_body(&[0xd9, 0xbf, 0x05, 0xd2]),
        Some(&[0xd2][..])
    );
    assert_eq!(checkpoint_body(&[0xd9, 0xbf, 0x04, 0xa0]), None);
}
