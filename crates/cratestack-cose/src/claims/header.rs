//! The protected header of a claim object.
//!
//! ```cddl
//! protected = {
//!   1  => int,                ; alg: a signature algorithm
//!   4  => bstr .size 8,       ; kid
//!   ? 15 => {                 ; CWT claims (RFC 9597), ascending, non-empty
//!     ? 1 => tstr,            ;   iss
//!     ? 2 => tstr,            ;   sub
//!     ? 3 => tstr,            ;   aud
//!     ? 4 => uint,            ;   exp
//!     ? 5 => uint,            ;   nbf
//!     ? 6 => uint,            ;   iat
//!     ? 7 => bstr,            ;   cti
//!   },
//!   16 => tstr,               ; typ (RFC 9596): required, the domain separator
//! }
//! ```
//!
//! Labels ascend, which is both the deterministic order (RFC 8949 §4.2.1:
//! every label here encodes in one byte) and the duplicate check. The
//! transport envelope's header parser refuses label 16, and this one
//! refuses a header without it, so neither opens the other's messages.

use super::types::{CwtClaims, MAX_AUD_LEN, MAX_CTI_LEN, MAX_ISS_LEN, MAX_SUB_LEN, MAX_TYP_LEN};
use crate::alg::CoseAlg;
use crate::cbor::write::{self, MAJOR_MAP, MAJOR_UINT};
use crate::header::{LABEL_ALG, LABEL_CWT_CLAIMS, LABEL_KID};

pub(super) const LABEL_TYP: u64 = 16;
pub(super) const CLAIM_ISS: u64 = 1;
pub(super) const CLAIM_SUB: u64 = 2;
pub(super) const CLAIM_AUD: u64 = 3;
pub(super) const CLAIM_EXP: u64 = 4;
pub(super) const CLAIM_NBF: u64 = 5;
pub(super) const CLAIM_IAT: u64 = 6;
pub(super) const CLAIM_CTI: u64 = 7;

/// Whether the claims are within the bounds both sides enforce; `Err` names
/// the first violated bound, so the signer can say which.
pub(super) fn check_claims(claims: &CwtClaims) -> Result<(), &'static str> {
    for (value, max, msg) in [
        (
            &claims.iss,
            MAX_ISS_LEN,
            "iss must be 1 to MAX_ISS_LEN bytes",
        ),
        (
            &claims.sub,
            MAX_SUB_LEN,
            "sub must be 1 to MAX_SUB_LEN bytes",
        ),
        (
            &claims.aud,
            MAX_AUD_LEN,
            "aud must be 1 to MAX_AUD_LEN bytes",
        ),
    ] {
        if let Some(text) = value
            && (text.is_empty() || text.len() > max)
        {
            return Err(msg);
        }
    }
    if let Some(cti) = &claims.cti
        && (cti.is_empty() || cti.len() > MAX_CTI_LEN)
    {
        return Err("cti must be 1 to MAX_CTI_LEN bytes");
    }
    Ok(())
}

pub(super) fn typ_ok(typ: &str) -> bool {
    !typ.is_empty() && typ.len() <= MAX_TYP_LEN
}

fn claim_count(claims: &CwtClaims) -> u64 {
    [
        claims.iss.is_some(),
        claims.sub.is_some(),
        claims.aud.is_some(),
        claims.exp.is_some(),
        claims.nbf.is_some(),
        claims.iat.is_some(),
        claims.cti.is_some(),
    ]
    .into_iter()
    .map(u64::from)
    .sum()
}

/// Encode the header. The caller has checked `typ` and `claims`.
pub(super) fn encode(alg: CoseAlg, kid: &[u8], typ: &str, claims: &CwtClaims) -> Vec<u8> {
    let count = claim_count(claims);
    let mut out = Vec::with_capacity(64 + typ.len());
    write::head(&mut out, MAJOR_MAP, if count > 0 { 4 } else { 3 });
    write::head(&mut out, MAJOR_UINT, LABEL_ALG);
    write::int(&mut out, alg.id());
    write::head(&mut out, MAJOR_UINT, LABEL_KID);
    write::bstr(&mut out, kid);
    if count > 0 {
        write::head(&mut out, MAJOR_UINT, LABEL_CWT_CLAIMS);
        write::head(&mut out, MAJOR_MAP, count);
        for (label, text) in [
            (CLAIM_ISS, &claims.iss),
            (CLAIM_SUB, &claims.sub),
            (CLAIM_AUD, &claims.aud),
        ] {
            if let Some(text) = text {
                write::head(&mut out, MAJOR_UINT, label);
                write::tstr(&mut out, text);
            }
        }
        for (label, value) in [
            (CLAIM_EXP, claims.exp),
            (CLAIM_NBF, claims.nbf),
            (CLAIM_IAT, claims.iat),
        ] {
            if let Some(value) = value {
                write::head(&mut out, MAJOR_UINT, label);
                write::head(&mut out, MAJOR_UINT, value);
            }
        }
        if let Some(cti) = &claims.cti {
            write::head(&mut out, MAJOR_UINT, CLAIM_CTI);
            write::bstr(&mut out, cti);
        }
    }
    write::head(&mut out, MAJOR_UINT, LABEL_TYP);
    write::tstr(&mut out, typ);
    out
}
