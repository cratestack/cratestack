//! The napi classes around [`Opener`] and the pinned key set. No logic of
//! their own.

use napi::bindgen_prelude::Uint8Array;
use napi_derive::napi;

use super::fail::Fail;
use super::inputs::{BindingInput, ServerKeyInput, binding};
use super::pinned::pinned_server_keys;
use super::shell::ClientEnvelope;
use super::stream::{Event, Opener, checkpoint};

fn failure(fail: Fail) -> napi::Error<String> {
    napi::Error::new(fail.code.to_owned(), fail.message)
}

#[napi]
impl ClientEnvelope {
    /// Start verifying the signed stream that answers `sealedRequest` with
    /// HTTP `status` (its `Cratestack-Payload-Type` must be
    /// `application/cbor-seq`). COSE_Sign1 only: a Mac0 holder could forge the
    /// chain. `resume` is the checkpoint the request resumed
    /// (`Cratestack-Resume`): the chain then continues from it.
    #[napi(catch_unwind)]
    pub fn open_stream(
        &self,
        binding_: BindingInput,
        sealed_request: Uint8Array,
        status: u16,
        response_payload_type: Option<String>,
        resume: Option<ResumeCheckpointInput>,
    ) -> napi::Result<StreamOpener, String> {
        let from = resume
            .map(|kept| checkpoint(&kept.frame, kept.seq, &kept.hash))
            .transpose()
            .map_err(failure)?;
        self.inner
            .open_stream(
                &binding(binding_),
                &sealed_request,
                status,
                response_payload_type.as_deref(),
                from.as_ref(),
            )
            .map(|inner| StreamOpener { inner })
            .map_err(failure)
    }
}

/// A checkpoint kept to resume a stream from (`StreamOpener.resumeCheckpoint`).
#[napi(object)]
pub struct ResumeCheckpointInput {
    /// The checkpoint as received; `Cratestack-Resume` carries it, base64url.
    pub frame: Uint8Array,
    /// The items it covers.
    pub seq: f64,
    /// The running hash the resumed chain continues from.
    pub hash: Uint8Array,
}

/// One framed item, as the verifier understood it.
#[napi(object)]
pub struct StreamEventOutput {
    /// `"item"`, `"covers"` (a checkpoint verified) or `"end"` (the terminal
    /// checkpoint verified).
    pub kind: String,
    /// The items a verified checkpoint covers.
    pub covered: Option<i64>,
    /// `"end"` of a producer that failed: the signed error body, a CBOR map.
    pub failed: Option<Uint8Array>,
}

/// Verifies one signed stream, an item at a time.
#[napi]
pub struct StreamOpener {
    pub(super) inner: Opener,
}

#[napi]
impl StreamOpener {
    /// Feed one top-level cbor-seq item, exactly as received. Throws
    /// `rejected` for anything that is not the stream that was asked for.
    #[napi(catch_unwind)]
    pub fn frame(&mut self, item: Uint8Array) -> napi::Result<StreamEventOutput, String> {
        let event = self.inner.frame(&item).map_err(failure)?;
        Ok(match event {
            Event::Item => StreamEventOutput {
                kind: "item".to_owned(),
                covered: None,
                failed: None,
            },
            Event::Covers(covered) => StreamEventOutput {
                kind: "covers".to_owned(),
                covered: Some(covered as i64),
                failed: None,
            },
            Event::End { covered, failed } => StreamEventOutput {
                kind: "end".to_owned(),
                covered: Some(covered as i64),
                failed: failed.map(Uint8Array::from),
            },
        })
    }

    /// The body ended. Throws `rejected` unless the terminal checkpoint
    /// verified: a cut stream is never a short success.
    #[napi(catch_unwind)]
    pub fn finish(&mut self) -> napi::Result<(), String> {
        self.inner.finish().map_err(failure)
    }

    /// The latest checkpoint that verified and that a server will take back
    /// to continue the stream (`@stream(resumable)`), or `undefined`.
    #[napi(getter)]
    pub fn resume_checkpoint(&self) -> Option<ResumeCheckpointInput> {
        let kept = self.inner.resume_checkpoint()?;
        Some(ResumeCheckpointInput {
            frame: Uint8Array::from(kept.frame.to_vec()),
            seq: kept.seq as f64,
            hash: Uint8Array::from(kept.hash.to_vec()),
        })
    }

    /// Items hashed so far, authenticated or not.
    #[napi(getter)]
    pub fn items(&self) -> i64 {
        self.inner.items() as i64
    }
}

/// The keys of a published COSE_KeySet that were pinned at enrolment.
#[napi(js_name = "pinnedServerKeys", catch_unwind)]
pub fn pinned_server_keys_of(
    keyset: Uint8Array,
    pins: Vec<String>,
) -> napi::Result<Vec<ServerKeyInput>, String> {
    pinned_server_keys(&keyset, &pins)
        .map(|keys| {
            keys.into_iter()
                .map(|key| ServerKeyInput {
                    alg: key.alg,
                    bytes: Uint8Array::from(key.bytes),
                })
                .collect()
        })
        .map_err(failure)
}
