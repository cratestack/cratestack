//! The rules on the URLs and the APIs of the `catalog` block: every refusal names its key and
//! never the value, and every broken rule is reported at once.

mod support;

use cratestack_catalog::{Catalog, Rule};
use serde_json::json;
use support::{example, refusals, section};

#[test]
fn an_operator_path_credentials_or_a_fragment_are_refused_naming_the_key_and_never_the_value() {
    let cases = [
        ("/admin/zzz", Rule::InternalPath),
        ("/v1/Internal/zzz", Rule::InternalPath),
        ("/metrics", Rule::InternalPath),
        ("/debug/zzz", Rule::InternalPath),
        ("/pprof/zzz", Rule::InternalPath),
        ("/actuator/zzz", Rule::InternalPath),
        // Only after percent-decoding: what a server routes, not what the file spells.
        ("/adm%69n/zzz", Rule::InternalPath),
        ("/%61dmin", Rule::InternalPath),
        ("/v1/a%2Fmetrics", Rule::InternalPath),
        ("/actuator;zzz/health", Rule::InternalPath),
        ("/v1/../admin", Rule::InternalPath),
        ("https://other.example.test/zzz/METRICS", Rule::InternalPath),
        (
            "https://user:zzz@host.example.test/readyz",
            Rule::Credentials,
        ),
        ("https://zzz@host.example.test/readyz", Rule::Credentials),
        ("/readyz#zzz", Rule::Fragment),
        ("ftp://host.example.test/zzz", Rule::NotHttpUrl),
        ("//host.example.test/zzz", Rule::NotHttpUrl),
        ("zzz", Rule::NotHttpUrl),
        ("", Rule::Empty),
        ("   ", Rule::Empty),
    ];
    for (href, rule) in cases {
        let mut value = example();
        value["apis"][0]["status"] = json!([{"href": href}]);
        let errors = Catalog::from_section(&section(value))
            .unwrap_err()
            .into_vec();
        assert_eq!(errors.len(), 1, "{href}: {errors:?}");
        assert_eq!(errors[0].key(), "catalog.apis[0].status[0].href", "{href}");
        assert_eq!(errors[0].rule(), rule, "{href}");
        let message = errors[0].to_string();
        assert_eq!(message, format!("catalog.apis[0].status[0].href: {rule}"));
        for leak in ["zzz", "admin", "Internal", "metrics", "host.example.test"] {
            assert!(!message.contains(leak), "the value leaked: {message}");
        }
    }
}

#[test]
fn every_broken_rule_is_reported_at_once() {
    let errors = refusals(json!({
        "baseUrl": "https://api.example.test",
        "maxAgeSecs": 0,
        "apis": [
            {"anchor": "/v1?x=secret-token", "title": "", "status": []},
            {"anchor": "/v2", "title": "Two",
             "serviceDoc": [{"href": "https://user:hunter2@docs.example.test/"}],
             "status": [{"href": "/admin/health"}]},
            {"anchor": "/v2", "title": "Dup",
             "serviceDoc": [{"href": "/docs#zzfrag"}],
             "status": [{"href": "/healthz", "type": "nonsense", "title": " "}]}
        ],
        "catalogs": ["/other?q=1", "/internal/.well-known/api-catalog"]
    }));
    assert_eq!(
        errors,
        [
            "catalog.maxAgeSecs: expected a whole number of seconds between 1 and 86400",
            "catalog.catalogs[0]: must not carry a query",
            "catalog.catalogs[1]: names an internal path, which a public catalogue never lists",
            "catalog.apis[0].title: expected 1 to 120 characters",
            "catalog.apis[0]: needs a serviceDesc or a serviceDoc link",
            "catalog.apis[0].status: needs a status link",
            "catalog.apis[0].anchor: must not carry a query",
            "catalog.apis[1].serviceDoc[0].href: must not carry credentials",
            "catalog.apis[1].status[0].href: names an internal path, which a public catalogue never lists",
            "catalog.apis[2].serviceDoc[0].href: must not carry a fragment",
            "catalog.apis[2].status[0].type: expected a media type such as application/json",
            "catalog.apis[2].status[0].title: expected 1 to 120 characters",
            "catalog.apis[2].anchor: is listed twice",
        ]
    );
    let all = errors.join("\n");
    assert!(!all.contains("hunter2") && !all.contains("secret-token") && !all.contains("zzfrag"));
}

#[test]
fn the_anchor_the_apis_and_the_required_relations_are_checked() {
    let mut value = example();
    value["apis"][0]["anchor"] = json!("/internal/v1");
    assert_eq!(
        refusals(value),
        ["catalog.apis[0].anchor: names an internal path, which a public catalogue never lists"]
    );

    let mut value = example();
    let api = value["apis"][0].as_object_mut().unwrap();
    api.remove("serviceDoc");
    api.remove("serviceDesc");
    assert_eq!(
        refusals(value),
        ["catalog.apis[0]: needs a serviceDesc or a serviceDoc link"]
    );

    let mut value = example();
    value["apis"] = json!([]);
    assert_eq!(refusals(value), ["catalog.apis: name at least one API"]);

    let mut value = example();
    let api = value["apis"][0].clone();
    value["apis"] = json!([api.clone(), api]);
    assert_eq!(refusals(value), ["catalog.apis[1].anchor: is listed twice"]);

    // Two spellings of one anchor are one anchor.
    let mut value = example();
    let mut other = value["apis"][0].clone();
    other["anchor"] = json!("https://api.example.test/v1");
    value["apis"].as_array_mut().unwrap().push(other);
    assert_eq!(refusals(value), ["catalog.apis[1].anchor: is listed twice"]);

    let mut value = example();
    value["apis"][0]["title"] = json!("x".repeat(121));
    assert_eq!(
        refusals(value),
        ["catalog.apis[0].title: expected 1 to 120 characters"]
    );
}
