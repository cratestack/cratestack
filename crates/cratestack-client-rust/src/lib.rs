mod auth;
mod client;
mod codec;
mod config;
mod domain_error;
#[cfg(feature = "cose")]
mod envelope;
mod envelope_error;
mod error;
mod fake_support;
mod idempotency;
#[cfg(feature = "middleware")]
mod middleware;
#[cfg(feature = "cose")]
mod offline;
mod remote_refusal;
mod rpc;
mod runtime;
#[cfg(feature = "cose")]
mod server_keys;
mod state;
mod step_up;
mod streaming;
mod streaming_callback;
#[cfg(feature = "cose")]
mod streaming_chain;
#[cfg(not(feature = "cose"))]
#[path = "streaming_chain_off.rs"]
mod streaming_chain;
#[cfg(feature = "cose")]
mod streaming_chain_resume;
mod subscription;
mod task;
pub mod transport;

#[cfg(test)]
mod tests;

pub use cratestack_codec_cbor::CborCodec;
#[cfg(feature = "codec-json")]
pub use cratestack_codec_json::JsonCodec;
pub use cratestack_core::rpc::{
    RPC_BATCH_PATH, RPC_UNARY_PATH, RpcErrorBody, RpcFrameValue, RpcRequest, RpcResponseFrame,
    RpcSubscribeInput, rpc_code,
};

pub use async_trait;
pub use auth::{AuthorizationRequest, RequestAuthorizer};
pub use client::{
    CompactStart, CratestackClient, PreparedCall, RouteRef, TypedResponse, encode_path_segment,
    ensure_crypto_provider,
};
pub use codec::HttpClientCodec;
#[cfg(all(feature = "webtransport", not(target_arch = "wasm32")))]
pub use config::WebTransportEndpoint;
pub use config::{ClientConfig, DEFAULT_MAX_SSE_EVENT_BYTES};
pub use cratestack_core::ProjectionDecoder;
/// Back-compat alias — the trait moved to `cratestack-core` and was
/// renamed `ProjectionDecoder` to free up the `Projection` name for
/// the SQL value type in `cratestack-sql`.
#[deprecated(
    since = "0.4.0",
    note = "use `cratestack::ProjectionDecoder` (moved to cratestack-core) instead"
)]
pub use cratestack_core::ProjectionDecoder as Projection;
#[cfg(feature = "cose")]
pub use cratestack_cose as cose;
/// Which certificates a WebTransport listener may show (feature
/// `webtransport`): the platform's roots, or pinned SHA-256 hashes.
#[cfg(all(feature = "webtransport", not(target_arch = "wasm32")))]
pub use cratestack_webtransport::ServerTrust;
#[cfg(feature = "cose")]
pub use envelope::{ClientEnvelope, OpenedResponse, PendingResponse, SealCall, SealedCall};
pub use envelope_error::EnvelopeError;
pub use error::{ClientError, HeaderPair, QueryPair};
pub use fake_support::{UNIMPLEMENTED_CODE, replay_stream};
pub use idempotency::RequestIdempotency;
#[cfg(feature = "middleware")]
pub use middleware::MiddlewareError;
#[cfg(feature = "cose")]
pub use offline::{FlushReport, FlushStop, OfflineQueue, Rejection};
pub use remote_refusal::Challenges;
pub use rpc::batch::BatchBuilder;
pub use rpc::batch_call::{BatchHandle, BatchableCall};
pub use rpc::batch_results::BatchResults;
pub use rpc::client::RpcClient;
pub use rpc::client_batch_seq::BatchSeqOutcome;
pub use rpc::error::{RpcClientError, RpcRemoteError, RpcStream};
#[cfg(not(target_arch = "wasm32"))]
pub use runtime::handle::RuntimeHandle;
pub use runtime::wire::{
    RuntimeCodecConfig, RuntimeConfigWire, RuntimeEnvelopeConfig, RuntimeErrorCode,
    RuntimeErrorWire, RuntimeHeader, RuntimeRequestWire, RuntimeResponseWire,
    RuntimeStateStoreConfig, RuntimeTransportConfig,
};
#[cfg(feature = "cose")]
pub use server_keys::{MAX_KEY_SET_BYTES, fetch_pinned_server_keys, pin_server_keys};
pub use state::{
    ClientStateStore, InMemoryStateStore, JsonFileStateStore, PersistedClientState,
    RequestJournalEntry,
};
pub use step_up::{
    INSUFFICIENT_USER_AUTHENTICATION, StepUpError, StepUpRequired, retry_after_step_up,
};
pub use streaming::{CborSeqChunkDecoder, ClientStream};
pub use streaming_callback::RuntimeChunkWire;
#[cfg(feature = "cose")]
pub use streaming_chain::StreamConsumption;
#[cfg(feature = "cose")]
pub use streaming_chain_resume::{ResumeToken, ResumeTracker};
pub use subscription::{
    ClientSubscription, FramesMode, SubscriptionTarget, SubscriptionTransport, rpc_error_to_client,
};
pub use transport::{
    BodyStream, HttpTransport, HttpTransportError, RequestBody, TransportRequest, TransportResponse,
};
