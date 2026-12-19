//! JSON to the bytes the format wants: CBOR for `Json` and for errors, the
//! text of a Decimal and of a DateTime to their numbers.

use serde_json::Value as J;

pub fn head(major: u8, v: u64) -> Vec<u8> {
    let m = major << 5;
    match v {
        0..=23 => vec![m | v as u8],
        24..=255 => vec![m | 24, v as u8],
        256..=65535 => [&[m | 25][..], &(v as u16).to_be_bytes()].concat(),
        65536..=0xffff_ffff => [&[m | 26][..], &(v as u32).to_be_bytes()].concat(),
        _ => [&[m | 27][..], &v.to_be_bytes()].concat(),
    }
}

/// `by_bytes` for `Json`; `shortest_first` for an error.
pub fn cbor(v: &J, shortest_first: bool) -> Vec<u8> {
    match v {
        J::Null => vec![0xf6],
        J::Bool(b) => vec![if *b { 0xf5 } else { 0xf4 }],
        J::Number(n) => {
            if let Some(i) = n.as_i64() {
                if i >= 0 {
                    head(0, i as u64)
                } else {
                    head(1, (-1 - i) as u64)
                }
            } else if let Some(u) = n.as_u64() {
                head(0, u)
            } else {
                [&[0xfb][..], &n.as_f64().expect("a float").to_be_bytes()].concat()
            }
        }
        J::String(s) => [head(3, s.len() as u64), s.as_bytes().to_vec()].concat(),
        J::Array(a) => {
            let mut out = head(4, a.len() as u64);
            a.iter().for_each(|x| out.extend(cbor(x, shortest_first)));
            out
        }
        J::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort_by_key(|k| {
                if shortest_first {
                    (k.len(), k.as_bytes().to_vec())
                } else {
                    (0, k.as_bytes().to_vec())
                }
            });
            let mut out = head(5, m.len() as u64);
            for k in keys {
                out.extend(cbor(&J::String(k.clone()), shortest_first));
                out.extend(cbor(&m[k], shortest_first));
            }
            out
        }
    }
}

/// `24.90` is digits 2490 with scale 2. An exponent is written out.
pub fn decimal(t: &str) -> (i128, u8) {
    let upper = t.to_uppercase();
    let (number, power) = upper.split_once('E').unwrap_or((&upper, "0"));
    let power: i64 = power.parse().expect("an exponent");
    let frac = number.split_once('.').map_or(0, |(_, f)| f.len()) as i64;
    let scale = frac - power;
    let mut digits: i128 = number.replace('.', "").parse().unwrap_or(i128::MAX);
    if scale < 0 {
        digits *= 10i128.pow((-scale) as u32);
    }
    (digits, scale.max(0) as u8)
}

fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// `2026-12-19T20:31:07.250Z` to seconds since 1970 and nanoseconds.
pub fn date_time(t: &str) -> (i64, u32) {
    let (neg, rest) = t.strip_prefix('-').map_or((1, t), |r| (-1, r));
    let n = |a: usize, b: usize| rest[a..b].parse::<i64>().expect("digits");
    let (y, mo, d) = (neg * n(0, 4), n(5, 7), n(8, 10));
    let (h, mi, s) = (n(11, 13), n(14, 16), n(17, 19));
    let frac = rest[19..].trim_end_matches('Z').trim_start_matches('.');
    let nanos: u32 = format!("{frac:0<9}").parse().expect("nanoseconds");
    (days(y, mo, d) * 86_400 + h * 3600 + mi * 60 + s, nanos)
}

pub fn uuid(t: &str) -> [u8; 16] {
    let hex = t.replace('-', "");
    let mut out = [0u8; 16];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("a Uuid");
    }
    out
}
