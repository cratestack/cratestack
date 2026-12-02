//! Whether a URL's path names an operator segment, compared the way a server would route it.
//!
//! The `url` crate keeps `%XX` escapes as written, so `/adm%69n` is the segment `adm%69n` to it and
//! `admin` to most servers. The check decodes each segment first, splits it again on a decoded
//! `/` (`/v1/a%2Fmetrics`), and drops a `;parameter` suffix, which servlet containers strip before
//! routing (`/actuator;x/health`).

use url::Url;

use crate::INTERNAL_SEGMENTS;

/// Whether any segment of `url`'s path, decoded, is one of [`INTERNAL_SEGMENTS`], ignoring case.
pub(crate) fn names_internal_path(url: &Url) -> bool {
    url.path_segments().is_some_and(|mut segments| {
        segments.any(|segment| {
            percent_decoded(segment).split('/').any(|part| {
                let name = part.split(';').next().unwrap_or(part);
                INTERNAL_SEGMENTS
                    .iter()
                    .any(|internal| name.eq_ignore_ascii_case(internal))
            })
        })
    })
}

/// `segment` with its `%XX` escapes decoded. An escape that is not two hex digits is kept as it
/// is; bytes that are not UTF-8 after decoding become U+FFFD, which matches no internal name.
fn percent_decoded(segment: &str) -> String {
    let hex = |byte: Option<&u8>| byte.and_then(|byte| char::from(*byte).to_digit(16));
    let bytes = segment.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match (
            bytes[index],
            hex(bytes.get(index + 1)),
            hex(bytes.get(index + 2)),
        ) {
            (b'%', Some(high), Some(low)) => {
                // Two hex digits are at most 0xff, so the conversion cannot fail.
                out.extend(u8::try_from(high * 16 + low));
                index += 3;
            }
            (byte, _, _) => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn internal(path: &str) -> bool {
        names_internal_path(&Url::parse(&format!("https://h.test{path}")).unwrap())
    }

    #[test]
    fn plain_and_cased_segments_are_internal() {
        for path in [
            "/admin",
            "/v1/Internal/x",
            "/METRICS",
            "/debug/vars",
            "/pprof",
            "/actuator/h",
        ] {
            assert!(internal(path), "{path}");
        }
    }

    #[test]
    fn escaped_segments_are_decoded_before_the_comparison() {
        for path in [
            "/adm%69n",
            "/%61dmin",
            "/v1/a%2Fmetrics",
            "/%41CTUATOR",
            "/actuator;x/health",
        ] {
            assert!(internal(path), "{path}");
        }
    }

    #[test]
    fn a_name_that_only_contains_an_internal_word_is_public() {
        for path in [
            "/administrators",
            "/v1/metrics-api",
            "/debugger",
            "/v1/%zzadmin",
            "/a%2",
        ] {
            assert!(!internal(path), "{path}");
        }
    }

    #[test]
    fn a_bad_escape_is_kept_as_written() {
        assert_eq!(percent_decoded("a%zz%4"), "a%zz%4");
        assert_eq!(percent_decoded("%2f%2F"), "//");
    }
}
