//! Verifying a signed stream (chain mode, ADR 0006 §6) item by item, and the
//! pinned key set (§8). The JS side frames the body into top-level cbor-seq
//! items; every hash, checkpoint signature and binding check, and the key
//! set's decoding and pin check, are `cratestack-cose`'s.
//!
//! Verification is synchronous: the envelope's key resolver is a static one,
//! ready on its first poll, so no promise is needed (and `&mut self` need not
//! cross an `await`).

use std::task::{Context, Poll, Waker};

use cratestack_cose::keyset::{PinnedVerifierResolver, parse_pins};
use cratestack_cose::{ChainEnd, ChainError, ChainFrame, ChainVerifier, Checkpoint};
use js_sys::{Array, Object, Reflect, Uint8Array};
use wasm_bindgen::prelude::*;

use super::convert;
use super::envelope::ClientEnvelope;
use super::error::{self, from_error, misuse};
use super::resume;

/// The type every chain covers; the answer's `Cratestack-Payload-Type` must
/// name it exactly.
const CBOR_SEQ: &str = "application/cbor-seq";

/// Verifies one signed stream, an item at a time.
#[wasm_bindgen]
pub struct StreamOpener {
    pub(super) verifier: Option<ChainVerifier>,
}

#[wasm_bindgen]
impl ClientEnvelope {
    /// Start verifying the signed stream that answers `sealedRequest` with
    /// HTTP `status` (its `Cratestack-Payload-Type`, `responsePayloadType`,
    /// must be `application/cbor-seq`). COSE_Sign1 only: a Mac0 holder could
    /// forge the chain. `resume` is the checkpoint the request resumed
    /// (`Cratestack-Resume`, cratestack#1019): `{ frame, seq, hash }` as
    /// `StreamOpener.resumeCheckpoint` gave it, or `undefined`. The chain then
    /// continues from it.
    #[wasm_bindgen(js_name = openStream)]
    pub fn open_stream(
        &self,
        binding: &JsValue,
        sealed_request: &[u8],
        status: u16,
        response_payload_type: Option<String>,
        resume: &JsValue,
    ) -> Result<StreamOpener, JsValue> {
        let from = resume::parse(resume)?;
        let call = convert::binding(binding, &self.audience)?;
        if response_payload_type.as_deref() != Some(CBOR_SEQ) {
            return Err(error::object(error::REJECTED, ""));
        }
        let bind = call.chain_response(sealed_request, status).into_owned();
        let verifier = match &from {
            None => self.inner.chain_verifier(bind),
            Some(from) => self.inner.resumed_chain_verifier(bind, from),
        }
        .map_err(from_error)?
        .ok_or_else(|| misuse("a Mac0 envelope cannot verify a signed stream"))?;
        Ok(StreamOpener {
            verifier: Some(verifier),
        })
    }
}

#[wasm_bindgen]
impl StreamOpener {
    /// Feed one top-level cbor-seq item, exactly as received. Returns
    /// `{ kind: "item" }`, `{ kind: "covers", covered }` (a checkpoint
    /// verified) or `{ kind: "end", covered, failed? }` (the terminal
    /// checkpoint verified; `failed` is the signed error body of a producer
    /// that failed). Throws `rejected` for anything that is not the stream
    /// that was asked for; after that the opener takes nothing more.
    pub fn frame(&mut self, item: &[u8]) -> Result<JsValue, JsValue> {
        let verifier = self.verifier.as_mut().ok_or_else(spent)?;
        let result = {
            let mut future = std::pin::pin!(verifier.frame(item));
            match future
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
            {
                Poll::Ready(result) => result,
                Poll::Pending => return Err(misuse("the verifier stalled")),
            }
        };
        match result {
            Ok(frame) => Ok(event(&frame)),
            Err(refusal) => {
                self.verifier = None;
                Err(match refusal {
                    ChainError::Backend(message) => misuse(&message),
                    _ => error::object(error::REJECTED, ""),
                })
            }
        }
    }

    /// The body ended. Throws `rejected` unless the terminal checkpoint
    /// verified: a cut stream is never a short success.
    pub fn finish(&mut self) -> Result<(), JsValue> {
        self.verifier
            .take()
            .ok_or_else(spent)?
            .finish()
            .map_err(|_| error::object(error::REJECTED, ""))
    }

    /// Items hashed so far, authenticated or not.
    #[wasm_bindgen(getter)]
    pub fn items(&self) -> f64 {
        self.verifier
            .as_ref()
            .map_or(0.0, |verifier| verifier.items() as f64)
    }
}

fn spent() -> JsValue {
    misuse("the stream was refused or has ended")
}

fn event(frame: &ChainFrame) -> JsValue {
    let object = Object::new();
    let set = |name: &str, value: JsValue| {
        // Setting a property on a fresh plain object cannot fail.
        let _ = Reflect::set(&object, &name.into(), &value);
    };
    match frame {
        ChainFrame::Item => set("kind", "item".into()),
        ChainFrame::Checkpoint(Checkpoint::Covers(covered)) => {
            set("kind", "covers".into());
            set("covered", (*covered as f64).into());
        }
        ChainFrame::Checkpoint(Checkpoint::Terminal { covered, end }) => {
            set("kind", "end".into());
            set("covered", (*covered as f64).into());
            if let ChainEnd::Failed(body) = end {
                set("failed", Uint8Array::from(body.as_ref()).into());
            }
        }
    }
    object.into()
}

/// The keys of a published COSE_KeySet (the bytes served at
/// `/.well-known/cratestack/cose-keys`) whose RFC 9679 thumbprint is one of
/// `pins` (unpadded base64url strings), as the `[{ alg, bytes }]` a client
/// trusts. Throws `misuse` for a malformed key set or pin, or when none of the
/// keys is pinned.
#[wasm_bindgen(js_name = pinnedServerKeys)]
pub fn pinned_server_keys(keyset: &[u8], pins: &JsValue) -> Result<JsValue, JsValue> {
    if !Array::is_array(pins) {
        return Err(misuse("`pins` must be an array of strings"));
    }
    let pins = Array::from(pins)
        .iter()
        .map(|pin| {
            pin.as_string()
                .ok_or_else(|| misuse("`pins` must be an array of strings"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let pinned =
        PinnedVerifierResolver::from_keyset(keyset, &parse_pins(&pins).map_err(from_error)?)
            .map_err(from_error)?;
    let out = Array::new();
    for key in pinned.keys() {
        let bytes = match (key.ed25519_bytes(), key.p256_sec1_uncompressed()) {
            (Some(public), _) => public.to_vec(),
            (None, Some(point)) => point.to_vec(),
            (None, None) => return Err(misuse("a key set holds public keys only")),
        };
        let entry = Object::new();
        let _ = Reflect::set(&entry, &"alg".into(), &convert::alg_name(key.alg())?.into());
        let _ = Reflect::set(
            &entry,
            &"bytes".into(),
            &Uint8Array::from(bytes.as_slice()).into(),
        );
        out.push(&entry);
    }
    Ok(out.into())
}
