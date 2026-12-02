//! The document: RFC 9264's linkset with RFC 9727's relations, every URL absolute, an empty
//! relation left out, and a body (and so an `ETag`) that depends on the section alone.

mod support;

use cratestack_catalog::{
    ApiSection, Catalog, CatalogSection, DEFAULT_MAX_AGE_SECS, LinkSection, WELL_KNOWN_PATH,
};
use serde_json::{Value, json};
use support::{catalog, example, section};

#[test]
fn the_document_is_a_linkset_of_absolute_urls_with_the_catalogue_first() {
    let document: Value = serde_json::from_slice(catalog().body()).unwrap();
    assert_eq!(
        document,
        json!({"linkset": [
            {
                "anchor": "https://api.example.test/.well-known/api-catalog",
                "item": [{"href": "https://api.example.test/v1", "title": "Orders API v1"}],
                "api-catalog": [{"href": "https://other.example.test/.well-known/api-catalog"}]
            },
            {
                "anchor": "https://api.example.test/v1",
                "service-desc": [{"href": "https://api.example.test/v1/openapi.json", "type": "application/vnd.oai.openapi+json;version=3.1"}],
                "service-doc": [{"href": "https://docs.example.test/orders", "type": "text/html"}],
                "status": [{"href": "https://api.example.test/healthz", "type": "application/json"}],
                "service-meta": [{"href": "https://api.example.test/v1/policies", "type": "application/json", "title": "Usage policy"}]
            }
        ]})
    );
}

#[test]
fn an_empty_relation_is_left_out_and_a_link_may_carry_a_query() {
    let mut value = example();
    let api = value["apis"][0].as_object_mut().unwrap();
    api.remove("serviceDesc");
    api.remove("serviceMeta");
    api.insert("status".into(), json!([{"href": "/healthz?verbose=1"}]));
    value.as_object_mut().unwrap().remove("catalogs");
    let catalog = Catalog::from_section(&section(value)).unwrap();
    let document: Value = serde_json::from_slice(catalog.body()).unwrap();
    assert_eq!(
        document["linkset"][0],
        json!({"anchor": "https://api.example.test/.well-known/api-catalog",
               "item": [{"href": "https://api.example.test/v1", "title": "Orders API v1"}]})
    );
    assert_eq!(
        document["linkset"][1],
        json!({"anchor": "https://api.example.test/v1",
               "service-doc": [{"href": "https://docs.example.test/orders", "type": "text/html"}],
               "status": [{"href": "https://api.example.test/healthz?verbose=1"}]})
    );
}

#[test]
fn the_url_is_the_origin_and_the_well_known_path() {
    for base in ["https://api.example.test", "https://api.example.test/"] {
        let mut value = example();
        value["baseUrl"] = json!(base);
        let catalog = Catalog::from_section(&section(value)).unwrap();
        assert_eq!(
            catalog.url(),
            format!("https://api.example.test{WELL_KNOWN_PATH}")
        );
    }
    let mut value = example();
    value["baseUrl"] = json!("http://127.0.0.1:8080");
    let catalog = Catalog::from_section(&section(value)).unwrap();
    assert_eq!(
        catalog.url(),
        "http://127.0.0.1:8080/.well-known/api-catalog"
    );
}

#[test]
fn the_same_section_gives_the_same_etag_and_a_change_gives_another() {
    let first = catalog();
    let again = catalog();
    assert_eq!(first.body(), again.body());
    assert_eq!(first.etag(), again.etag());
    let tag = first.etag().to_str().unwrap();
    assert!(
        tag.len() == 34 && tag.starts_with('"') && tag.ends_with('"'),
        "{tag}"
    );

    let mut changed = example();
    changed["apis"][0]["title"] = json!("Orders API v1.1");
    let changed = Catalog::from_section(&section(changed)).unwrap();
    assert_ne!(changed.body(), first.body());
    assert_ne!(changed.etag(), first.etag());
}

#[test]
fn a_section_built_in_code_equals_the_same_section_read_from_a_file() {
    let built = CatalogSection {
        base_url: "https://api.example.test".into(),
        apis: vec![ApiSection {
            anchor: "/v1".into(),
            title: "Orders API v1".into(),
            service_desc: vec![
                LinkSection::new("/v1/openapi.json")
                    .with_media_type("application/vnd.oai.openapi+json;version=3.1"),
            ],
            service_doc: vec![
                LinkSection::new("https://docs.example.test/orders").with_media_type("text/html"),
            ],
            status: vec![LinkSection::new("/healthz").with_media_type("application/json")],
            service_meta: vec![
                LinkSection::new("/v1/policies")
                    .with_media_type("application/json")
                    .with_title("Usage policy"),
            ],
        }],
        catalogs: vec!["https://other.example.test/.well-known/api-catalog".into()],
        max_age_secs: None,
    };
    assert_eq!(built, section(example()));
    assert_eq!(
        Catalog::from_section(&built).unwrap().body(),
        catalog().body()
    );
    // And it writes back to the same file shape.
    assert_eq!(serde_json::to_value(&built).unwrap(), example());
}

#[test]
fn max_age_defaults_to_five_minutes() {
    assert_eq!(DEFAULT_MAX_AGE_SECS, 300);
    let debug = format!("{:?}", catalog());
    assert!(
        debug.contains("https://api.example.test/.well-known/api-catalog"),
        "{debug}"
    );
}
