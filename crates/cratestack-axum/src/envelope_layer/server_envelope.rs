//! [`ServerEnvelope`]: the seam between the layer and whatever verifies and
//! signs (the COSE envelope by default).

use async_trait::async_trait;
use bytes::Bytes;
use cratestack_core::{Binding, CratestackError, ResumePoint, StreamCadence, StreamSealer};

use super::opened::{OpenedRequest, SealContext, Sealed};
use super::sealed_chunks::SealedChunks;

/// What the layer needs from an envelope on the server side: open a request
/// and seal a response, each against its binding.
///
/// `cratestack_cose::CoseEnvelope` implements it (feature `cose`).
/// Implement it yourself to put a different verifier behind the same layer:
/// an envelope whose keys live in an HSM or a KMS (for COSE, a custom
/// `CoseSigner` / `CoseVerifierResolver` on a `CoseEnvelope` is usually
/// less work). The Sign1 + Mac0 composite (cratestack#1078) is
/// `CompositeEnvelope` (feature `cose`). `envelope` alone compiles no COSE crate.
///
/// It is not `cratestack_core::CratestackEnvelope`, which is `Clone` (so not
/// object-safe) and records its signer on a context; the layer runs before
/// any context exists and holds the envelope as `dyn`.
///
/// # What the layer guarantees whatever the implementation does
///
/// - `open_request` is the only way a request reaches the router as
///   "signed", and it is called for every request whose `Content-Type` is
///   `application/cose`, whether or not
///   [`is_envelope_content_type`](Self::is_envelope_content_type) says so.
/// - An `Err(CratestackError::Unauthorized(_))` becomes the layer's own
///   coarse, unsigned `401`; the message is dropped. Any other `Err` is a
///   `500` whose detail is logged, never sent.
/// - The binding passed in is built by the layer. The response binding for
///   [`seal_response`](Self::seal_response) reuses the request's values and
///   adds the request digest the layer computed (SHA-256 of the exact bytes
///   handed to `open_request`) and the status.
/// - The [`SealContext`] `open_request` returned comes back, untouched, to
///   the `seal_response` of the same request, and to no other; a response
///   to an unsigned request gets [`SealContext::empty`].
/// - A [`Sealed`] whose media type is not `application/cose` (any
///   parameters) or one this envelope claims through
///   `is_envelope_content_type` is never sent: the layer answers with an
///   unsigned `500` instead, so a response is never labelled as plain.
///
/// # What the implementation must do
///
/// - Verify **everything** the binding names (audience, method, route, path
///   parameters, query, schema digest, payload media type, bound headers)
///   and enforce replay protection before returning `Ok`. The layer cannot
///   check that a verifier verified.
/// - Return `Unauthorized` for every verification failure, and something
///   else (`Internal`, `Unavailable`) only for a local or backend failure.
/// - Return the payload exactly as signed, and the signer that actually
///   verified it (for COSE: the key's full thumbprint, never the claimed
///   `kid` alone).
///
/// # Wrapping another envelope
///
/// Delegate through the trait's fully qualified path,
/// `ServerEnvelope::open_request(&self.inner, ..)`. `CoseEnvelope` also has
/// inherent `open_request` / `seal_response` methods, its typed API (they
/// return `Opened` and `Bytes`), and method-call syntax picks those over
/// the trait's, so `self.inner.open_request(body, bind)` does not type-check
/// here (second-review item S-3).
#[cfg_attr(feature = "cose", doc = include_str!("server_envelope_example.md"))]
#[async_trait]
pub trait ServerEnvelope: Send + Sync + 'static {
    /// The envelope type this implementation claims, e.g.
    /// `application/cose; cose-type="cose-sign1"`, used for detection and
    /// build validation: `build()` refuses a value that is not a valid
    /// header value, or that the layer's own detection would not recognise
    /// on a request (`application/cose`, or a type
    /// [`is_envelope_content_type`](Self::is_envelope_content_type)
    /// claims), so a client sending it is always opened, never forwarded.
    /// The layer detects requests with those two checks, not with this
    /// value, and does not send it: each response goes out as the
    /// [`Sealed`]'s own media type, which lets a composite answer Mac0
    /// with Mac0 (cratestack#1078).
    fn media_type(&self) -> &'static str;

    /// Whether `content_type` (a request's `Content-Type`, or one `Accept`
    /// entry, parameters included) names this envelope's framing. Only
    /// needed for a framing other than `application/cose`, which the layer
    /// always recognises itself; the default recognises nothing more.
    fn is_envelope_content_type(&self, content_type: &str) -> bool {
        let _ = content_type;
        false
    }

    /// Verify `body` (the request body exactly as received) against `bind`,
    /// run the replay checks, and return the payload, the signer, and
    /// anything the response to this request must know (the
    /// [`SealContext`], e.g. that a composite answered Mac0 with Mac0).
    async fn open_request(
        &self,
        body: Bytes,
        bind: &Binding<'_>,
    ) -> Result<OpenedRequest, CratestackError>;

    /// [`open_request`](Self::open_request) against several candidate
    /// bindings that **must** differ only in `contract_sha`, the op-contract
    /// digest; any other difference (audience, route, method, path params,
    /// query, payload type, bound headers) would widen what a signature
    /// proves (the COSE envelope refuses it as misuse). Returns the opened
    /// request and the index that verified. The default tries each in turn,
    /// moving on only after the coarse `401`, so it repeats parse and key
    /// resolution per candidate; the COSE envelope overrides it to do both
    /// once and repeat only the verification. Empty `binds` is `Unauthorized`.
    async fn open_request_any(
        &self,
        body: Bytes,
        binds: &[Binding<'_>],
    ) -> Result<(OpenedRequest, usize), CratestackError> {
        let mut refused = CratestackError::Unauthorized(String::new());
        for (index, bind) in binds.iter().enumerate() {
            // A refcount bump: the next candidate needs the body again.
            match self.open_request(body.clone(), bind).await {
                Ok(opened) => return Ok((opened, index)),
                Err(error @ CratestackError::Unauthorized(_)) => refused = error,
                Err(error) => return Err(error),
            }
        }
        Err(refused)
    }

    /// Seal `payload` (the response body the router produced, CBOR) for
    /// `bind`, a response binding, with the `context` its request's
    /// `open_request` returned.
    async fn seal_response(
        &self,
        payload: &[u8],
        bind: &Binding<'_>,
        context: &SealContext,
    ) -> Result<Sealed, CratestackError>;

    /// [`seal_response`](Self::seal_response) for a payload the layer holds
    /// as `Bytes`, returned as up to three chunks so an envelope that can
    /// seal around the payload need not copy it (cratestack#1076). The
    /// default seals with `seal_response` into one chunk, so an existing
    /// implementation keeps working unchanged; the layer calls this method.
    /// An implementation that overrides it must produce the same bytes
    /// `seal_response` would, joined.
    async fn seal_response_shared(
        &self,
        payload: Bytes,
        bind: &Binding<'_>,
        context: &SealContext,
    ) -> Result<SealedChunks, CratestackError> {
        self.seal_response(&payload, bind, context)
            .await
            .map(SealedChunks::from)
    }

    /// A sealer for a **chain-mode stream** answering the request `bind`
    /// (a response binding) names, or `None` when this envelope cannot sign
    /// a stream: then a streamed answer to a signed request is the sealed
    /// `406` it has always been, and the default is `None`, so an existing
    /// implementation keeps working unchanged (ADR 0006 §6,
    /// cratestack#1008).
    ///
    /// The layer calls it only for a signed request whose `Accept` names
    /// `application/vnd.cratestack.cose-seq+cbor-seq` and whose handler
    /// answered `application/cbor-seq`, and then drives the sealer: every
    /// item through `seal_item`, `checkpoint_now` when `cadence.interval`
    /// has passed, and exactly one `finish`. An implementation must make the
    /// last frame a mandatory terminal checkpoint, so that a stream cut
    /// short is detectable. `Err` is a `500`, sealed.
    fn stream_sealer(
        &self,
        bind: &Binding<'_>,
        cadence: StreamCadence,
        context: &SealContext,
    ) -> Result<Option<Box<dyn StreamSealer>>, CratestackError> {
        let _ = (bind, cadence, context);
        Ok(None)
    }

    /// [`stream_sealer`](Self::stream_sealer) continuing from `from` (#1019).
    fn resumed_stream_sealer(
        &self,
        _bind: &Binding<'_>,
        _cadence: StreamCadence,
        _from: &ResumePoint,
    ) -> Result<Option<Box<dyn StreamSealer>>, CratestackError> {
        Ok(None)
    }

    /// Verify `checkpoint` as one **this server** issued for `bind`'s op
    /// (own key, never a client's); read its position (#1019). `Ok(None)`:
    /// cannot resume (default). Anything else not accepted: `Unauthorized`.
    async fn open_resume(
        &self,
        _bind: &Binding<'_>,
        _checkpoint: &[u8],
    ) -> Result<Option<ResumePoint>, CratestackError> {
        Ok(None)
    }
}
