//! Checks the CBOR of a `Json` and of an error. Nothing is built: a body keeps
//! the checked bytes, and one spelling of each value makes them canonical.
//!
//! Two orders of map keys exist. `Json` sorts keys by their UTF-8 bytes. An
//! error is the `RpcErrorBody` of `to_deterministic_cbor`, whose keys come
//! with the shortest first and the keys of one length by their bytes. The two
//! differ, and a mix-up is refused.

use crate::error::Refused;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Order {
    Bytes,
    ShortestFirst,
}

struct Cfg {
    depth: u32,
    order: Order,
}

fn refuse<T>(reason: &str) -> Result<T, Refused> {
    Err(Refused::invalid(reason))
}

/// A `Json` value: one CBOR item with definite lengths, shortest heads, no
/// tags, 64-bit signed integers, one NaN, text keys in ascending order, and
/// at most `depth` arrays and maps inside each other.
pub(crate) fn check_json(b: &[u8], depth: u32) -> Result<(), Refused> {
    let cfg = Cfg {
        depth,
        order: Order::Bytes,
    };
    if item(b, 0, 0, &cfg)? != b.len() {
        return refuse("bytes left over inside Json");
    }
    Ok(())
}

/// An error of a batch: the rules of `Json` with the order of keys of an
/// `RpcErrorBody`, a positive integer up to 2^64 - 1 as in JSON, and a map
/// with `code` and `message` as texts. Other keys are stepped over.
pub(crate) fn check_error(b: &[u8], depth: u32) -> Result<(), Refused> {
    let cfg = Cfg {
        depth,
        order: Order::ShortestFirst,
    };
    if item(b, 0, 0, &cfg)? != b.len() {
        return refuse("bytes left over inside an error");
    }
    let bad = || refuse("an error is not one map with code and message");
    let Some((5, count, mut at)) = head(b, 0) else {
        return bad();
    };
    let (mut code, mut message) = (false, false);
    for _ in 0..count {
        let key_end = item(b, at, 0, &cfg)?;
        let Some((3, len, _)) = head(b, at) else {
            return bad();
        };
        let name = &b[key_end - usize::try_from(len).unwrap_or(0)..key_end];
        let is_text = b.get(key_end).is_some_and(|x| x >> 5 == 3);
        match name {
            b"code" if is_text => code = true,
            b"message" if is_text => message = true,
            b"code" | b"message" => return bad(),
            _ => {}
        }
        at = item(b, key_end, 0, &cfg)?;
    }
    if code && message { Ok(()) } else { bad() }
}

/// The major type, the argument and the place after the head. The head was
/// checked before this is asked, so a short body gives `None` and no more.
fn head(b: &[u8], i: usize) -> Option<(u8, u64, usize)> {
    let first = *b.get(i)?;
    let (major, a) = (first >> 5, first & 31);
    if a < 24 {
        return Some((major, u64::from(a), i + 1));
    }
    let n = 1usize << (a - 24);
    let raw = b.get(i + 1..i + 1 + n)?;
    Some((
        major,
        raw.iter().fold(0u64, |v, x| v << 8 | u64::from(*x)),
        i + 1 + n,
    ))
}

/// One item from `i`: the place after it.
fn item(b: &[u8], i: usize, depth: u32, cfg: &Cfg) -> Result<usize, Refused> {
    if depth > cfg.depth {
        return refuse("Json nests deeper than the limit");
    }
    let Some(&first) = b.get(i) else {
        return refuse("Json ends early");
    };
    let (major, a) = (first >> 5, first & 31);
    if major == 7 {
        return simple(b, i, a);
    }
    if a > 27 || major == 6 {
        return refuse("Json holds a tag or an indefinite length");
    }
    let Some((_, v, next)) = head(b, i) else {
        return refuse("Json holds a number that is not in its shortest form");
    };
    let floor = [0, 24, 256, 1 << 16, 1 << 32];
    let size = if a < 24 { 0 } else { (a - 23).min(4) as usize };
    if a >= 24 && v < floor[size] {
        return refuse("Json holds a number that is not in its shortest form");
    }
    match major {
        0 | 1 => {
            let wide_ok = major == 0 && cfg.order == Order::ShortestFirst;
            if v > i64::MAX as u64 && !wide_ok {
                return refuse("Json holds an integer outside 64 bits");
            }
            Ok(next)
        }
        _ => composite(b, major, v, next, depth, cfg),
    }
}

fn simple(b: &[u8], i: usize, a: u8) -> Result<usize, Refused> {
    match a {
        20..=22 => Ok(i + 1),
        27 if i + 9 <= b.len() => {
            let bits = b[i + 1..i + 9]
                .iter()
                .fold(0u64, |v, x| v << 8 | u64::from(*x));
            if f64::from_bits(bits).is_nan() && bits != 0x7ff8_0000_0000_0000 {
                return refuse("NaN has one form only");
            }
            Ok(i + 9)
        }
        _ => refuse("Json holds a CBOR value that is not JSON-shaped"),
    }
}

fn composite(
    b: &[u8],
    major: u8,
    v: u64,
    mut at: usize,
    depth: u32,
    cfg: &Cfg,
) -> Result<usize, Refused> {
    let left = (b.len() - at) as u64;
    if v > left {
        return refuse("a length inside Json is longer than the body");
    }
    let v = v as usize;
    match major {
        2 => Ok(at + v),
        3 => {
            if std::str::from_utf8(&b[at..at + v]).is_err() {
                return refuse("text is not UTF-8");
            }
            Ok(at + v)
        }
        4 => {
            for _ in 0..v {
                at = item(b, at, depth + 1, cfg)?;
            }
            Ok(at)
        }
        _ => {
            let mut last: Option<&[u8]> = None;
            for _ in 0..v {
                let key_end = item(b, at, depth + 1, cfg)?;
                let Some((3, len, content)) = head(b, at) else {
                    return refuse("map keys are not text in ascending order");
                };
                let key = &b[content..content + len as usize];
                if last.is_some_and(|l| !ascending(cfg.order, l, key)) {
                    return refuse("map keys are not text in ascending order");
                }
                last = Some(key);
                at = item(b, key_end, depth + 1, cfg)?;
            }
            Ok(at)
        }
    }
}

fn ascending(order: Order, before: &[u8], key: &[u8]) -> bool {
    match order {
        Order::Bytes => before < key,
        Order::ShortestFirst => (before.len(), before) < (key.len(), key),
    }
}
