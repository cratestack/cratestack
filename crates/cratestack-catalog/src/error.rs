//! The refusals: a key in the file and the rule it breaks. An error never holds the value it
//! refused, so a credential or an internal path written by mistake never reaches a log.

use std::fmt;

/// A rule of the `catalog` block. Its `Display` is a fixed sentence with no value in it.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Rule {
    /// `baseUrl` does not parse as a URL.
    #[error("expected an origin such as https://host")]
    BaseUrlUnparsable,
    /// `baseUrl` is not a bare http(s) origin.
    #[error(
        "expected an http(s) origin with no path, query, fragment or credentials: the well-known path is at the root"
    )]
    BaseUrlNotOrigin,
    /// `apis` is empty.
    #[error("name at least one API")]
    NoApis,
    /// `maxAgeSecs` is 0 or over [`MAX_AGE_LIMIT_SECS`](crate::MAX_AGE_LIMIT_SECS).
    #[error("expected a whole number of seconds between 1 and 86400")]
    MaxAge,
    /// A URL is empty or blank.
    #[error("must not be empty")]
    Empty,
    /// A URL is neither an absolute http(s) URL with a host nor a `/path`.
    #[error("expected an absolute http(s) URL or a /path")]
    NotHttpUrl,
    /// A URL carries a user name or a password.
    #[error("must not carry credentials")]
    Credentials,
    /// A URL carries a fragment.
    #[error("must not carry a fragment")]
    Fragment,
    /// An anchor or a catalogue URL carries a query.
    #[error("must not carry a query")]
    Query,
    /// A URL's path names one of [`INTERNAL_SEGMENTS`](crate::INTERNAL_SEGMENTS).
    #[error("names an internal path, which a public catalogue never lists")]
    InternalPath,
    /// Two APIs have the same anchor.
    #[error("is listed twice")]
    Duplicate,
    /// A title is blank or longer than [`MAX_TITLE_CHARS`](crate::MAX_TITLE_CHARS).
    #[error("expected 1 to 120 characters")]
    Title,
    /// An API has neither a `serviceDesc` nor a `serviceDoc` link.
    #[error("needs a serviceDesc or a serviceDoc link")]
    NoDescription,
    /// An API has no `status` link.
    #[error("needs a status link")]
    NoStatus,
    /// A link's `type` is not a media type.
    #[error("expected a media type such as application/json")]
    MediaType,
    /// The document could not be serialized. A section the rules accept does not reach this.
    #[error("the document could not be written")]
    Document,
    /// A header could not be written. A section the rules accept does not reach this.
    #[error("a header could not be written")]
    Header,
}

/// A rule the section breaks, at a key: `catalog.apis[1].status[0].href: must not carry
/// credentials`. Never the value.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{key}: {rule}")]
pub struct CatalogError {
    key: String,
    rule: Rule,
}

impl CatalogError {
    pub(crate) fn new(key: impl Into<String>, rule: Rule) -> Self {
        Self {
            key: key.into(),
            rule,
        }
    }

    /// The key in the file, such as `catalog.apis[1].status[0].href`.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The rule the value at [`key`](Self::key) breaks.
    #[must_use]
    pub fn rule(&self) -> Rule {
        self.rule
    }
}

/// Every rule a section breaks, in file order. Not empty. `Display` puts one refusal per line,
/// so a binary can return it with `?` and print the whole list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogErrors(Vec<CatalogError>);

impl CatalogErrors {
    pub(crate) fn new(errors: Vec<CatalogError>) -> Self {
        Self(errors)
    }

    /// The refusals, in file order.
    #[must_use]
    pub fn as_slice(&self) -> &[CatalogError] {
        &self.0
    }

    /// The refusals, owned.
    #[must_use]
    pub fn into_vec(self) -> Vec<CatalogError> {
        self.0
    }

    /// An iterator over the refusals.
    pub fn iter(&self) -> std::slice::Iter<'_, CatalogError> {
        self.0.iter()
    }
}

impl fmt::Display for CatalogErrors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, error) in self.0.iter().enumerate() {
            if index > 0 {
                f.write_str("\n")?;
            }
            write!(f, "{error}")?;
        }
        Ok(())
    }
}

impl std::error::Error for CatalogErrors {}

impl IntoIterator for CatalogErrors {
    type Item = CatalogError;
    type IntoIter = std::vec::IntoIter<CatalogError>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a CatalogErrors {
    type Item = &'a CatalogError;
    type IntoIter = std::slice::Iter<'a, CatalogError>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}
