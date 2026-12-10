//! [`FlutterClientEnvelope`]: a client's COSE envelope behind the bridge.

use std::sync::Arc;

use bytes::Bytes;
use cratestack_core::CratestackError;
use cratestack_cose::{
    CoseEnvelope, CoseSigner, Ed25519Signer, HmacSigner, StaticVerifierResolver,
};

use zeroize::{Zeroize, Zeroizing};

use super::error::FlutterCoseError;
use super::types::{
    FlutterCallBinding, FlutterCoseAlg, FlutterCoseMode, FlutterOpened, FlutterSealOptions,
    FlutterSelectorHeader, FlutterServerKey,
};
use crate::cose_outcome as outcome;

/// Seals requests and opens responses for one service.
///
/// Opaque across the bridge. The in-memory signers (an HMAC secret, an
/// Ed25519 seed) keep their key in Rust; the callback signer
/// (`esp256_external`) never has the key at all: it is in the Android
/// Keystore or the Secure Enclave and only signs. All crypto, the canonical query
/// and the AAD are `cratestack-cose`'s: this type only maps types.
#[cfg_attr(feature = "frb-glue", flutter_rust_bridge::frb(opaque))]
pub struct FlutterClientEnvelope {
    inner: CoseEnvelope,
    audience: String,
    kid: Vec<u8>,
}

impl FlutterClientEnvelope {
    /// A COSE_Mac0 envelope over a shared secret (at least 32 bytes).
    /// `alg` must be one of the HMAC algorithms.
    #[cfg_attr(feature = "frb-glue", flutter_rust_bridge::frb(sync))]
    pub fn hmac(
        alg: FlutterCoseAlg,
        secret: Vec<u8>,
        server_keys: Vec<FlutterServerKey>,
        audience: String,
        options: Option<FlutterSealOptions>,
    ) -> Result<Self, FlutterCoseError> {
        let signer = HmacSigner::new(alg.into(), secret)?;
        Self::from_signer(Arc::new(signer), server_keys, audience, options)
    }

    /// A COSE_Sign1 envelope signing with the Ed25519 key of `seed`, held
    /// in memory: for tests and service credentials, never a device key.
    #[cfg_attr(feature = "frb-glue", flutter_rust_bridge::frb(sync))]
    pub fn ed25519_seed(
        seed: Vec<u8>,
        server_keys: Vec<FlutterServerKey>,
        audience: String,
        options: Option<FlutterSealOptions>,
    ) -> Result<Self, FlutterCoseError> {
        // Both copies of the seed are wiped on drop.
        let seed = Zeroizing::new(seed);
        let key: Zeroizing<[u8; 32]> =
            Zeroizing::new(seed.as_slice().try_into().map_err(|_| {
                CratestackError::Validation("an Ed25519 seed is 32 bytes".to_owned())
            })?);
        Self::from_signer(
            Arc::new(Ed25519Signer::from_seed(&key)),
            server_keys,
            audience,
            options,
        )
    }

    /// An envelope around any signer. Not bridged: it is how the tests
    /// drive ESP256 and how a keystore signer plugs in.
    #[cfg_attr(feature = "frb-glue", flutter_rust_bridge::frb(ignore))]
    pub fn from_signer(
        signer: Arc<dyn CoseSigner>,
        mut server_keys: Vec<FlutterServerKey>,
        audience: String,
        options: Option<FlutterSealOptions>,
    ) -> Result<Self, FlutterCoseError> {
        if audience.is_empty() {
            return Err(CratestackError::Validation("the audience is empty".to_owned()).into());
        }
        let mut resolver = StaticVerifierResolver::new();
        for key in &server_keys {
            resolver = resolver.with_key(key.to_verify_key()?);
        }
        // A Mac0 server key is the shared secret: the resolver holds its own
        // (wiped) copy now.
        for key in &mut server_keys {
            key.bytes.zeroize();
        }
        let kid = signer.kid().to_vec();
        let mut builder = CoseEnvelope::client(signer.alg().mode(), signer, Arc::new(resolver));
        let options = options.unwrap_or_default();
        if let Some(iat) = options.fixed_iat {
            builder = builder.clock(move || iat);
        }
        if let Some(cti) = options.fixed_cti {
            builder = builder.cti_source(move || Ok(cti.clone()));
        }
        Ok(Self {
            inner: builder.build()?,
            audience,
            kid,
        })
    }

