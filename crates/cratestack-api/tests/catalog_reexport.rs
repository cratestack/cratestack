//! The `catalog` feature re-exports `cratestack-catalog` as `cratestack::catalog`, with its axum
//! route, so a `db = None` service mounts `/.well-known/api-catalog` beside its generated routes
//! without a second dependency.

use cratestack::catalog::{ApiSection, Catalog, CatalogSection, LinkSection, WELL_KNOWN_PATH};

#[test]
fn the_facade_reaches_the_catalogue_and_its_router() {
    let section = CatalogSection {
        base_url: "https://api.example.test".to_owned(),
        apis: vec![ApiSection {
            anchor: "/v1".to_owned(),
            title: "Orders API v1".to_owned(),
            service_doc: vec![LinkSection::new("https://docs.example.test/orders")],
            status: vec![LinkSection::new("/healthz")],
            ..ApiSection::default()
        }],
        ..CatalogSection::default()
    };
    let catalog = Catalog::from_section(&section).expect("the section is sound");
    assert_eq!(
        catalog.url(),
        format!("https://api.example.test{WELL_KNOWN_PATH}")
    );
    let _router: cratestack::axum::Router = catalog.router();
}
