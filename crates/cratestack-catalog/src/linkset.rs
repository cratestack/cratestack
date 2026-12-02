//! The document: RFC 9264's JSON serialization of a link set. Every relation is an array of link
//! target objects; an empty relation is left out, as RFC 9264 allows no empty array.

use serde::Serialize;

use crate::LinkSection;

#[derive(Serialize)]
pub(crate) struct Linkset {
    pub(crate) linkset: Vec<Context>,
}

/// A link context object. The fields follow the order a person reads.
#[derive(Serialize, Default)]
pub(crate) struct Context {
    pub(crate) anchor: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) item: Vec<Target>,
    #[serde(rename = "api-catalog", skip_serializing_if = "Vec::is_empty")]
    pub(crate) api_catalog: Vec<Target>,
    #[serde(rename = "service-desc", skip_serializing_if = "Vec::is_empty")]
    pub(crate) service_desc: Vec<Target>,
    #[serde(rename = "service-doc", skip_serializing_if = "Vec::is_empty")]
    pub(crate) service_doc: Vec<Target>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) status: Vec<Target>,
    #[serde(rename = "service-meta", skip_serializing_if = "Vec::is_empty")]
    pub(crate) service_meta: Vec<Target>,
}

/// A link target object: `href` is required, the rest is left out when absent.
#[derive(Serialize)]
pub(crate) struct Target {
    pub(crate) href: String,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub(crate) media_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) title: Option<String>,
}

impl Target {
    pub(crate) fn href(href: String) -> Self {
        Self {
            href,
            media_type: None,
            title: None,
        }
    }

    /// The target of `link`, with its `href` already resolved.
    pub(crate) fn of(link: &LinkSection, href: String) -> Self {
        Self {
            href,
            media_type: link.media_type.clone(),
            title: link.title.clone(),
        }
    }
}
