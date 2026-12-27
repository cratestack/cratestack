//! Rewriting a `cbor-seq` body item by item.

use axum::body::{Body, Bytes};
use bytes::BytesMut;
use cratestack_codec_cbor::CborCodec;
use cratestack_codec_cbor::compact::cbor_uuids_to_text;
use cratestack_core::compact::{KeyNode, KeyTables};
use cratestack_core::rpc::RPC_STREAM_ERROR_TAG;
use cratestack_core::{CratestackError, MAX_RESPONSE_REBUFFER_BYTES};
use futures_util::StreamExt;
use futures_util::stream::{self, BoxStream};
use minicbor::Decoder;
use std::io;
use std::sync::Arc;

use crate::transport::encode_error_sentinel;

type Source = BoxStream<'static, Result<Bytes, axum::Error>>;

/// `cbor_to_compact`, or `cbor_uuids_to_text`.
type Rewrite = fn(&KeyTables, &KeyNode, &[u8]) -> Result<Vec<u8>, CratestackError>;

struct State {
    source: Source,
    buffer: BytesMut,
    tables: Arc<KeyTables>,
    node: KeyNode,
    rewrite: Rewrite,
    /// The rest of the body is forwarded as it is (malformed framing).
    raw: bool,
    done: bool,
}

/// How the front of a buffer starts.
enum Front {
    /// A whole item of this length; `error` is the tag-48900 item.
    Item { len: usize, error: bool },
    /// Not all of the item has arrived.
    Partial,
    /// Not CBOR.
    Malformed,
}

fn front(buffer: &[u8]) -> Front {
    let mut decoder = Decoder::new(buffer);
    let error = decoder
        .clone()
        .tag()
        .is_ok_and(|tag| tag.as_u64() == RPC_STREAM_ERROR_TAG);
    match decoder.skip() {
        Ok(()) => Front::Item {
            len: decoder.position(),
            error,
        },
        Err(e) if e.is_end_of_input() => Front::Partial,
        Err(_) => Front::Malformed,
    }
}

/// `body` with every item but the in-band error rewritten under `node`.
///
/// `node` is a list when the op answers a list and the client asked for it as
/// a sequence: then one item is an element. Its fields leave with their names,
/// also under the compact type, because that is what every client of these
/// sequences reads. Only the texts of an older contract are written in it.
pub(super) fn rewrite_sequence(
    body: Body,
    tables: Arc<KeyTables>,
    node: KeyNode,
    rewrite: Rewrite,
) -> Body {
    let (node, rewrite) = match node {
        KeyNode::List(item) => (*item, cbor_uuids_to_text as Rewrite),
        node => (node, rewrite),
    };
    let state = State {
        source: body.into_data_stream().boxed(),
        buffer: BytesMut::new(),
        tables,
        node,
        rewrite,
        raw: false,
        done: false,
    };
    Body::from_stream(stream::unfold(state, next))
}

async fn next(mut state: State) -> Option<(Result<Bytes, io::Error>, State)> {
    loop {
        if state.done {
            return None;
        }
        if state.raw {
            return match state.source.next().await {
                Some(Ok(chunk)) => Some((Ok(chunk), state)),
                Some(Err(e)) => Some((Err(io::Error::other(e)), state)),
                None => None,
            };
        }
        match front(&state.buffer) {
            Front::Item { len, error } => {
                let item = state.buffer.split_to(len);
                let out = if error {
                    item.freeze()
                } else {
                    match (state.rewrite)(&state.tables, &state.node, &item) {
                        Ok(compact) => Bytes::from(compact),
                        Err(_) => {
                            state.done = true;
                            Bytes::from(encode_error_sentinel(
                                &CborCodec,
                                &CratestackError::Internal("rewrite the stream item".to_owned()),
                            ))
                        }
                    }
                };
                return Some((Ok(out), state));
            }
            Front::Malformed => {
                state.raw = true;
                let rest = state.buffer.split().freeze();
                return Some((Ok(rest), state));
            }
            Front::Partial => match state.source.next().await {
                Some(Ok(chunk)) => {
                    state.buffer.extend_from_slice(&chunk);
                    if state.buffer.len() > MAX_RESPONSE_REBUFFER_BYTES {
                        state.done = true;
                        let error = io::Error::other("stream item exceeds the response bound");
                        return Some((Err(error), state));
                    }
                }
                Some(Err(e)) => {
                    state.done = true;
                    return Some((Err(io::Error::other(e)), state));
                }
                None => {
                    state.done = true;
                    let rest = state.buffer.split().freeze();
                    return (!rest.is_empty()).then_some((Ok(rest), state));
                }
            },
        }
    }
}
