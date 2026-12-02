//! The answer, built once: the serialized document, its `ETag`, and the headers of a `200`.

use std::fmt;
use std::fmt::Write as _;
use std::sync::Arc;

use bytes::Bytes;
use http::HeaderValue;
use sha2::{Digest, Sha256};

use crate::{CatalogError, CatalogErrors, CatalogSection, MEDIA_TYPE, PROFILE, Rule};

/// The answer of `/.well-known/api-catalog`, built once at start. Cloning shares it.
#[derive(Clone)]
pub struct Catalog {
    pub(crate) inner: Arc<Inner>,
}

pub(crate) struct Inner {
    pub(crate) body: Bytes,
    pub(crate) content_type: HeaderValue,
    pub(crate) link: HeaderValue,
    pub(crate) cache_control: HeaderValue,
    pub(crate) etag: HeaderValue,
    pub(crate) url: String,
}

impl fmt::Debug for Catalog {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Catalog")
            .field("url", &self.inner.url)
            .field("etag", &self.inner.etag)
            .finish_non_exhaustive()
    }
}

impl Catalog {
    /// Check `section` and build the answer; refusals name their key under `catalog`.
    ///
    /// # Errors
    /// Every rule the section breaks, in file order.
    pub fn from_section(section: &CatalogSection) -> Result<Self, CatalogErrors> {
        Self::from_section_at(section, "catalog")
    }

    /// [`Self::from_section`] for a section that sits at `prefix` in the file
    /// (`config.catalog`, say), so each refusal names the key the operator wrote.
    ///
    /// # Errors
    /// Every rule the section breaks, each naming its key under `prefix`.
    pub fn from_section_at(section: &CatalogSection, prefix: &str) -> Result<Self, CatalogErrors> {
        let document = section.build(prefix).map_err(CatalogErrors::new)?;
        let fail = |rule| CatalogErrors::new(vec![CatalogError::new(prefix, rule)]);
        let body = serde_json::to_vec(&document.linkset).map_err(|_| fail(Rule::Document))?;
        let header = |value: String| HeaderValue::from_str(&value).map_err(|_| fail(Rule::Header));
        Ok(Self {
            inner: Arc::new(Inner {
                content_type: header(format!("{MEDIA_TYPE}; profile=\"{PROFILE}\""))?,
                link: header(format!("<{}>; rel=\"api-catalog\"", document.own))?,
                cache_control: header(format!("public, max-age={}", document.max_age))?,
                etag: header(etag_of(&body))?,
                url: document.own,
                body: Bytes::from(body),
            }),
        })
    }

    /// The catalogue's own URL, `{origin}/.well-known/api-catalog`.
    #[must_use]
    pub fn url(&self) -> &str {
        &self.inner.url
    }

    /// The document, as served.
    #[must_use]
    pub fn body(&self) -> &Bytes {
        &self.inner.body
    }

    /// The strong `ETag` of the document, quoted: the first 128 bits of its SHA-256, in hex. The
    /// same section gives the same tag on every replica and every restart.
    #[must_use]
    pub fn etag(&self) -> &HeaderValue {
        &self.inner.etag
    }
}

/// `"<hex>"`: the first 16 bytes of the body's SHA-256.
fn etag_of(body: &[u8]) -> String {
    let digest = Sha256::digest(body);
    let mut tag = String::with_capacity(34);
    tag.push('"');
    for byte in digest.iter().take(16) {
        // Writing to a `String` cannot fail.
        let _ = write!(tag, "{byte:02x}");
    }
    tag.push('"');
    tag
}
