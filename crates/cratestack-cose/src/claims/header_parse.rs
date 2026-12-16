//! Strict parsing of a claim object's protected header.

use std::ops::Range;

use super::header::{
    CLAIM_AUD, CLAIM_CTI, CLAIM_EXP, CLAIM_IAT, CLAIM_ISS, CLAIM_NBF, CLAIM_SUB, LABEL_TYP,
    check_claims, typ_ok,
};
use super::types::CwtClaims;
use crate::alg::CoseAlg;
use crate::cbor::read::Reader;
use crate::cbor::write::MAJOR_MAP;
use crate::error::Reject;
use crate::header::{LABEL_ALG, LABEL_CWT_CLAIMS, LABEL_KID};
use crate::thumbprint::KID_LEN;

/// A parsed header. `kid` indexes into the protected bytes.
pub(super) struct Parsed {
    pub(super) alg: CoseAlg,
    pub(super) kid: Range<usize>,
    pub(super) claims: CwtClaims,
    pub(super) typ: String,
}

/// Parse the protected header bytes, strictly.
pub(super) fn parse(bytes: &[u8]) -> Result<Parsed, Reject> {
    let mut reader = Reader::new(bytes);
    let entries = reader.expect(MAJOR_MAP)?;
    if entries != 3 && entries != 4 {
        return Err(Reject);
    }
    if reader.uint()? != LABEL_ALG {
        return Err(Reject);
    }
    let alg = CoseAlg::from_id(reader.int()?).ok_or(Reject)?;
    if reader.uint()? != LABEL_KID {
        return Err(Reject);
    }
    let kid = reader.bstr_range()?;
    if kid.len() != KID_LEN {
        return Err(Reject);
    }
    let claims = if entries == 4 {
        if reader.uint()? != LABEL_CWT_CLAIMS {
            return Err(Reject);
        }
        parse_claims(&mut reader)?
    } else {
        CwtClaims::default()
    };
    if reader.uint()? != LABEL_TYP {
        return Err(Reject);
    }
    let typ = reader.tstr()?;
    if !typ_ok(typ) || !reader.is_at_end() {
        return Err(Reject);
    }
    Ok(Parsed {
        alg,
        kid,
        claims,
        typ: typ.to_owned(),
    })
}

fn parse_claims(reader: &mut Reader<'_>) -> Result<CwtClaims, Reject> {
    let entries = reader.expect(MAJOR_MAP)?;
    if !(1..=7).contains(&entries) {
        return Err(Reject);
    }
    let mut claims = CwtClaims::default();
    let mut previous = 0;
    for _ in 0..entries {
        let label = reader.uint()?;
        if label <= previous {
            return Err(Reject);
        }
        previous = label;
        match label {
            CLAIM_ISS => claims.iss = Some(reader.tstr()?.to_owned()),
            CLAIM_SUB => claims.sub = Some(reader.tstr()?.to_owned()),
            CLAIM_AUD => claims.aud = Some(reader.tstr()?.to_owned()),
            CLAIM_EXP => claims.exp = Some(reader.uint()?),
            CLAIM_NBF => claims.nbf = Some(reader.uint()?),
            CLAIM_IAT => claims.iat = Some(reader.uint()?),
            CLAIM_CTI => claims.cti = Some(reader.bstr()?.to_vec()),
            _ => return Err(Reject),
        }
    }
    check_claims(&claims).map_err(|_| Reject)?;
    Ok(claims)
}
