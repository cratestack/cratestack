//! The axum route, behind this crate's `axum` feature (on by default).

use axum::Router;
use axum::body::Body;
use axum::extract::State;
use axum::routing::any;
use http::{HeaderMap, Method, Response};

use crate::{Catalog, WELL_KNOWN_PATH};

impl Catalog {
    /// The route on [`WELL_KNOWN_PATH`], answering every method through
    /// [`response`](Self::response), so a `POST` gets this crate's `405` with `Allow: GET, HEAD`.
    ///
    /// Merge it beside the service's own routes, outside any authentication layer: the catalogue
    /// is public.
    ///
    /// ```text
    /// let app = Router::new()
    ///     .merge(catalog.router())
    ///     .merge(api.layer(auth));
    /// ```
    pub fn router(&self) -> Router {
        Router::new()
            .route(WELL_KNOWN_PATH, any(serve))
            .with_state(self.clone())
    }
}

async fn serve(
    State(catalog): State<Catalog>,
    method: Method,
    headers: HeaderMap,
) -> Response<Body> {
    catalog.response(&method, &headers).map(Body::from)
}
