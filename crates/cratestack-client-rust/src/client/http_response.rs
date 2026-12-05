//! [`HttpResponse`]: an answer from any of the client's transports, read
//! the same way by every send path.

use bytes::{Bytes, BytesMut};
use futures_util::StreamExt;
use reqwest::header::HeaderMap;
use reqwest::{StatusCode, Url};

use crate::error::ClientError;
use crate::transport::TransportResponse;

/// The bytes of an answer as they arrive, with the client's own error.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) type ResponseBytes =
    std::pin::Pin<Box<dyn futures_util::Stream<Item = Result<Bytes, ClientError>> + Send>>;
/// The bytes of an answer as they arrive, with the client's own error.
#[cfg(target_arch = "wasm32")]
pub(crate) type ResponseBytes =
    std::pin::Pin<Box<dyn futures_util::Stream<Item = Result<Bytes, ClientError>>>>;

pub(crate) enum HttpResponse {
    /// From `reqwest`, plain or through a middleware.
    Reqwest(reqwest::Response),
    /// From a host [`HttpTransport`](crate::HttpTransport), with the URL it
    /// was sent to: a transport follows no redirect.
    Transport(Url, TransportResponse),
}

impl HttpResponse {
    pub(crate) fn status(&self) -> StatusCode {
        match self {
            Self::Reqwest(response) => response.status(),
            Self::Transport(_, response) => response.status,
        }
    }

    pub(crate) fn headers(&self) -> &HeaderMap {
        match self {
            Self::Reqwest(response) => response.headers(),
            Self::Transport(_, response) => &response.headers,
        }
    }

    /// The URL that answered.
    #[cfg_attr(not(feature = "cose"), allow(dead_code))]
    pub(crate) fn url(&self) -> &Url {
        match self {
            Self::Reqwest(response) => response.url(),
            Self::Transport(url, _) => url,
        }
    }

    /// The `Content-Type` of the answer, or `""`.
    pub(crate) fn content_type(&self) -> String {
        self.headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned()
    }

    /// The whole body.
    pub(crate) async fn bytes(self) -> Result<Bytes, ClientError> {
        match self {
            Self::Reqwest(response) => response.bytes().await.map_err(ClientError::from),
            Self::Transport(_, response) => {
                let mut body = response.body;
                let mut all = BytesMut::new();
                while let Some(chunk) = body.next().await {
                    all.extend_from_slice(&chunk.map_err(ClientError::HttpTransport)?);
                }
                Ok(all.freeze())
            }
        }
    }

    /// The body as it arrives.
    pub(crate) fn bytes_stream(self) -> ResponseBytes {
        match self {
            Self::Reqwest(response) => Box::pin(
                response
                    .bytes_stream()
                    .map(|chunk| chunk.map_err(ClientError::from)),
            ),
            Self::Transport(_, response) => Box::pin(
                response
                    .body
                    .map(|chunk| chunk.map_err(ClientError::HttpTransport)),
            ),
        }
    }
}
