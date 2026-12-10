//! Reading a `Cratestack-Resume` checkpoint **before** it is verified: just
//! enough to rebuild the AAD it was signed under (see `resume`). Nothing
//! here is trusted until the signature over `payload` holds.

use cratestack_core::RequestKind;
use cratestack_core::rpc::RPC_STREAM_CHECKPOINT_TAG;

use crate::alg::CoseMode;
use crate::cbor::read::Reader;
use crate::cbor::write::{self, MAJOR_ARRAY, MAJOR_TAG};
use crate::error::Reject;
use crate::{header, wire};

/// A checkpoint's parts, **not yet verified**: used to rebuild the AAD, and
/// trusted only after the signature over `payload` holds.
pub(super) struct Claimed<'a> {
    pub(super) alg: crate::alg::CoseAlg,
    pub(super) protected: &'a [u8],
    pub(super) payload: &'a [u8],
    pub(super) signature: &'a [u8],
    pub(super) seq: u64,
    pub(super) hash: [u8; 32],
    pub(super) kind: RequestKind,
    pub(super) digest: [u8; 32],
    pub(super) status: u16,
    pub(super) opaque: &'a [u8],
}

pub(super) fn claims(mode: CoseMode, checkpoint: &[u8]) -> Result<Claimed<'_>, Reject> {
    let mut tag = Vec::with_capacity(3);
    write::head(&mut tag, MAJOR_TAG, RPC_STREAM_CHECKPOINT_TAG);
    let body = checkpoint.strip_prefix(tag.as_slice()).ok_or(Reject)?;
    let parts = wire::parse(mode, body)?;
    let protected = &body[parts.protected];
    let header = header::parse(protected)?;
    if header.claims.is_some() {
        return Err(Reject);
    }
    let payload = &body[parts.payload];
    let mut outer = Reader::new(payload);
    if outer.expect(MAJOR_ARRAY)? != 3 {
        return Err(Reject);
    }
    let seq = outer.uint()?;
    let hash: [u8; 32] = outer.bstr()?.try_into().map_err(|_| Reject)?;
    let token = outer.bstr()?;
    if !outer.is_at_end() {
        return Err(Reject);
    }
    let mut inner = Reader::new(token);
    if inner.expect(MAJOR_ARRAY)? != 4 {
        return Err(Reject);
    }
    let kind = match inner.uint()? {
        0 => RequestKind::Unsigned,
        1 => RequestKind::Signed,
        _ => return Err(Reject),
    };
    let digest: [u8; 32] = inner.bstr()?.try_into().map_err(|_| Reject)?;
    let status = u16::try_from(inner.uint()?).map_err(|_| Reject)?;
    let opaque = inner.bstr()?;
    if !inner.is_at_end() {
        return Err(Reject);
    }
    Ok(Claimed {
        alg: header.alg,
        protected,
        payload,
        signature: &body[parts.signature],
        seq,
        hash,
        kind,
        digest,
        status,
        opaque,
    })
}
