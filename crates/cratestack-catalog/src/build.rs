//! A section, checked and turned into the linkset. Every refusal is collected, not only the first,
//! so one start reports every broken key of the block.

use std::collections::BTreeSet;

use crate::linkset::{Context, Linkset, Target};
use crate::resolve::{Resolver, media_type_ok, origin, title_ok};
use crate::{
    ApiSection, CatalogError, CatalogSection, DEFAULT_MAX_AGE_SECS, LinkSection,
    MAX_AGE_LIMIT_SECS, Rule, WELL_KNOWN_PATH,
};

/// The checked document, before it is serialized.
pub(crate) struct Document {
    /// The catalogue's own URL, `{origin}/.well-known/api-catalog`.
    pub(crate) own: String,
    pub(crate) linkset: Linkset,
    pub(crate) max_age: u64,
}

impl CatalogSection {
    /// Check the section under `prefix` and build the document.
    pub(crate) fn build(&self, prefix: &str) -> Result<Document, Vec<CatalogError>> {
        let mut errors = Vec::new();
        // Without an origin no `/path` resolves, so the rest is not checked.
        let Some(origin) = origin(&self.base_url, format!("{prefix}.baseUrl"), &mut errors) else {
            return Err(errors);
        };
        if self.apis.is_empty() {
            errors.push(CatalogError::new(format!("{prefix}.apis"), Rule::NoApis));
        }
        if let Some(age) = self.max_age_secs
            && !(1..=MAX_AGE_LIMIT_SECS).contains(&age)
        {
            errors.push(CatalogError::new(
                format!("{prefix}.maxAgeSecs"),
                Rule::MaxAge,
            ));
        }

        let own = format!("{}{WELL_KNOWN_PATH}", origin.as_str().trim_end_matches('/'));
        let mut resolver = Resolver::new(&origin, &mut errors);
        let mut catalogs = Vec::new();
        for (index, catalog) in self.catalogs.iter().enumerate() {
            let key = format!("{prefix}.catalogs[{index}]");
            if let Some(href) = resolver.resolve(&key, catalog, false) {
                catalogs.push(Target::href(href));
            }
        }

        let mut items = Vec::new();
        let mut contexts = Vec::new();
        let mut seen = BTreeSet::new();
        for (index, api) in self.apis.iter().enumerate() {
            let key = format!("{prefix}.apis[{index}]");
            if let Some((item, context)) = api.build(&key, &mut resolver) {
                if !seen.insert(item.href.clone()) {
                    resolver.refuse(format!("{key}.anchor"), Rule::Duplicate);
                }
                items.push(item);
                contexts.push(context);
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }

        let mut linkset = vec![Context {
            anchor: own.clone(),
            item: items,
            api_catalog: catalogs,
            ..Context::default()
        }];
        linkset.extend(contexts);
        Ok(Document {
            own,
            linkset: Linkset { linkset },
            max_age: self.max_age_secs.unwrap_or(DEFAULT_MAX_AGE_SECS),
        })
    }
}

impl ApiSection {
    /// The `item` entry of the catalogue's own context, and this API's context. `None` when the
    /// anchor is refused; every other refusal is pushed and the build fails at the end.
    fn build(&self, key: &str, resolver: &mut Resolver<'_>) -> Option<(Target, Context)> {
        if !title_ok(&self.title) {
            resolver.refuse(format!("{key}.title"), Rule::Title);
        }
        if self.service_desc.is_empty() && self.service_doc.is_empty() {
            resolver.refuse(key, Rule::NoDescription);
        }
        if self.status.is_empty() {
            resolver.refuse(format!("{key}.status"), Rule::NoStatus);
        }
        let anchor = resolver.resolve(&format!("{key}.anchor"), &self.anchor, false);
        let service_desc = links(resolver, key, "serviceDesc", &self.service_desc);
        let service_doc = links(resolver, key, "serviceDoc", &self.service_doc);
        let status = links(resolver, key, "status", &self.status);
        let service_meta = links(resolver, key, "serviceMeta", &self.service_meta);
        let anchor = anchor?;
        let item = Target {
            href: anchor.clone(),
            media_type: None,
            title: Some(self.title.trim().to_owned()),
        };
        let context = Context {
            anchor,
            service_desc,
            service_doc,
            status,
            service_meta,
            ..Context::default()
        };
        Some((item, context))
    }
}

/// The targets of one relation, each checked under `{key}.{relation}[{index}]`.
fn links(
    resolver: &mut Resolver<'_>,
    key: &str,
    relation: &str,
    section: &[LinkSection],
) -> Vec<Target> {
    let mut targets = Vec::new();
    for (index, link) in section.iter().enumerate() {
        let key = format!("{key}.{relation}[{index}]");
        if link
            .media_type
            .as_deref()
            .is_some_and(|t| !media_type_ok(t))
        {
            resolver.refuse(format!("{key}.type"), Rule::MediaType);
        }
        if link.title.as_deref().is_some_and(|t| !title_ok(t)) {
            resolver.refuse(format!("{key}.title"), Rule::Title);
        }
        if let Some(href) = resolver.resolve(&format!("{key}.href"), &link.href, true) {
            targets.push(Target::of(link, href));
        }
    }
    targets
}
