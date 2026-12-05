//! Building a [`CratestackClient`] over a host [`HttpTransport`] (ADR 0025).

use std::sync::Arc;

use crate::client::core::CratestackClient;
use crate::client::http::HttpClient;
use crate::client::sealing::Sealing;
use crate::codec::HttpClientCodec;
use crate::config::ClientConfig;
use crate::state::InMemoryStateStore;
use crate::transport::HttpTransport;

impl<C> CratestackClient<C>
where
    C: HttpClientCodec,
{
    /// A client that sends every call through `transport` instead of
    /// `reqwest`: buffered calls, streams, RPC unary and batch calls, and
    /// sealed calls. Subscriptions keep their own connections (SSE,
    /// WebSocket, WebTransport) in this version.
    ///
    /// Unlike [`Self::new`], it builds no `reqwest::Client` and installs no
    /// `rustls` provider: the transport owns the connection.
    /// `config.base_url` still decides the URL each call is sent to.
    pub fn from_transport(
        config: ClientConfig,
        codec: C,
        transport: Arc<dyn HttpTransport>,
    ) -> Self {
        Self {
            http: HttpClient::Transport(transport),
            config,
            codec,
            state_store: Arc::new(InMemoryStateStore::default()),
            request_authorizer: None,
            schema_sha: None,
            idempotency: None,
            sealing: Sealing::default(),
            compact: None,
            compact_route: None,
        }
    }

    /// Send every call of this client through `transport` from now on,
    /// keeping its authorizer, envelope, state store and the rest. See
    /// [`Self::from_transport`].
    pub fn with_transport(mut self, transport: Arc<dyn HttpTransport>) -> Self {
        self.http = HttpClient::Transport(transport);
        self
    }
}
