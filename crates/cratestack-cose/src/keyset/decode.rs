//! COSE_KeySet decoding, strict: exactly what [`encode_cose_keyset`]
//! writes, and nothing else.
//!
//! [`encode_cose_keyset`]: super::encode_cose_keyset

use cratestack_core::CratestackError;

use super::*;
use crate::alg::CoseAlg;
use crate::cbor::read::Reader;
use crate::cbor::write::{MAJOR_ARRAY, MAJOR_MAP};
use crate::error::Reject;
use crate::keys::CoseVerifyKey;

/// Decode a COSE_KeySet into verification keys, in wire order.
///
/// Rejects (with `CratestackError::Validation`) anything not canonical:
/// an unknown or private (`d`, label `-4`) parameter, a `kid` that is not
/// the key's own thumbprint prefix, an `alg` that does not match the key
/// type, an off-curve point, indefinite lengths, trailing bytes, an empty
/// set, or more than [`MAX_KEYSET_KEYS`] keys.
pub fn decode_cose_keyset(bytes: &[u8]) -> Result<Vec<CoseVerifyKey>, CratestackError> {
    parse(bytes).map_err(|_| CratestackError::Validation("invalid COSE key set".to_owned()))
}

fn parse(bytes: &[u8]) -> Result<Vec<CoseVerifyKey>, Reject> {
    let mut reader = Reader::new(bytes);
    let count = reader.expect(MAJOR_ARRAY)?;
    if count == 0 || count > MAX_KEYSET_KEYS as u64 {
        return Err(Reject);
    }
    let keys = (0..count)
        .map(|_| parse_key(&mut reader))
        .collect::<Result<Vec<_>, _>>()?;
    if reader.is_at_end() {
        Ok(keys)
    } else {
        Err(Reject)
    }
}

fn parse_key(reader: &mut Reader<'_>) -> Result<CoseVerifyKey, Reject> {
    let entries = reader.expect(MAJOR_MAP)?;
    label(reader, LABEL_KTY)?;
    let kty = reader.int()?;
    label(reader, LABEL_KID)?;
    let kid = reader.bstr()?;
    label(reader, LABEL_ALG)?;
    let alg = CoseAlg::from_id(reader.int()?).ok_or(Reject)?;
    label(reader, LABEL_CRV)?;
    let crv = reader.int()?;
    label(reader, LABEL_X)?;
    let x = reader.bstr()?;
    let key = match (entries, kty, crv, alg) {
        (5, KTY_OKP, CRV_ED25519, CoseAlg::Ed25519) => {
            let x: [u8; 32] = x.try_into().map_err(|_| Reject)?;
            CoseVerifyKey::ed25519(&x).map_err(|_| Reject)?
        }
        (6, KTY_EC2, CRV_P256, CoseAlg::Esp256) => {
            label(reader, LABEL_Y)?;
            let y = reader.bstr()?;
            if x.len() != 32 || y.len() != 32 {
                return Err(Reject);
            }
            let mut sec1 = vec![0x04];
            sec1.extend_from_slice(x);
            sec1.extend_from_slice(y);
            CoseVerifyKey::p256_sec1(&sec1).map_err(|_| Reject)?
        }
        _ => return Err(Reject),
    };
    if key.kid().as_slice() == kid {
        Ok(key)
    } else {
        Err(Reject)
    }
}

fn label(reader: &mut Reader<'_>, expected: i64) -> Result<(), Reject> {
    if reader.int()? == expected {
        Ok(())
    } else {
        Err(Reject)
    }
}
