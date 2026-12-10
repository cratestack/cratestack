use std::sync::Arc;

use super::*;

const KID: &[u8] = b"kid-aaaa";

#[tokio::test]
async fn in_order_counters_are_accepted() {
    let store = InMemoryReplayWindowStore::default();
    for counter in 1..=200 {
        assert_eq!(
            store.accept(KID, counter).await.unwrap(),
            ReplayVerdict::Accepted
        );
    }
}

#[tokio::test]
async fn a_reused_counter_is_a_replay() {
    let store = InMemoryReplayWindowStore::default();
    assert!(store.accept(KID, 5).await.unwrap().is_accepted());
    assert_eq!(store.accept(KID, 5).await.unwrap(), ReplayVerdict::Replay);
    // Still a replay once newer counters have moved the window on.
    assert!(store.accept(KID, 9).await.unwrap().is_accepted());
    assert_eq!(store.accept(KID, 5).await.unwrap(), ReplayVerdict::Replay);
}

#[tokio::test]
async fn at_or_below_the_floor_is_too_old() {
    let store = InMemoryReplayWindowStore::new(64).unwrap();
    assert!(store.accept(KID, 1000).await.unwrap().is_accepted());
    // The window is 937..=1000; 936 is the first refused counter.
    assert_eq!(store.accept(KID, 936).await.unwrap(), ReplayVerdict::TooOld);
    assert_eq!(store.accept(KID, 1).await.unwrap(), ReplayVerdict::TooOld);
    assert!(store.accept(KID, 937).await.unwrap().is_accepted());
    assert_eq!(store.accept(KID, 937).await.unwrap(), ReplayVerdict::Replay);
}

#[tokio::test]
async fn out_of_order_inside_the_window_is_accepted_once() {
    let store = InMemoryReplayWindowStore::default();
    for counter in [10, 7, 9, 8, 12, 11] {
        assert!(store.accept(KID, counter).await.unwrap().is_accepted());
    }
    for counter in [7, 8, 9, 10, 11, 12] {
        assert_eq!(
            store.accept(KID, counter).await.unwrap(),
            ReplayVerdict::Replay
        );
    }
}

#[tokio::test]
async fn a_big_jump_clears_the_old_bits() {
    let store = InMemoryReplayWindowStore::new(256).unwrap();
    assert!(store.accept(KID, 5).await.unwrap().is_accepted());
    // 5 and 261 share a ring slot: the jump must not leave 5's bit behind.
    assert!(store.accept(KID, 261).await.unwrap().is_accepted());
    assert_eq!(store.accept(KID, 261).await.unwrap(), ReplayVerdict::Replay);
    assert!(store.accept(KID, 6).await.unwrap().is_accepted());
    assert_eq!(store.accept(KID, 5).await.unwrap(), ReplayVerdict::TooOld);
}

#[tokio::test]
async fn a_small_jump_clears_only_the_slots_it_passes() {
    let store = InMemoryReplayWindowStore::new(256).unwrap();
    assert!(store.accept(KID, 300).await.unwrap().is_accepted());
    assert!(store.accept(KID, 100).await.unwrap().is_accepted());
    // 100 and 356 share a slot; advancing to 356 must free it for 356.
    assert!(store.accept(KID, 356).await.unwrap().is_accepted());
    assert_eq!(store.accept(KID, 100).await.unwrap(), ReplayVerdict::TooOld);
}

/// 50 and 306 share a ring slot. 50 is still inside the window at 300, so
/// its bit stays; advancing to 310 must clear the slots it passes (301..=310)
/// or 306 would read as a replay of 50.
#[tokio::test]
async fn advancing_frees_slots_whose_old_counter_is_still_in_the_window() {
    let store = InMemoryReplayWindowStore::new(256).unwrap();
    assert!(store.accept(KID, 50).await.unwrap().is_accepted());
    assert!(store.accept(KID, 300).await.unwrap().is_accepted());
    assert!(store.accept(KID, 310).await.unwrap().is_accepted());
    assert!(store.accept(KID, 306).await.unwrap().is_accepted());
    assert_eq!(store.accept(KID, 50).await.unwrap(), ReplayVerdict::TooOld);
}

#[tokio::test]
async fn kids_are_independent() {
    let store = InMemoryReplayWindowStore::default();
    assert!(store.accept(b"one", 3).await.unwrap().is_accepted());
    assert!(store.accept(b"two", 3).await.unwrap().is_accepted());
    assert_eq!(
        store.accept(b"one", 3).await.unwrap(),
        ReplayVerdict::Replay
    );
}

#[tokio::test]
async fn counter_extremes_are_handled() {
    let store = InMemoryReplayWindowStore::default();
    assert!(store.accept(KID, 0).await.unwrap().is_accepted());
    assert_eq!(store.accept(KID, 0).await.unwrap(), ReplayVerdict::Replay);
    assert!(store.accept(KID, u32::MAX).await.unwrap().is_accepted());
    assert_eq!(
        store.accept(KID, u32::MAX).await.unwrap(),
        ReplayVerdict::Replay
    );
    assert_eq!(store.accept(KID, 0).await.unwrap(), ReplayVerdict::TooOld);
}

#[test]
fn window_size_is_validated() {
    assert!(InMemoryReplayWindowStore::new(0).is_err());
    assert!(InMemoryReplayWindowStore::new(257).is_err());
    assert!(InMemoryReplayWindowStore::new(1).is_ok());
    assert!(InMemoryReplayWindowStore::new(256).is_ok());
}

/// Many tasks submit the same counter: exactly one wins, the rest replay.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_submissions_of_one_counter_have_one_winner() {
    let store = Arc::new(InMemoryReplayWindowStore::default());
    for counter in [1u32, 2, 77] {
        let tasks: Vec<_> = (0..64)
            .map(|_| {
                let store = Arc::clone(&store);
                tokio::spawn(async move { store.accept(KID, counter).await.unwrap() })
            })
            .collect();
        let mut accepted = 0;
        for task in tasks {
            match task.await.unwrap() {
                ReplayVerdict::Accepted => accepted += 1,
                ReplayVerdict::Replay => {}
                ReplayVerdict::TooOld => panic!("unexpected TooOld for {counter}"),
            }
        }
        assert_eq!(accepted, 1, "counter {counter}");
    }
}
