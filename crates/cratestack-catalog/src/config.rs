//! The `catalog` block of a service's configuration file. Keys are camelCase and an unknown key is
//! refused at every level, so a typo fails at start instead of being ignored.

use serde::{Deserialize, Serialize};

use crate::CatalogError;

/// `catalog`: what a service publishes at `/.well-known/api-catalog`.
///
/// Deserialize it from the service's file, or build it in code (every field is public, and
/// `..CatalogSection::default()` fills the rest). Nothing is checked until
/// [`rules`](Self::rules) or [`Catalog::from_section`](crate::Catalog::from_section) runs.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CatalogSection {
    /// The public origin of the service: `https://host[:port]`, no path. It makes every `/path`
    /// in the block absolute, so a client needs no base to resolve one.
    pub base_url: String,
    /// The APIs the service exposes, one entry for each version of each. At least one.
    pub apis: Vec<ApiSection>,
    /// Other catalogues this one points to (`api-catalog` relation, RFC 9727 section 4.3): an
    /// absolute URL, or a `/path` on `baseUrl`. Default none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub catalogs: Vec<String>,
    /// Seconds a client may keep the answer (default 300, at most 86400).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_age_secs: Option<u64>,
}

/// One API: a link context of the linkset, and an `item` of the catalogue's own context.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ApiSection {
    /// The API's root: an absolute URL, or a `/path` on `baseUrl`. A major version is its own
    /// entry and its own path (`/v1`, `/v2`). No query, no fragment.
    pub anchor: String,
    /// A short name a person reads (1 to 120 characters).
    pub title: String,
    /// `service-desc`: the machine-readable description of the API (an OpenAPI document).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub service_desc: Vec<LinkSection>,
    /// `service-doc`: the documentation a person reads.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub service_doc: Vec<LinkSection>,
    /// `status`: the API's health. Required, at least one.
    pub status: Vec<LinkSection>,
    /// `service-meta`: other machine-readable metadata (a model list, a policy).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub service_meta: Vec<LinkSection>,
}

/// One link target.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct LinkSection {
    /// An absolute URL, or a `/path` on `baseUrl`. A query is allowed here, unlike on an anchor.
    pub href: String,
    /// The media type of the target (`application/json`, `text/html`), if known.
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub media_type: Option<String>,
    /// A short label for the link (1 to 120 characters).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

impl LinkSection {
    /// A link with only an `href`.
    #[must_use]
    pub fn new(href: impl Into<String>) -> Self {
        Self {
            href: href.into(),
            media_type: None,
            title: None,
        }
    }

    /// The same link with its media type set.
    #[must_use]
    pub fn with_media_type(mut self, media_type: impl Into<String>) -> Self {
        self.media_type = Some(media_type.into());
        self
    }

    /// The same link with its title set.
    #[must_use]
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }
}

impl CatalogSection {
    /// Every rule the section breaks, each naming its key under `prefix` (usually `catalog`).
    /// Empty when the section is sound. [`Catalog::from_section_at`](crate::Catalog::from_section_at)
    /// runs the same rules, so a service can report these with the rest of its file's refusals
    /// before it builds anything.
    #[must_use]
    pub fn rules(&self, prefix: &str) -> Vec<CatalogError> {
        self.build(prefix).err().unwrap_or_default()
    }
}
