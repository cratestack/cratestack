//! Boundary scanner for `application/cbor-seq` streams.

use std::sync::Mutex;

use cratestack_client_rust::{CborSeqChunkDecoder, RuntimeErrorCode};
use cratestack_core::rpc::StreamFrameKind;

use crate::types::{FlutterRuntimeError, FlutterStreamFrame, FlutterStreamFrameKind};

/// Stateful boundary scanner for `application/cbor-seq` streams,
/// exposed for Flutter apps that prefer to run the HTTP request
/// themselves (via `dio`, `http`, or platform-native networking) and
/// only delegate the hard part — frame boundary detection across
/// arbitrary chunk sizes — to Rust.
///
/// Typical use with `dio`:
///
/// ```text
/// final decoder = FlutterCborSeqDecoder();
/// final response = await dio.post<ResponseBody>(
///   '/rpc/$opId',
///   data: input,
///   options: Options(
///     responseType: ResponseType.stream,
///     headers: {'Accept': 'application/cbor-seq', 'Content-Type': 'application/cbor'},
///   ),
/// );
/// await for (final chunk in response.data!.stream) {
///   final items = await decoder.feed(Uint8List.fromList(chunk));
///   for (final item in items) {
///     final json = await cborDecodeJson(bytes: item); // crate::cbor, native
///     controller.add(jsonDecode(json));
///   }
/// }
/// if (decoder.pendingLen() > 0) {
///   controller.addError('truncated final cbor-seq frame');
/// }
/// ```
///
/// This is strictly a *decode* helper — it does no I/O. The HTTP
/// request, cancellation, retry, and interceptor concerns live with
/// the Dart-side HTTP client. The boundary-detection logic stays in
/// Rust because it's where `minicbor::Decoder::skip` already lives.
///
/// Solves a different problem than [`crate::cbor`] (cratestack#563):
/// this type finds item *boundaries* in the stream; `crate::cbor::decode_json`
/// decodes the bytes of each item once found — the two compose, as shown
/// above, rather than overlapping. (Before `crate::cbor` existed, this
/// doc comment recommended "any pure-Dart CBOR package" for that step;
/// prefer the native decoder now.)
///
/// For Flutter apps that want HTTP-and-decoding to stay in Rust, use
/// [`crate::FlutterRuntime::execute_streamed`] /
/// [`crate::FlutterRuntime::rpc_call_streamed`] instead — those
/// package the HTTP request, this decoder, and the
/// [`crate::FlutterChunkWire`] callback into one entrypoint.
pub struct FlutterCborSeqDecoder {
    inner: Mutex<CborSeqChunkDecoder>,
}

impl FlutterCborSeqDecoder {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(CborSeqChunkDecoder::new()),
        }
    }

    /// Feed one chunk of bytes from the HTTP response body. Returns
    /// the bytes of every complete top-level CBOR item now available.
    /// Any trailing bytes that don't yet form a complete item stay
    /// buffered for the next call.
    ///
    /// Each returned `Vec<u8>` is one CBOR-encoded item — decode it on
    /// the Dart side with any pure-Dart CBOR package. An item that
    /// starts with `Tag(48900)` is the stream's unsigned error sentinel
    /// (the consumer reads it by its leading tag, as the generated Dart
    /// adapter does); use [`feed_frames`](Self::feed_frames) to get it
    /// classified.
    ///
    /// This is the *unsigned* consumer: the Flutter runtime does not
    /// verify signed chains yet (cratestack#1009), so a `Tag(48901)`
    /// checkpoint is refused with a codec error rather than returned as
    /// an item, the same refusal the Dart HTTP adapter makes. The items
    /// framed in the same chunk are not returned with that error; the
    /// stream is over.
    pub fn feed(&self, chunk: Vec<u8>) -> Result<Vec<Vec<u8>>, FlutterRuntimeError> {
        let frames = self.feed_frames(chunk)?;
        if frames
            .iter()
            .any(|frame| frame.kind == FlutterStreamFrameKind::Checkpoint)
        {
            return Err(codec_error(
                "a signed chain-mode cbor-seq stream (Tag 48901 checkpoint) cannot be \
                 read as plain items; the Flutter runtime does not verify chains yet"
                    .to_owned(),
            ));
        }
        Ok(frames.into_iter().map(|frame| frame.bytes).collect())
    }

    /// [`feed`](Self::feed), each item classified (ADR 0006 §6): a data
    /// item, the unsigned `Tag(48900)` error sentinel, or a `Tag(48901)`
    /// chain checkpoint. It only frames and classifies, never verifies,
    /// and a checkpoint is returned as such, not refused: a consumer
    /// that verifies chains needs it. A COSE_Sign1 item (tag 18) stays an
    /// item. Same classification as `StreamFrameKind` in Rust and
    /// `classifyCborSeqFrame` in TypeScript.
    pub fn feed_frames(
        &self,
        chunk: Vec<u8>,
    ) -> Result<Vec<FlutterStreamFrame>, FlutterRuntimeError> {
        let mut guard = self.inner.lock().map_err(|error| FlutterRuntimeError {
            code: RuntimeErrorCode::State as u32,
            http_status: None,
            message: format!("failed to lock cbor-seq decoder: {error}"),
            remote_code: None,
            remote_body: None,
        })?;
        let frames = guard
            .feed_frames(&chunk)
            .map_err(|error| codec_error(error.to_string()))?;
        Ok(frames
            .into_iter()
            .map(|(kind, bytes)| FlutterStreamFrame {
                kind: match kind {
                    StreamFrameKind::Item => FlutterStreamFrameKind::Item,
                    StreamFrameKind::Error => FlutterStreamFrameKind::Error,
                    StreamFrameKind::Checkpoint => FlutterStreamFrameKind::Checkpoint,
                },
                bytes,
            })
            .collect())
    }

    /// Bytes currently buffered (waiting for frame completion). Call
    /// this once after the upstream stream closes — a non-zero value
    /// means the server hung up mid-item and the consumer should
    /// surface that as a terminal error.
    pub fn pending_len(&self) -> usize {
        self.inner
            .lock()
            .map(|guard| guard.pending_len())
            .unwrap_or(0)
    }
}

fn codec_error(message: String) -> FlutterRuntimeError {
    FlutterRuntimeError {
        code: RuntimeErrorCode::Codec as u32,
        http_status: None,
        message,
        remote_code: None,
        remote_body: None,
    }
}

impl Default for FlutterCborSeqDecoder {
    fn default() -> Self {
        Self::new()
    }
}
