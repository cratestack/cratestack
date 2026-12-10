//! The attacks of `streaming_chain_tests.rs`, in both consumption modes.

use cratestack_core::StreamEnd;
use cratestack_core::rpc::RpcErrorBody;

use super::*;

#[tokio::test]
async fn a_tampered_item_is_never_yielded_verified_and_is_caught_optimistically() {
    let mut frames = good().await;
    frames[1] = vec![9];
    assert_eq!(
        consume(frames.clone(), StreamConsumption::Verified).await,
        [Unverified]
    );
    assert_eq!(consume(frames, OTHER).await, [Item(1), Item(9), Unverified]);
}

#[tokio::test]
async fn a_dropped_item_is_caught_at_the_checkpoint() {
    let mut frames = good().await;
    frames.remove(1);
    assert_eq!(
        consume(frames.clone(), StreamConsumption::Verified).await,
        [Unverified]
    );
    assert_eq!(consume(frames, OTHER).await, [Item(1), Unverified]);
}

#[tokio::test]
async fn a_reordered_pair_is_caught_at_the_checkpoint() {
    let mut frames = good().await;
    frames.swap(0, 1);
    assert_eq!(
        consume(frames.clone(), StreamConsumption::Verified).await,
        [Unverified]
    );
    assert_eq!(consume(frames, OTHER).await, [Item(2), Item(1), Unverified]);
}

#[tokio::test]
async fn an_injected_item_is_caught_at_the_checkpoint() {
    let mut frames = good().await;
    frames.insert(1, vec![7]);
    assert_eq!(
        consume(frames.clone(), StreamConsumption::Verified).await,
        [Unverified]
    );
    assert_eq!(
        consume(frames, OTHER).await,
        [Item(1), Item(7), Item(2), Unverified]
    );
}

#[tokio::test]
async fn truncation_is_incomplete_and_never_a_short_success() {
    let frames = good().await;
    // Without the terminal checkpoint: verified items 1 and 2 stand, the
    // uncovered 3 is held back in Verified and released in Optimistic.
    let cut = frames[..4].to_vec();
    assert_eq!(
        consume(cut.clone(), StreamConsumption::Verified).await,
        [Item(1), Item(2), Incomplete]
    );
    assert_eq!(
        consume(cut, OTHER).await,
        [Item(1), Item(2), Item(3), Incomplete]
    );
    // An empty body, and a body cut inside the terminal checkpoint.
    for mode in BOTH {
        assert_eq!(consume(Vec::new(), mode).await, [Incomplete]);
        let mut half = frames[..4].to_vec();
        half.push(frames[4][..frames[4].len() / 2].to_vec());
        let seen = consume(half, mode).await;
        assert_eq!(seen.last(), Some(&Incomplete), "{mode:?}");
    }
}

#[tokio::test]
async fn the_wrong_key_is_rejected_in_both_modes() {
    for mode in BOTH {
        let seen = consume_with(&client_pinning(&key(2)), good().await, mode).await;
        assert_eq!(seen.last(), Some(&Unverified), "{mode:?}");
        assert!(!seen.contains(&Item(3)) || mode == OTHER, "{mode:?}");
    }
}

#[tokio::test]
async fn a_checkpoint_spliced_from_another_response_is_rejected() {
    let other = frames(2, StreamEnd::Complete).await;
    let mut spliced = good().await;
    spliced[4] = other[4].clone();
    assert_eq!(
        consume(spliced.clone(), StreamConsumption::Verified).await,
        [Item(1), Item(2), Unverified]
    );
    assert_eq!(
        consume(spliced, OTHER).await,
        [Item(1), Item(2), Item(3), Unverified]
    );
}

#[tokio::test]
async fn a_forged_error_item_is_rejected() {
    let mut frames = good().await[..3].to_vec();
    frames.push(vec![
        0xd9, 0xbf, 0x04, 0xa1, 0x64, b'c', b'o', b'd', b'e', 0x60,
    ]);
    for mode in BOTH {
        assert_eq!(
            consume(frames.clone(), mode).await.last(),
            Some(&Unverified),
            "{mode:?}"
        );
    }
}

#[tokio::test]
async fn bytes_after_the_terminal_checkpoint_are_rejected() {
    let mut frames = good().await;
    frames.push(vec![4]);
    for mode in BOTH {
        assert_eq!(
            consume(frames.clone(), mode).await.last(),
            Some(&Unverified),
            "{mode:?}"
        );
    }
}

#[tokio::test]
async fn a_signed_failure_surfaces_after_the_items_it_covers() {
    let body = RpcErrorBody {
        code: "unavailable".to_owned(),
        message: "try later".to_owned(),
        ..RpcErrorBody::default()
    };
    let frames = frames(1, StreamEnd::Failed(body)).await;
    for mode in BOTH {
        assert_eq!(
            consume(frames.clone(), mode).await,
            [Item(1), Item(2), Item(3), Failed]
        );
    }
}

#[tokio::test]
async fn a_stream_fed_a_byte_at_a_time_verifies_the_same() {
    let bytes = good().await.concat();
    let one_by_one: Vec<Vec<u8>> = bytes.iter().map(|byte| vec![*byte]).collect();
    for mode in BOTH {
        assert_eq!(
            consume(one_by_one.clone(), mode).await,
            [Item(1), Item(2), Item(3)]
        );
    }
}
