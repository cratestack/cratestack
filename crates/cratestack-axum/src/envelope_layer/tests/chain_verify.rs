//! A chain verifier written from ADR 0006 §6's formulas alone (the real one
//! is cratestack#1009): the whole `Verified` consumption of a body, and the
//! framing helper the attack tests cut and shuffle with.

use bytes::Bytes;
use cratestack_core::{RequestDigest, ResponseBinding};
use cratestack_cose::{CoseEnvelope, external_aad};
use http::StatusCode;
use minicbor::Decoder;
use minicbor::data::Type;
use sha2::{Digest, Sha256};

use super::support::*;

#[derive(Debug, PartialEq)]
pub enum Fail {
    Incomplete,
    ChainMismatch,
    BadSignature,
    UnsignedError,
    Trailing,
    Malformed,
}

#[derive(Debug, PartialEq)]
pub enum End {
    Complete,
    Failed(String),
}

#[derive(Debug)]
pub struct Opened {
    pub items: Vec<Vec<u8>>,
    pub checkpoints: usize,
    pub end: End,
}

/// Verify a whole body: `Verified` consumption, ADR 0006 §6.
pub async fn verify(
    body: &[u8],
    call: &Call,
    request: RequestDigest,
    status: StatusCode,
    client: &CoseEnvelope,
) -> Result<Opened, Fail> {
    let bind = call.binding(Some(ResponseBinding {
        request,
        status: status.as_u16(),
    }));
    let mut hash: [u8; 32] = Sha256::digest(external_aad(&bind).expect("aad")).into();
    let (mut items, mut checkpoints, mut rest) = (Vec::new(), 0, body);
    while !rest.is_empty() {
        let mut decoder = Decoder::new(rest);
        decoder.skip().map_err(|_| Fail::Malformed)?;
        let (frame, after) = rest.split_at(decoder.position());
        rest = after;
        let mut head = Decoder::new(frame);
        let tag = matches!(head.datatype(), Ok(Type::Tag))
            .then(|| head.tag().map(|tag| tag.as_u64()).ok())
            .flatten();
        match tag {
            Some(48900) => return Err(Fail::UnsignedError),
            Some(48901) => {
                let signed = Bytes::copy_from_slice(&frame[head.position()..]);
                let opened = client
                    .open_response(signed, &bind)
                    .await
                    .map_err(|_| Fail::BadSignature)?;
                let (seq, covers, end) = parse(&opened.payload)?;
                if seq != items.len() as u64 || covers != hash {
                    return Err(Fail::ChainMismatch);
                }
                checkpoints += 1;
                if let Some(end) = end {
                    return match rest.is_empty() {
                        true => Ok(Opened {
                            items,
                            checkpoints,
                            end,
                        }),
                        false => Err(Fail::Trailing),
                    };
                }
            }
            _ => {
                hash = Sha256::new()
                    .chain_update(hash)
                    .chain_update(frame)
                    .finalize()
                    .into();
                items.push(frame.to_vec());
            }
        }
    }
    Err(Fail::Incomplete)
}

fn parse(payload: &[u8]) -> Result<(u64, [u8; 32], Option<End>), Fail> {
    let mut decoder = Decoder::new(payload);
    let len = decoder
        .array()
        .map_err(|_| Fail::Malformed)?
        .ok_or(Fail::Malformed)?;
    let seq = decoder.u64().map_err(|_| Fail::Malformed)?;
    let hash: [u8; 32] = decoder
        .bytes()
        .ok()
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or(Fail::Malformed)?;
    let end = match (len, decoder.datatype()) {
        (2, _) => None,
        (3, Ok(Type::Bool)) => Some(End::Complete),
        (3, Ok(Type::Map)) => {
            let body: serde_json::Value =
                minicbor_serde::from_slice(&payload[decoder.position()..])
                    .map_err(|_| Fail::Malformed)?;
            Some(End::Failed(body["code"].as_str().unwrap_or("").to_owned()))
        }
        _ => return Err(Fail::Malformed),
    };
    Ok((seq, hash, end))
}

/// Split a body into its frames, for the tests that cut and shuffle them.
pub fn frames(body: &[u8]) -> Vec<Vec<u8>> {
    let mut rest = body;
    let mut out = Vec::new();
    while !rest.is_empty() {
        let mut decoder = Decoder::new(rest);
        decoder.skip().expect("a CBOR frame");
        let (frame, after) = rest.split_at(decoder.position());
        out.push(frame.to_vec());
        rest = after;
    }
    out
}
