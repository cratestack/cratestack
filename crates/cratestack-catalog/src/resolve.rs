//! The rules on one value: the origin, a URL resolved against it, a media type, a title. Each
//! refusal is pushed with its key; the value itself is never kept.

use url::Url;

use crate::decode::names_internal_path;
use crate::{CatalogError, MAX_TITLE_CHARS, Rule};

/// The section's origin, or `None` with the refusal pushed. `baseUrl` must be a bare http(s)
/// origin: the well-known path sits at the root (RFC 9727, section 2).
pub(crate) fn origin(raw: &str, key: String, errors: &mut Vec<CatalogError>) -> Option<Url> {
    let Ok(url) = Url::parse(raw.trim()) else {
        errors.push(CatalogError::new(key, Rule::BaseUrlUnparsable));
        return None;
    };
    let origin_only = matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && matches!(url.path(), "" | "/");
    if !origin_only {
        errors.push(CatalogError::new(key, Rule::BaseUrlNotOrigin));
        return None;
    }
    Some(url)
}

/// Resolves the URLs of one section against its origin, collecting every refusal.
pub(crate) struct Resolver<'a> {
    origin: &'a Url,
    pub(crate) errors: &'a mut Vec<CatalogError>,
}

impl<'a> Resolver<'a> {
    pub(crate) fn new(origin: &'a Url, errors: &'a mut Vec<CatalogError>) -> Self {
        Self { origin, errors }
    }

    pub(crate) fn refuse(&mut self, key: impl Into<String>, rule: Rule) {
        self.errors.push(CatalogError::new(key, rule));
    }

    /// `raw` as an absolute URL, or `None` with the refusal pushed. `query` says whether a query
    /// string is allowed: a link may carry one, an anchor or a catalogue may not.
    pub(crate) fn resolve(&mut self, key: &str, raw: &str, query: bool) -> Option<String> {
        match self.check(raw, query) {
            Ok(url) => Some(url),
            Err(rule) => {
                self.refuse(key, rule);
                None
            }
        }
    }

    fn check(&self, raw: &str, query: bool) -> Result<String, Rule> {
        let raw = raw.trim();
        if raw.is_empty() {
            return Err(Rule::Empty);
        }
        // `/path` is on the origin; `//host` is scheme-relative and refused below with the rest.
        let text = if raw.starts_with('/') && !raw.starts_with("//") {
            format!("{}{raw}", self.origin.as_str().trim_end_matches('/'))
        } else {
            raw.to_owned()
        };
        let url = Url::parse(&text)
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https") && url.host_str().is_some())
            .ok_or(Rule::NotHttpUrl)?;
        if !url.username().is_empty() || url.password().is_some() {
            return Err(Rule::Credentials);
        }
        if url.fragment().is_some() {
            return Err(Rule::Fragment);
        }
        if !query && url.query().is_some() {
            return Err(Rule::Query);
        }
        if names_internal_path(&url) {
            return Err(Rule::InternalPath);
        }
        Ok(url.into())
    }
}

/// Whether `media_type` looks like one: a `/`, printable ASCII, at most 120 bytes.
pub(crate) fn media_type_ok(media_type: &str) -> bool {
    media_type.contains('/')
        && media_type.len() <= 120
        && media_type.chars().all(|c| c.is_ascii_graphic() || c == ' ')
}

/// Whether `title` is 1 to [`MAX_TITLE_CHARS`] characters once trimmed.
pub(crate) fn title_ok(title: &str) -> bool {
    let title = title.trim();
    !title.is_empty() && title.chars().count() <= MAX_TITLE_CHARS
}
