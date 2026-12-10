//! COSE_KeySet encoding (public keys only).

use cratestack_core::CratestackError;

use super::*;
use crate::cbor::write::{self, MAJOR_ARRAY, MAJOR_MAP};
use crate::keys::CoseVerifyKey;

/// Encode `keys` as a COSE_KeySet: an array of COSE_Key maps in the given
/// order (list the current key first, then those kept for rotation).
///
/// Fails with `CratestackError::Validation` for an empty or oversized set
/// and for an HMAC key, whose secret is its signing key.
pub fn encode_cose_keyset(keys: &[CoseVerifyKey]) -> Result<Vec<u8>, CratestackError> {
    if keys.is_empty() || keys.len() > MAX_KEYSET_KEYS {
        return Err(invalid("a key set holds 1 to 32 keys"));
    }
    let mut out = Vec::new();
    write::head(&mut out, MAJOR_ARRAY, write::len_arg(keys.len()));
    for key in keys {
        encode_key(&mut out, key)?;
    }
    Ok(out)
}

fn encode_key(out: &mut Vec<u8>, key: &CoseVerifyKey) -> Result<(), CratestackError> {
    if let Some(x) = key.ed25519_bytes() {
        header(out, 5, KTY_OKP, key);
        write::int(out, LABEL_CRV);
        write::int(out, CRV_ED25519);
        write::int(out, LABEL_X);
        write::bstr(out, &x);
        return Ok(());
    }
    if let Some(point) = key.p256_sec1_uncompressed() {
        header(out, 6, KTY_EC2, key);
        write::int(out, LABEL_CRV);
        write::int(out, CRV_P256);
        write::int(out, LABEL_X);
        write::bstr(out, &point[1..33]);
        write::int(out, LABEL_Y);
        write::bstr(out, &point[33..65]);
        return Ok(());
    }
    Err(invalid("only public signature keys can be published"))
}

/// `{1: kty, 2: kid, 3: alg`, the first three entries of every key. The
/// order is the deterministic one (RFC 8949 §4.2.1): `1`, `2`, `3`, then
/// `-1`, `-2`, `-3`.
fn header(out: &mut Vec<u8>, entries: u64, kty: i64, key: &CoseVerifyKey) {
    write::head(out, MAJOR_MAP, entries);
    write::int(out, LABEL_KTY);
    write::int(out, kty);
    write::int(out, LABEL_KID);
    write::bstr(out, &key.kid());
    write::int(out, LABEL_ALG);
    write::int(out, key.alg().id());
}

fn invalid(message: &str) -> CratestackError {
    CratestackError::Validation(message.to_owned())
}
