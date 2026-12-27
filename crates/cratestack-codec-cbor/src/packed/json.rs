//! A `Json` value in the one CBOR spelling packed takes.

use cratestack_core::CratestackError;
use minicbor::data::Type;
use minicbor::{Decoder, Encoder};

use super::fail;
use super::from_named::at_break;

/// The item at the decoder's position, written again: definite lengths,
/// shortest heads, 64-bit floats with one NaN, and map keys in ascending
/// order of their bytes, none twice.
pub(super) fn canonical(d: &mut Decoder<'_>, depth: u32) -> Result<Vec<u8>, CratestackError> {
    let mut out = Vec::new();
    item(d, &mut out, depth)?;
    Ok(out)
}

fn item(d: &mut Decoder<'_>, out: &mut Vec<u8>, depth: u32) -> Result<(), CratestackError> {
    let kind = d.datatype().map_err(fail)?;
    match kind {
        Type::Array | Type::ArrayIndef => return array(d, out, depth),
        Type::Map | Type::MapIndef => return map(d, out, depth),
        _ => {}
    }
    let mut e = Encoder::new(out);
    match kind {
        Type::Null | Type::Undefined => {
            d.skip().map_err(fail)?;
            e.null()
        }
        Type::Bool => e.bool(d.bool().map_err(fail)?),
        Type::F16 => float(&mut e, f64::from(d.f16().map_err(fail)?)),
        Type::F32 => float(&mut e, f64::from(d.f32().map_err(fail)?)),
        Type::F64 => float(&mut e, d.f64().map_err(fail)?),
        Type::String => e.str(d.str().map_err(fail)?),
        Type::Bytes => e.bytes(d.bytes().map_err(fail)?),
        _ => e.i64(d.i64().map_err(fail)?),
    }
    .map(drop)
    .map_err(fail)
}

fn float<'e, 'o>(
    e: &'e mut Encoder<&'o mut Vec<u8>>,
    f: f64,
) -> Result<&'e mut Encoder<&'o mut Vec<u8>>, minicbor::encode::Error<core::convert::Infallible>> {
    e.f64(if f.is_nan() {
        f64::from_bits(0x7ff8_0000_0000_0000)
    } else {
        f
    })
}

fn array(d: &mut Decoder<'_>, out: &mut Vec<u8>, depth: u32) -> Result<(), CratestackError> {
    let depth = deeper(depth)?;
    let len = d.array().map_err(fail)?;
    let (mut items, mut count) = (Vec::new(), 0);
    while len.is_none_or(|n| count < n) {
        if len.is_none() && at_break(d)? {
            break;
        }
        item(d, &mut items, depth)?;
        count += 1;
    }
    Encoder::new(&mut *out).array(count).map_err(fail)?;
    out.extend(items);
    Ok(())
}

fn map(d: &mut Decoder<'_>, out: &mut Vec<u8>, depth: u32) -> Result<(), CratestackError> {
    let depth = deeper(depth)?;
    let len = d.map().map_err(fail)?;
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    while len.is_none_or(|n| (entries.len() as u64) < n) {
        if len.is_none() && at_break(d)? {
            break;
        }
        let key = d.str().map_err(fail)?.to_owned();
        let mut value = Vec::new();
        item(d, &mut value, depth)?;
        entries.push((key, value));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    if entries.windows(2).any(|w| w[0].0 == w[1].0) {
        return Err(fail("a Json map holds one key twice"));
    }
    let head = entries.len() as u64;
    Encoder::new(&mut *out).map(head).map_err(fail)?;
    for (key, value) in entries {
        Encoder::new(&mut *out).str(&key).map_err(fail)?;
        out.extend(value);
    }
    Ok(())
}

fn deeper(depth: u32) -> Result<u32, CratestackError> {
    depth
        .checked_sub(1)
        .ok_or_else(|| fail("Json nests deeper than the limit"))
}
