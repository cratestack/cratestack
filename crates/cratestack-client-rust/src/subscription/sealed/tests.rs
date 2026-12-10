use super::{Reading, choose};
use crate::envelope_error::EnvelopeError;
use crate::subscription::{FramesMode, SubscriptionTransport};

const RPC: &str = "subscribe/procedure.pulse";
const REST: &str = "/$procs/pulse";
const UNSIGNED: Option<FramesMode> = Some(FramesMode::Unsigned);

fn refused(result: Result<Reading, EnvelopeError>) -> bool {
    matches!(result, Err(EnvelopeError::StreamsUnsupported))
}

#[test]
fn a_marked_subscription_is_read_as_unsigned_frames_whatever_the_envelope_can_sign() {
    for can_chain in [true, false] {
        for transport in [SubscriptionTransport::Auto, SubscriptionTransport::CborSeq] {
            let read = choose(transport, UNSIGNED, RPC, false, can_chain);
            assert!(matches!(read, Ok(Reading::CborSeq)), "{can_chain}");
        }
        let sse = choose(SubscriptionTransport::Sse, UNSIGNED, RPC, false, can_chain);
        assert!(matches!(sse, Ok(Reading::Sse)));
    }
}

#[test]
fn an_unmarked_subscription_is_a_chain_on_the_binary_binding() {
    for transport in [SubscriptionTransport::Auto, SubscriptionTransport::CborSeq] {
        assert!(matches!(
            choose(transport, None, RPC, false, true),
            Ok(Reading::Chain)
        ));
    }
}

#[test]
fn an_unmarked_subscription_is_refused_when_nothing_can_sign_it() {
    // Mac0 (or a JSON codec) cannot sign a chain, and SSE is never signed.
    for transport in [SubscriptionTransport::Auto, SubscriptionTransport::CborSeq] {
        assert!(refused(choose(transport, None, RPC, false, false)));
    }
    for can_chain in [true, false] {
        let sse = choose(SubscriptionTransport::Sse, None, RPC, false, can_chain);
        assert!(refused(sse), "{can_chain}");
    }
}

#[test]
fn a_socket_pin_is_refused_and_auto_never_falls_back_to_one() {
    for transport in [
        SubscriptionTransport::WebSocket,
        SubscriptionTransport::WebTransport,
    ] {
        for frames in [UNSIGNED, None] {
            assert!(refused(choose(transport, frames, RPC, false, true)));
        }
    }
}

#[test]
fn a_rest_route_is_refused_on_wasm32_only() {
    // A REST open is a `GET` with a body, which `fetch` refuses.
    for frames in [UNSIGNED, None] {
        let auto = SubscriptionTransport::Auto;
        assert!(refused(choose(auto, frames, REST, true, true)));
        assert!(choose(auto, frames, REST, false, true).is_ok());
        assert!(choose(auto, frames, RPC, true, true).is_ok());
    }
}
