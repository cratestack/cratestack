//! What both seal paths share: the binding checks, the AAD, the protected
//! header, and the signature over the to-be-signed structure.

use cratestack_core::{Binding, CratestackError};

use crate::aad;
use crate::alg::CoseAlg;
use crate::envelope::Inner;
use crate::error::{backend, misuse};
use crate::header;
use crate::keys::esp256_low_s;
use crate::tbs::Tbs;

/// What sealing computes before the payload is known: the signer's
/// algorithm, the binding's AAD and the protected header.
pub(crate) struct Prepared {
    pub(crate) alg: CoseAlg,
    pub(crate) external_aad: Vec<u8>,
    pub(crate) protected: Vec<u8>,
}

/// Check the binding's direction against `request`, and build the AAD and
/// the protected header (`iat` and `cti` for a request, `kid` and `alg`
/// only for a response; Q1).
pub(crate) fn prepare(
    inner: &Inner,
    bind: &Binding<'_>,
    request: bool,
) -> Result<Prepared, CratestackError> {
    if request == bind.response.is_some() {
        return Err(misuse(if request {
            "sealing a request with a response binding"
        } else {
            "sealing a response with a request binding"
        }));
    }
    let external_aad = aad::external_aad(bind)?;
    let signer = inner.signer.as_ref();
    let alg = signer.alg();
    let cti;
    let claims = if request {
        let iat = u64::try_from((inner.clock)())
            .map_err(|_| misuse("the clock returned a time before 1970"))?;
        cti = (inner.cti)()?;
        if !header::cti_len_ok(cti.len()) {
            return Err(misuse("the cti source must return 1 to 4 or 16 bytes"));
        }
        Some((iat, cti.as_slice()))
    } else {
        None
    };

    Ok(Prepared {
        alg,
        external_aad,
        protected: header::encode(alg, signer.kid(), claims),
    })
}

/// Sign the to-be-signed structure over `payload` (in pieces when the signer
/// takes them, see `tbs.rs`) and check the signature.
pub(crate) async fn sign(
    inner: &Inner,
    prepared: &Prepared,
    payload: &[u8],
) -> Result<Vec<u8>, CratestackError> {
    let signer = inner.signer.as_ref();
    let tbs = Tbs {
        mode: inner.mode,
        protected: &prepared.protected,
        external_aad: &prepared.external_aad,
        payload,
    };
    let signature = match tbs.with_chunks(|chunks| signer.sign_chunks(chunks)) {
        Some(signed) => signed,
        None => {
            let to_be_signed = tbs.assemble();
            signer.sign(&to_be_signed).await
        }
    }
    .map_err(|error| backend("signer", error))?;
    checked_signature(prepared.alg, signature)
}

/// Refuse a signature of the wrong length (Q5: sizes come from `alg`), and
/// normalise ESP256 to low-`s`, whichever signer produced it: a KMS or
/// WebCrypto signer may return either, and the opener accepts only low-`s`
/// (so no third party can re-spell a signed message; see
/// `CoseVerifyKey::verify`).
fn checked_signature(alg: CoseAlg, signature: Vec<u8>) -> Result<Vec<u8>, CratestackError> {
    if signature.len() != alg.signature_len() {
        return Err(misuse(
            "the signer returned a signature of the wrong length",
        ));
    }
    if alg == CoseAlg::Esp256 {
        return esp256_low_s(&signature)
            .ok_or_else(|| misuse("the signer returned an invalid ESP256 signature"));
    }
    Ok(signature)
}
