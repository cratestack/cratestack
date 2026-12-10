//! A signed subscription read as a chain, from the generated Rust client
//! (cratestack#1020), instantiated once per transport. The unmarked
//! subscription `plain` is the one a signing client could not open before:
//! its cbor-seq frames are bare, a signed checkpoint covers them, and a hop
//! that cuts, shuffles or forges them is caught in both consumption modes.
//!
//! With `to: 3` the frames are `0 ready, 1 checkpoint, 2 tick 3, 3 tick 2,
//! 4 tick 1, 5 end, 6 terminal checkpoint`.

/// `$app` is the transport's test app (`rpc_app`, `rest_app`).
#[macro_export]
macro_rules! client_stream_chain_cases {
    ($app:ident) => {
        mod stream_chain_cases {
            use std::sync::atomic::Ordering;

            use cratestack_client_rust::StreamConsumption::{self, Optimistic, Verified};
            use cratestack_client_rust::{EnvelopeError, SubscriptionTransport};

            use super::$app;
            use $crate::cose_client_stream_support::Fail;
            use $crate::cose_client_support::{Kind, Tamper, proxy};

            const LIFE: std::time::Duration = std::time::Duration::from_secs(3600);
            const CHAIN: &str = "application/vnd.cratestack.cose-seq+cbor-seq";

            /// How a read ended, in the terms these tests compare.
            #[derive(Debug, PartialEq, Eq)]
            enum End {
                Clean,
                Unverified,
                Incomplete,
                Unsigned(u16),
                Other(String),
            }

            /// What the generated client saw of `plain` (`to: 3`) through a
            /// proxy that applies `tamper`: its ticks, and how it ended.
            async fn read(
                tamper: Tamper,
                transport: SubscriptionTransport,
                mode: StreamConsumption,
            ) -> (Vec<i64>, End, usize) {
                #[allow(deprecated)]
                let _ = rustls::crypto::ring::default_provider().install_default();
                let (upstream, hits) = $app::server(true, LIFE).await;
                let proxy = proxy(upstream).await;
                proxy.tamper(tamper);
                let client = $app::client_consuming(proxy.addr, transport, mode);
                let drained = match $app::plain_ticks(&client, 3).await {
                    Ok(drained) => drained,
                    Err(Fail::Envelope(EnvelopeError::Unsigned { status })) => {
                        return (vec![], End::Unsigned(status), hits.load(Ordering::SeqCst));
                    }
                    Err(other) => {
                        let end = End::Other(format!("{other:?}"));
                        return (vec![], end, hits.load(Ordering::SeqCst));
                    }
                };
                let end = match drained.ended {
                    None => End::Clean,
                    Some(Fail::Envelope(EnvelopeError::Unverified)) => End::Unverified,
                    Some(Fail::Envelope(EnvelopeError::StreamIncomplete)) => End::Incomplete,
                    Some(other) => End::Other(format!("{other:?}")),
                };
                (drained.ticks, end, hits.load(Ordering::SeqCst))
            }

            async fn through(tamper: Tamper, mode: StreamConsumption) -> (Vec<i64>, End) {
                let (ticks, end, _) = read(tamper, SubscriptionTransport::CborSeq, mode).await;
                (ticks, end)
            }

            #[tokio::test]
            async fn an_unmarked_subscription_streams_signed_in_both_modes() {
                for transport in [SubscriptionTransport::Auto, SubscriptionTransport::CborSeq] {
                    for mode in [Verified, Optimistic] {
                        let (ticks, end, hits) = read(Tamper::Pass, transport, mode).await;
                        let at = format!("{transport:?} {mode:?}");
                        assert_eq!((ticks, end), (vec![3, 2, 1], End::Clean), "{at}");
                        assert_eq!(hits, 1, "{at}");
                    }
                }
            }

            #[tokio::test]
            async fn the_open_asks_for_a_chain() {
                let (upstream, _) = $app::server(true, LIFE).await;
                let proxy = proxy(upstream).await;
                let client = $app::client(proxy.addr, SubscriptionTransport::Auto);
                $app::plain_ticks(&client, 3).await.expect("an open");
                let sent = proxy.captured();
                let accept = sent[0]
                    .headers
                    .iter()
                    .find(|(name, _)| name == "accept")
                    .map(|(_, value)| value.as_str())
                    .expect("an Accept");
                assert!(accept.starts_with(CHAIN), "{accept}");
            }

            #[tokio::test]
            async fn reordered_events_are_rejected_in_both_modes() {
                let swap = Tamper::Frames(|mut frames| {
                    frames.swap(2, 3);
                    frames
                });
                assert_eq!(
                    through(swap.clone(), Verified).await,
                    (vec![], End::Unverified)
                );
                assert_eq!(
                    through(swap, Optimistic).await,
                    (vec![2, 3, 1], End::Unverified)
                );
            }

            #[tokio::test]
            async fn a_dropped_event_is_rejected_in_both_modes() {
                let drop = Tamper::Frames(|mut frames| {
                    frames.remove(3);
                    frames
                });
                assert_eq!(
                    through(drop.clone(), Verified).await,
                    (vec![], End::Unverified)
                );
                assert_eq!(
                    through(drop, Optimistic).await,
                    (vec![3, 1], End::Unverified)
                );
            }

            #[tokio::test]
            async fn an_injected_event_is_rejected_in_both_modes() {
                let inject = Tamper::Frames(|mut frames| {
                    frames.insert(3, frames[2].clone());
                    frames
                });
                assert_eq!(
                    through(inject.clone(), Verified).await,
                    (vec![], End::Unverified)
                );
                assert_eq!(
                    through(inject, Optimistic).await,
                    (vec![3, 3, 2, 1], End::Unverified)
                );
            }

            #[tokio::test]
            async fn a_tampered_event_is_rejected_in_both_modes() {
                let tamper = Tamper::Frames(|mut frames| {
                    frames[3] = frames[2].clone();
                    frames
                });
                assert_eq!(
                    through(tamper.clone(), Verified).await,
                    (vec![], End::Unverified)
                );
                assert_eq!(
                    through(tamper, Optimistic).await,
                    (vec![3, 3, 1], End::Unverified)
                );
            }

            /// A truncated subscription is never a clean end, even when the
            /// cut lands right after its own `end` frame.
            #[tokio::test]
            async fn a_truncated_subscription_is_incomplete_in_both_modes() {
                let no_terminal = Tamper::Frames(|mut frames| {
                    frames.pop();
                    frames
                });
                assert_eq!(
                    through(no_terminal.clone(), Verified).await,
                    (vec![], End::Incomplete)
                );
                // The events were released and then disowned by the end.
                assert_eq!(
                    through(no_terminal, Optimistic).await,
                    (vec![3, 2, 1], End::Incomplete)
                );
                let after_ready = Tamper::Frames(|frames| frames[..2].to_vec());
                for mode in [Verified, Optimistic] {
                    let (ticks, end) = through(after_ready.clone(), mode).await;
                    assert_eq!((ticks, end), (vec![], End::Incomplete), "{mode:?}");
                }
                let half = Tamper::Frames(|mut frames| {
                    let last = frames.pop().expect("a terminal");
                    frames.push(last[..last.len() / 2].to_vec());
                    frames
                });
                for mode in [Verified, Optimistic] {
                    assert_eq!(through(half.clone(), mode).await.1, End::Incomplete);
                }
            }

            /// Time-based checkpoints: a source that ticks every 100 ms is 64
            /// items from its first checkpoint after 6.4 s, but the 2 s
            /// interval releases the first tick to a `Verified` reader long
            /// before, and the open itself (the `ready` frame) does not wait
            /// for the interval at all.
            #[tokio::test]
            async fn the_interval_releases_a_verified_tick_before_the_item_cadence() {
                let (upstream, _) = $app::server(true, LIFE).await;
                let client =
                    $app::client_consuming(upstream, SubscriptionTransport::CborSeq, Verified);
                let opening = std::time::Instant::now();
                let (_, waited) = $app::plain_first_tick(&client, -1).await.expect("a tick");
                assert!(
                    opening.elapsed() < std::time::Duration::from_millis(1500) + waited,
                    "the open waited out the interval: {:?}",
                    opening.elapsed()
                );
                assert!(
                    waited >= std::time::Duration::from_millis(1500),
                    "released before any checkpoint covered it: {waited:?}"
                );
                assert!(
                    waited < std::time::Duration::from_millis(4500),
                    "the interval did not checkpoint: {waited:?}"
                );
            }

            /// A hop that removes the signing leaves plain cbor-seq: that is
            /// `Unsigned`, never read as frames.
            #[tokio::test]
            async fn a_chain_downgraded_to_plain_cbor_seq_is_unsigned() {
                let (ticks, end, _) = read(
                    Tamper::ContentType("application/cbor-seq"),
                    SubscriptionTransport::CborSeq,
                    Verified,
                )
                .await;
                assert_eq!((ticks, end), (vec![], End::Unsigned(200)));
            }

            /// A Mac0 holder could forge the chain, so it is refused locally.
            #[tokio::test]
            async fn a_mac0_client_refuses_an_unmarked_subscription_with_nothing_sent() {
                let (upstream, hits) = $app::server(true, LIFE).await;
                let proxy = proxy(upstream).await;
                for transport in [SubscriptionTransport::Auto, SubscriptionTransport::CborSeq] {
                    let client = $app::client_of(proxy.addr, Kind::Mac0, transport, Verified);
                    assert!(
                        matches!(
                            $app::plain_ticks(&client, 3).await,
                            Err(Fail::Envelope(EnvelopeError::StreamsUnsupported))
                        ),
                        "{transport:?}"
                    );
                }
                assert!(proxy.captured().is_empty(), "sent");
                assert_eq!(hits.load(Ordering::SeqCst), 0);
            }

            /// A marked subscription stays what its schema said: unsigned.
            #[tokio::test]
            async fn a_marked_subscription_stays_unsigned_frames() {
                let (upstream, _) = $app::server(true, LIFE).await;
                let proxy = proxy(upstream).await;
                let client = $app::client(proxy.addr, SubscriptionTransport::Auto);
                let drained = $app::hinted_ticks(&client, 3).await.expect("an open");
                assert_eq!(drained.ticks, [3, 2, 1]);
                let sent = proxy.captured();
                let accept = sent[0]
                    .headers
                    .iter()
                    .find(|(name, _)| name == "accept")
                    .map(|(_, value)| value.as_str())
                    .expect("an Accept");
                assert!(accept.starts_with("application/cbor-seq, "), "{accept}");
            }
        }
    };
}
