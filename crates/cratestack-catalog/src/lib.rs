//! `GET` and `HEAD /.well-known/api-catalog`: the public catalogue of the APIs a service serves
//! ([RFC 9727]), as an [RFC 9264] linkset.
//!
//! A service writes a `catalog:` block in its configuration file ([`CatalogSection`], camelCase
//! keys) and builds a [`Catalog`] from it once, at start: the whole answer, body, `ETag` and
//! headers, so a request copies a few hundred bytes and serializes nothing.
//!
//! - [`CatalogSection::rules`] checks the block and returns every rule it breaks, each a
//!   [`CatalogError`] that names the key (`catalog.apis[1].status[0].href`) and never the value.
//! - [`Catalog::from_section`] runs the same rules and builds the answer.
//! - [`Catalog::response`] answers a request from its method and headers: `200`, `304` for a
//!   matching `If-None-Match`, `405` with `Allow: GET, HEAD` for any other method. It needs no axum.
//! - [`Catalog::router`] (feature `axum`, on by default) mounts that answer on [`WELL_KNOWN_PATH`].
//!
//! ```
//! use cratestack_catalog::{ApiSection, Catalog, CatalogSection, LinkSection};
//!
//! let section = CatalogSection {
//!     base_url: "https://api.example.test".to_owned(),
//!     apis: vec![ApiSection {
//!         anchor: "/v1".to_owned(),
//!         title: "Orders API v1".to_owned(),
//!         service_doc: vec![LinkSection::new("https://docs.example.test/orders")],
//!         status: vec![LinkSection::new("/healthz")],
//!         ..ApiSection::default()
//!     }],
//!     ..CatalogSection::default()
//! };
//! let catalog = Catalog::from_section(&section).expect("the section is sound");
//! assert_eq!(catalog.url(), "https://api.example.test/.well-known/api-catalog");
//! ```
//!
//! The catalogue is public and unauthenticated by design: it holds links, never data. Mount it
//! outside any authentication layer. The rules refuse a link that carries credentials or a
//! fragment, an anchor with a query, and any URL whose path names an operator segment
//! ([`INTERNAL_SEGMENTS`]), compared case-insensitively after percent-decoding, so `/adm%69n`,
//! `/%61dmin` and `/v1/a%2Fmetrics` are refused like `/admin` and `/metrics`.
//!
//! [RFC 9727]: https://www.rfc-editor.org/rfc/rfc9727
//! [RFC 9264]: https://www.rfc-editor.org/rfc/rfc9264

mod build;
mod catalog;
mod config;
mod decode;
mod error;
mod linkset;
mod resolve;
mod response;
#[cfg(feature = "axum")]
mod router;

pub use catalog::Catalog;
pub use config::{ApiSection, CatalogSection, LinkSection};
pub use error::{CatalogError, CatalogErrors, Rule};

/// The path the catalogue is served on (RFC 9727, section 2).
pub const WELL_KNOWN_PATH: &str = "/.well-known/api-catalog";
/// The media type of the document (RFC 9727, section 4.2; RFC 9264, section 4.2).
pub const MEDIA_TYPE: &str = "application/linkset+json";
/// The profile URI that marks a linkset as an API catalogue (RFC 9727, section 4.2).
pub const PROFILE: &str = "https://www.rfc-editor.org/info/rfc9727";
/// How long a client may keep the answer when the section does not say: five minutes.
pub const DEFAULT_MAX_AGE_SECS: u64 = 300;
/// The longest `maxAgeSecs` a section may set: one day. A catalogue that changes with a release
/// must not outlive it by long.
pub const MAX_AGE_LIMIT_SECS: u64 = 86_400;
/// The longest title a section may set, in characters.
pub const MAX_TITLE_CHARS: usize = 120;
/// Path segments a public catalogue never links to, in an anchor or a link (RFC 9727,
/// section 8): an operator path does not belong in a public document.
pub const INTERNAL_SEGMENTS: [&str; 6] =
    ["admin", "internal", "metrics", "debug", "pprof", "actuator"];
