//! `Cratestack-Contract`: the first 8 bytes of a digest as 11 characters of
//! unpadded base64url.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

use crate::digest;
use crate::error::Refused;
use crate::served::Served;
use crate::shape::Shape;

/// The header value for a prefix.
pub fn header_value(prefix: [u8; 8]) -> String {
    URL_SAFE_NO_PAD.encode(prefix)
}

/// The header of a batch: it names the version of the batch, not an operation,
/// so no client writes its text by hand.
pub fn batch_header_value() -> String {
    header_value(digest::batch_prefix())
}

/// The prefix a header holds. One spelling only: a value that decodes but
/// would be written another way is malformed.
fn parse(header: Option<&str>) -> Result<[u8; 8], Refused> {
    let Some(text) = header else {
        return Err(Refused::invalid("no Cratestack-Contract header"));
    };
    let malformed = || Refused::invalid("the Cratestack-Contract header is malformed");
    let bytes = URL_SAFE_NO_PAD.decode(text).map_err(|_| malformed())?;
    let prefix: [u8; 8] = bytes.try_into().map_err(|_| malformed())?;
    if header_value(prefix) != text {
        return Err(malformed());
    }
    Ok(prefix)
}

/// The shape a header names among those a server serves: 400 for a header
/// that is missing or malformed, 426 for a prefix that no served shape has.
/// There is no fallback to names.
pub fn select_shape<'a>(header: Option<&str>, served: &'a Served) -> Result<&'a Shape, Refused> {
    let prefix = parse(header)?;
    served
        .get(&prefix)
        .ok_or_else(|| Refused::unsupported("no operation of this shape is served"))
}

/// The header of a batch names the version of the batch: 400 when it is
/// missing or malformed, 426 for another version.
pub fn check_batch_header(header: Option<&str>) -> Result<(), Refused> {
    if parse(header)? != digest::batch_prefix() {
        return Err(Refused::unsupported("no batch of this version is served"));
    }
    Ok(())
}
