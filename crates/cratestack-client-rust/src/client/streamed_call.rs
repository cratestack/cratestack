//! A streamed call's request and pump, plain or signed (cratestack#1009).

use reqwest::Method;

use super::compact_wire::ItemTranscoder;
use crate::client::core::CratestackClient;
use crate::codec::HttpClientCodec;
use crate::error::{ClientError, HeaderPair};
use crate::streaming::pump_streamed_response_typed;
use crate::streaming_chain::ChainStream;

/// What a streamed call hands to its pump: the response, the compact item
/// rewrite of a plain call, and the chain of a signed one.
pub(crate) type Streamed = (
    crate::client::http::HttpResponse,
    Option<ItemTranscoder>,
    Option<ChainStream>,
);

impl<C> CratestackClient<C>
where
    C: HttpClientCodec,
{
    /// A list or RPC streamed call's request. Plain as
    /// `request_streamed_compact`, which still refuses an envelope (a
    /// subscription or a raw stream is not a chain); with a Sign1 envelope
    /// the request is sealed and the answer is a verified chain.
    pub(crate) async fn request_streamed_call(
        &self,
        method: Method,
        path: &str,
        body: Option<Vec<u8>>,
        headers: &[HeaderPair<'_>],
        accept: &'static str,
    ) -> Result<Streamed, ClientError> {
        #[cfg(feature = "cose")]
        if self.sealing.envelope.is_some() {
            return self.request_chain_stream(method, path, body, headers).await;
        }
        let (response, items) = self
            .request_streamed_compact(method, path, body, None, headers, accept, true)
            .await?;
        Ok((response, items, None))
    }
}

/// Spawn the pump of one streamed call over `streamed`, plain or chained.
pub(crate) fn spawn_pump<C, T, E, F>(
    codec: C,
    streamed: Streamed,
    tx: tokio::sync::mpsc::Sender<Result<T, E>>,
    convert_error: F,
) where
    C: HttpClientCodec,
    T: serde::de::DeserializeOwned + Send + 'static,
    E: Send + 'static,
    F: Fn(ClientError) -> E + Send + 'static,
{
    let (response, items, chain) = streamed;
    match chain {
        Some(chain) => crate::task::spawn(chain.pump(response.bytes_stream(), tx, convert_error)),
        None => crate::task::spawn(pump_streamed_response_typed::<C, T, E, F>(
            codec,
            response,
            tx,
            convert_error,
            items,
        )),
    };
}
