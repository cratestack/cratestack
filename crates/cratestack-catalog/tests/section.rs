//! The section as a whole: the origin, the cache lifetime, where the section sits in the file, the
//! error list, and the keys serde accepts.

mod support;

use cratestack_catalog::{Catalog, CatalogSection, Rule};
use serde_json::json;
use support::{example, refusals, section};

#[test]
fn a_sound_section_breaks_no_rule() {
    assert!(section(example()).rules("catalog").is_empty());
}

#[test]
fn the_origin_is_a_bare_http_origin_and_without_it_nothing_else_is_checked() {
    for (base, rule) in [
        ("https://zzz.example.test/path", Rule::BaseUrlNotOrigin),
        ("https://u:zzz@host.example.test", Rule::BaseUrlNotOrigin),
        ("https://zzz.example.test?q=1", Rule::BaseUrlNotOrigin),
        ("https://zzz.example.test#f", Rule::BaseUrlNotOrigin),
        ("ftp://zzz.example.test", Rule::BaseUrlNotOrigin),
        ("zzz nonsense", Rule::BaseUrlUnparsable),
        ("", Rule::BaseUrlUnparsable),
    ] {
        let mut value = example();
        value["baseUrl"] = json!(base);
        value["apis"] = json!([]);
        let errors = Catalog::from_section(&section(value))
            .unwrap_err()
            .into_vec();
        assert_eq!(errors.len(), 1, "{base}: {errors:?}");
        assert_eq!(
            (errors[0].key(), errors[0].rule()),
            ("catalog.baseUrl", rule)
        );
        assert!(!errors[0].to_string().contains("zzz"), "{}", errors[0]);
    }
}

#[test]
fn max_age_is_within_one_second_and_one_day() {
    for good in [1, 60, 86_400] {
        let mut value = example();
        value["maxAgeSecs"] = json!(good);
        assert!(section(value).rules("catalog").is_empty(), "{good}");
    }
    for bad in [0, 86_401] {
        let mut value = example();
        value["maxAgeSecs"] = json!(bad);
        assert_eq!(
            refusals(value),
            ["catalog.maxAgeSecs: expected a whole number of seconds between 1 and 86400"]
        );
    }
}

#[test]
fn the_prefix_is_the_place_of_the_section_in_the_file() {
    let mut value = example();
    value["apis"][0]["status"] = json!([{"href": "/metrics"}]);
    let section = section(value);
    let rules = section.rules("config.catalog");
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].key(), "config.catalog.apis[0].status[0].href");
    let errors = Catalog::from_section_at(&section, "config.catalog").unwrap_err();
    assert_eq!(errors.as_slice(), rules.as_slice());
}

#[test]
fn the_error_list_prints_one_refusal_per_line_and_is_an_error() {
    let mut value = example();
    value["apis"][0]["status"] = json!([{"href": "/metrics"}, {"href": "/admin"}]);
    let errors = Catalog::from_section(&section(value)).unwrap_err();
    let boxed: Box<dyn std::error::Error> = Box::new(errors.clone());
    assert_eq!(
        boxed.to_string(),
        "catalog.apis[0].status[0].href: names an internal path, which a public catalogue never lists\n\
         catalog.apis[0].status[1].href: names an internal path, which a public catalogue never lists"
    );
    assert_eq!((&errors).into_iter().count(), 2);
}

#[test]
fn an_unknown_key_is_refused_at_every_level() {
    let mut value = example();
    value["extra"] = json!(1);
    assert!(serde_json::from_value::<CatalogSection>(value).is_err());
    let mut value = example();
    value["apis"][0]["rel"] = json!("x");
    assert!(serde_json::from_value::<CatalogSection>(value).is_err());
    let mut value = example();
    value["apis"][0]["status"][0]["rel"] = json!("x");
    assert!(serde_json::from_value::<CatalogSection>(value).is_err());
    // snake_case is not the key style.
    let value = json!({"base_url": "https://a.test", "apis": []});
    assert!(serde_json::from_value::<CatalogSection>(value).is_err());
}
