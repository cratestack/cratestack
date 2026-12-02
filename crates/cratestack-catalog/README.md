# cratestack-catalog

The [RFC 9727](https://www.rfc-editor.org/rfc/rfc9727) API catalogue for a CrateStack service:
`GET` and `HEAD /.well-known/api-catalog`, answered with an
[RFC 9264](https://www.rfc-editor.org/rfc/rfc9264) linkset that lists the service's APIs and, for
each, its `service-desc`, `service-doc`, `status` and `service-meta` links.

It is a library you mount by hand beside the generated routes, not schema codegen. Reach it through
the `catalog` feature of `cratestack-pg` or `cratestack-api` (re-exported as `cratestack::catalog`),
or depend on it directly. `cratestack-client` and `cratestack-sqlite` do not offer it.

```toml
cratestack = { package = "cratestack-api", version = "0.20", features = ["catalog"] }
```

## The `catalog` block

Put a `catalog` block in the service's configuration file and deserialize it into
`CatalogSection`. Keys are camelCase; an unknown key is refused at every level.

```yaml
catalog:
  baseUrl: https://api.example.test        # the public origin, no path
  maxAgeSecs: 300                          # optional, 1 to 86400, default 300
  catalogs:                                # optional: other catalogues (api-catalog)
    - https://other.example.test/.well-known/api-catalog
  apis:
    - anchor: /v1                          # the API's root; no query, no fragment
      title: Orders API v1
      serviceDesc: [{ href: /v1/openapi.json, type: application/vnd.oai.openapi+json;version=3.1 }]
      serviceDoc:  [{ href: https://docs.example.test/orders, type: text/html }]
      status:      [{ href: /healthz, type: application/json }]          # required
      serviceMeta: [{ href: /v1/policies, type: application/json, title: Usage policy }]
```

A `/path` is resolved against `baseUrl`, so every URL in the document is absolute.

## Serve it

```rust,ignore
use cratestack::catalog::Catalog;

// At start: check the block and build the answer once.
let catalog = Catalog::from_section(&config.catalog)?;

// axum (feature `axum`, on by default): merge it outside any authentication layer.
let app = Router::new().merge(catalog.router()).merge(api);

// Without axum: answer from the method and the request headers.
let response: http::Response<bytes::Bytes> = catalog.response(&method, &headers);
```

| Request | Answer |
|---|---|
| `GET` | `200`, the document, `Content-Type: application/linkset+json; profile="https://www.rfc-editor.org/info/rfc9727"`, `Link: <…/.well-known/api-catalog>; rel="api-catalog"`, `Cache-Control: public, max-age=N`, `ETag`, `X-Content-Type-Options: nosniff` |
| `HEAD` | the headers of `GET`, no body |
| `If-None-Match` naming the `ETag` (weak comparison, or `*`) | `304`, no body |
| any other method | `405`, `Allow: GET, HEAD` |

The `ETag` is the first 128 bits of the body's SHA-256, so every replica and every restart serving
the same block answers with the same tag.

## The rules

`CatalogSection::rules(prefix)` returns every rule the block breaks; `Catalog::from_section` runs
the same rules. Each `CatalogError` names the key (`catalog.apis[1].status[0].href`) and a `Rule`,
and never the value, so a credential written by mistake does not reach a log.

- `baseUrl` is a bare `http(s)` origin: no path, query, fragment or credentials.
- At least one API; each has a title of 1 to 120 characters, a `status` link, and a `serviceDesc`
  or a `serviceDoc` link. No two APIs share an anchor.
- Every URL is an absolute `http(s)` URL or a `/path`, with no credentials and no fragment. An
  anchor and a catalogue URL carry no query; a link may.
- No URL names an operator path segment: `admin`, `internal`, `metrics`, `debug`, `pprof`,
  `actuator`, in any case, compared after percent-decoding (`/adm%69n`, `/%61dmin`,
  `/v1/a%2Fmetrics`) and without a `;parameter` suffix (`/actuator;x/health`).
- A link's `type` looks like a media type; its `title` is 1 to 120 characters.
- `maxAgeSecs` is between 1 and 86400.

## Features

| Feature | Default | What it adds |
|---|---|---|
| `axum` | on | `Catalog::router`, the mountable `axum::Router` |

## Not yet

The `service-desc` link is written by hand. Filling it from the schema (an OpenAPI document the
framework generates) is a later step.
