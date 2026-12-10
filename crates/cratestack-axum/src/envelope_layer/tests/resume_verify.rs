//! The client-side verifier of the resume tests: hashes every item as
//! received and opens every checkpoint under the response binding.

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use bytes::Bytes;
use cratestack_core::{RequestDigest, ResponseBinding};
use cratestack_cose::external_aad;
use minicbor::Decoder;
use sha2::{Digest, Sha256};

use super::chain_support::Surface;
use super::chain_verify::frames;
use super::resume_support::{Ask, client};

/// The `Cratestack-Resume` value for a checkpoint frame.
pub fn header_of(checkpoint: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(checkpoint)
}

#[derive(Debug, Clone)]
pub struct Cp {
    pub seq: u64,
    pub hash: [u8; 32],
    pub resume: bool,
    pub terminal: bool,
    pub frame: Vec<u8>,
}

#[derive(Debug)]
pub struct Verified {
    pub items: Vec<Vec<u8>>,
    pub checkpoints: Vec<Cp>,
}

/// Verify a body as a client would, continuing from `start` (`seq`, `h_seq`)
/// when the stream resumed one, else from `h0`. Every item is hashed as
/// received, every checkpoint verified under this response's binding.
pub async fn verify(
    body: &[u8],
    ask: &Ask<'_>,
    surface: Surface,
    digest: RequestDigest,
    start: Option<(u64, [u8; 32])>,
) -> Result<Verified, String> {
    let call = ask.call(surface);
    let bind = call.binding(Some(ResponseBinding {
        request: digest,
        status: 200,
    }));
    let (mut count, mut hash) =
        start.unwrap_or_else(|| (0, Sha256::digest(external_aad(&bind).expect("aad")).into()));
    let (mut items, mut checkpoints) = (Vec::new(), Vec::new());
    for frame in frames(body) {
        if !frame.starts_with(&[0xd9, 0xbf, 0x05]) {
            hash = Sha256::new()
                .chain_update(hash)
                .chain_update(&frame)
                .finalize()
                .into();
            count += 1;
            items.push(frame);
            continue;
        }
        let opened = client(ask.who)
            .open_response(Bytes::copy_from_slice(&frame[3..]), &bind)
            .await
            .map_err(|error| format!("bad signature: {error}"))?;
        let mut payload = Decoder::new(&opened.payload);
        let len = payload.array().ok().flatten().ok_or("not an array")?;
        let seq = payload.u64().map_err(|e| e.to_string())?;
        let covers: [u8; 32] = payload
            .bytes()
            .map_err(|e| e.to_string())?
            .try_into()
            .map_err(|_| "hash")?;
        if seq != count || covers != hash {
            return Err("chain mismatch".to_owned());
        }
        let third = (len == 3).then(|| payload.datatype().expect("type"));
        let terminal = matches!(
            third,
            Some(minicbor::data::Type::Bool | minicbor::data::Type::Map)
        );
        let resume = matches!(third, Some(minicbor::data::Type::Bytes));
        checkpoints.push(Cp {
            seq,
            hash: covers,
            resume,
            terminal,
            frame,
        });
    }
    match checkpoints.last() {
        Some(last) if last.terminal => Ok(Verified { items, checkpoints }),
        _ => Err("incomplete".to_owned()),
    }
}
