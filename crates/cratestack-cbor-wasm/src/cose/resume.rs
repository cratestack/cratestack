//! Resuming a signed stream (ADR 0006 §6, cratestack#1019): the checkpoint a
//! verifier keeps, as `{ frame, seq, hash }`, and the one `openStream` takes
//! back. Both are plain data; the chain and its hash are `cratestack-cose`'s.

use bytes::Bytes;
use cratestack_cose::ResumeCheckpoint;
use js_sys::{Object, Reflect, Uint8Array};
use wasm_bindgen::prelude::*;

use super::error::misuse;
use super::stream::StreamOpener;

#[wasm_bindgen]
impl StreamOpener {
    /// The latest checkpoint that verified and that a server will take back
    /// to continue the stream (`@stream(resumable)`): `{ frame, seq, hash }`,
    /// or `undefined`. Only a verified checkpoint is ever kept.
    #[wasm_bindgen(getter, js_name = resumeCheckpoint)]
    pub fn resume_checkpoint(&self) -> JsValue {
        let Some(kept) = self.verifier.as_ref().and_then(|v| v.resume_checkpoint()) else {
            return JsValue::UNDEFINED;
        };
        let object = Object::new();
        let set = |name: &str, value: JsValue| {
            // Setting a property on a fresh plain object cannot fail.
            let _ = Reflect::set(&object, &name.into(), &value);
        };
        set("frame", Uint8Array::from(kept.frame.as_ref()).into());
        set("seq", (kept.seq as f64).into());
        set("hash", Uint8Array::from(kept.hash.as_slice()).into());
        object.into()
    }
}

/// The checkpoint `value` holds (`undefined` and `null`: none). A shape that
/// is not `{ frame, seq, hash }` is `misuse`; the server judges the rest.
pub(super) fn parse(value: &JsValue) -> Result<Option<ResumeCheckpoint>, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(None);
    }
    let bad = || misuse("a resume checkpoint is { frame, seq, hash }");
    let field = |name: &str| Reflect::get(value, &name.into()).map_err(|_| bad());
    let bytes = |name: &str| -> Result<Vec<u8>, JsValue> {
        field(name)?
            .dyn_into::<Uint8Array>()
            .map(|array| array.to_vec())
            .map_err(|_| bad())
    };
    let frame = bytes("frame")?;
    let hash: [u8; 32] = bytes("hash")?
        .try_into()
        .map_err(|_| misuse("a resume checkpoint's `hash` must be 32 bytes"))?;
    let seq = field("seq")?
        .as_f64()
        .filter(|seq| seq.fract() == 0.0 && (0.0..=9_007_199_254_740_991.0).contains(seq))
        .ok_or_else(|| misuse("a resume checkpoint's `seq` must be a non-negative integer"))?;
    if frame.is_empty() {
        return Err(misuse("a resume checkpoint's `frame` must not be empty"));
    }
    Ok(Some(ResumeCheckpoint {
        frame: Bytes::from(frame),
        seq: seq as u64,
        hash,
    }))
}
