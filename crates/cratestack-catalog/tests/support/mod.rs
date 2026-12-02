//! The section the suites share, as a service's file would carry it (JSON here, YAML in a
//! service: the keys are the same).

#![allow(dead_code)] // each suite uses a part

use cratestack_catalog::{Catalog, CatalogSection};
use serde_json::{Value, json};

/// The example of the reference: one API with every relation, and one other catalogue.
pub fn example() -> Value {
    json!({
        "baseUrl": "https://api.example.test",
        "apis": [{
            "anchor": "/v1",
            "title": "Orders API v1",
            "serviceDesc": [{"href": "/v1/openapi.json", "type": "application/vnd.oai.openapi+json;version=3.1"}],
            "serviceDoc": [{"href": "https://docs.example.test/orders", "type": "text/html"}],
            "status": [{"href": "/healthz", "type": "application/json"}],
            "serviceMeta": [{"href": "/v1/policies", "type": "application/json", "title": "Usage policy"}],
        }],
        "catalogs": ["https://other.example.test/.well-known/api-catalog"],
    })
}

pub fn section(value: Value) -> CatalogSection {
    serde_json::from_value(value).expect("the block has the catalogue's shape")
}

pub fn catalog() -> Catalog {
    Catalog::from_section(&section(example())).expect("the example is sound")
}

/// The messages of the refusals `value` earns, one per broken rule, in file order.
pub fn refusals(value: Value) -> Vec<String> {
    Catalog::from_section(&section(value))
        .expect_err("the block breaks a rule")
        .iter()
        .map(ToString::to_string)
        .collect()
}