    /// The envelope as `cratestack-client-rust` holds it, for
    /// `FlutterRuntime::with_envelope`. A copy that shares the signer and the
    /// pinned server keys; not bridged.
    #[cfg_attr(feature = "frb-glue", flutter_rust_bridge::frb(ignore))]
    pub fn to_client_envelope(
        &self,
    ) -> Result<cratestack_client_rust::ClientEnvelope, FlutterCoseError> {
        cratestack_client_rust::ClientEnvelope::new(self.inner.clone(), self.audience.clone())
            .map_err(|error| CratestackError::Validation(error.to_string()).into())
    }

    /// COSE_Sign1 or COSE_Mac0.
    #[cfg_attr(feature = "frb-glue", flutter_rust_bridge::frb(sync, getter))]
    pub fn mode(&self) -> FlutterCoseMode {
        self.inner.mode().into()
    }

    /// The `Content-Type` (and `Accept`) of sealed bodies.
    #[cfg_attr(feature = "frb-glue", flutter_rust_bridge::frb(sync, getter))]
    pub fn media_type(&self) -> String {
        self.inner.mode().media_type().to_owned()
    }

    /// The signer's 8-byte `kid`.
    #[cfg_attr(feature = "frb-glue", flutter_rust_bridge::frb(sync, getter))]
    pub fn kid(&self) -> Vec<u8> {
        self.kid.clone()
    }

    /// The payload-type selector headers `binding` needs sent:
    /// `Cratestack-Payload-Type` when its type is not CBOR,
    /// `Cratestack-Payload-Accept` when its accept list is not just CBOR.
    /// Empty for a default call.
    #[cfg_attr(feature = "frb-glue", flutter_rust_bridge::frb(sync))]
    pub fn selector_headers(
        &self,
        binding: FlutterCallBinding,
    ) -> Result<Vec<FlutterSelectorHeader>, FlutterCoseError> {
        let call = binding.with_audience(&self.audience)?;
        Ok(call
            .selector_headers()
            .into_iter()
            .map(|(name, value)| FlutterSelectorHeader {
                name: name.to_owned(),
                value,
            })
            .collect())
    }

    /// Seal `payload` (already encoded as the binding's payload type) as
    /// the request described by `binding`.
    pub async fn seal_request(
        &self,
        payload: Vec<u8>,
        binding: FlutterCallBinding,
    ) -> Result<Vec<u8>, FlutterCoseError> {
        let call = binding.with_audience(&self.audience)?;
        // Scoped so a keystore signer's cancelled / timed out / failed
        // outcome reaches Dart as itself, not as the opaque seal error.
        let sealed = outcome::scoped(self.inner.seal_request(&payload, &call.request())).await?;
        Ok(sealed.to_vec())
    }

    /// Open the response `body` to `sealed_request` (the exact bytes that
    /// were sent), which came back with HTTP `status`.
    /// `response_payload_type` is the response's `Cratestack-Payload-Type`
    /// header (`None`: CBOR); it must be one of the binding's
    /// `payload_accept`, or the answer is refused as `Rejected`.
    pub async fn open_response(
        &self,
        body: Vec<u8>,
        binding: FlutterCallBinding,
        sealed_request: Vec<u8>,
        status: u16,
        response_payload_type: Option<String>,
    ) -> Result<FlutterOpened, FlutterCoseError> {
        let call = binding.with_audience(&self.audience)?;
        let bind = call.response_for(&sealed_request, status, response_payload_type.as_deref())?;
        let opened = self.inner.open_response(Bytes::from(body), &bind).await?;
        FlutterOpened::new(opened, &bind.payload_media_type)
    }
}
