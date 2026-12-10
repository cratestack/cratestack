//! The tower plumbing of [`CborOnlyLayer`].

use std::convert::Infallible;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use axum::extract::Request;
use axum::response::Response;
use tower::{Layer, Service};

use super::guard::admit;

/// The layer; see the [module docs](super).
#[derive(Debug, Clone, Copy, Default)]
pub struct CborOnlyLayer;

impl CborOnlyLayer {
    pub fn new() -> Self {
        Self
    }
}

impl<S> Layer<S> for CborOnlyLayer {
    type Service = CborOnlyService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        CborOnlyService { inner }
    }
}

/// The service [`CborOnlyLayer`] wraps another in.
#[derive(Debug, Clone)]
pub struct CborOnlyService<S> {
    inner: S,
}

impl<S> Service<Request> for CborOnlyService<S>
where
    S: Service<Request, Response = Response, Error = Infallible>,
    S::Future: Send + 'static,
{
    type Response = Response;
    type Error = Infallible;
    type Future = Pin<Box<dyn Future<Output = Result<Response, Infallible>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Infallible>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: Request) -> Self::Future {
        match admit(req) {
            Ok(req) => Box::pin(self.inner.call(req)),
            Err(refusal) => Box::pin(std::future::ready(Ok(*refusal))),
        }
    }
}
