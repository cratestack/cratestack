//! `Cratestack-Resume` (ADR 0006 §6, cratestack#1019): a signed `@stream`
//! continues from the last checkpoint its client verified.
//!
//! The header is the base64url (no padding) of that checkpoint,
//! `#6.48901(COSE_Sign1)`. The envelope verifies it with the server's own
//! key (`ServerEnvelope::open_resume`), which also proves it was issued for
//! this very operation, path parameters and query. This module adds the two
//! things only the layer knows:
//!
//! - **Whose stream it is.** What a checkpoint carries as `resume` is
//!   `[principal, cursor]`, the principal being the one the mapper gave the
//!   request that first produced it. A checkpoint of another principal's
//!   stream verifies (the server did sign it) and is refused here, with the
//!   same answer as a forgery, so a refusal says nothing about whose it was.
//! - **What may be resumed.** Only a route in the `RESUMABLE_STREAMS` table,
//!   only in chain mode, only from a checkpoint that carries a cursor (a
//!   terminal one, or one of a producer that gave no cursor, does not
//!   verify: there is nothing to continue).
//!
//! The handler of a resumed request finds a [`ResumeFrom`] in the request
//! extensions, and a resumable handler puts a [`ResumeCursors`] in its
//! response extensions so the next checkpoints carry cursors. The header is
//! not part of the signed binding; see the PR for why that is safe.

use axum::response::Response;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use bytes::Bytes;
use cratestack_core::schema::RESUME_HEADER;
use cratestack_core::{
    CratestackError, ResponseBinding, ResumeCursors, ResumeFrom, ResumePoint, StreamSealer,
    is_resumable_stream,
};
use http::StatusCode;
use http::request::Parts;
use minicbor::{Decoder, Encoder};

use crate::envelope_layer::layer::Config;
use crate::envelope_layer::seal::Sealer;
use crate::ratelimit::VerifiedPrincipal;
use crate::transport::CBOR_SEQUENCE_CONTENT_TYPE;

/// The longest `Cratestack-Resume` value read: a checkpoint, plus the
/// producer's cursor (at most `MAX_CURSOR_LEN`), plus the principal.
const MAX_HEADER_BYTES: usize = 8 * 1024;

const NOT_RESUMABLE: &str = "this operation cannot be resumed: only a `@stream(resumable)` \
                             procedure accepts `Cratestack-Resume`";
const NEEDS_CHAIN: &str = "`Cratestack-Resume` needs a signed stream: ask for \
                           `application/vnd.cratestack.cose-seq+cbor-seq`";
const REFUSED: &str = "`Cratestack-Resume` is not a resumable checkpoint this server issued to \
                       you for this request";

/// What the layer knows of a resumable stream, kept for its response.
pub(in crate::envelope_layer) struct Resume {
    pub(super) principal: String,
    /// `Some` when the request resumed a stream.
    pub(super) from: Option<ResumePoint>,
}

/// Decide `Cratestack-Resume` for a verified request whose principal was
/// just recorded in `parts`. `Ok(None)`: not a resumable stream. `Err`: the
/// sealed answer to give instead of calling the handler.
pub(in crate::envelope_layer) async fn admit(
    config: &Config,
    sealer: &Sealer,
    parts: &mut Parts,
) -> Result<Option<Resume>, Response> {
    let route = &sealer.inputs.route;
    let key = route.contract_key().unwrap_or_else(|| route.op());
    let method = sealer.inputs.method.as_str();
    let resumable = !route.is_subscription() && is_resumable_stream(config.resumable, method, key);
    let mut values = parts.headers.get_all(RESUME_HEADER).iter();
    let Some(value) = values.next() else {
        let principal = principal(parts).filter(|_| resumable && sealer.chain);
        return Ok(principal.map(|principal| Resume {
            principal,
            from: None,
        }));
    };
    let refuse = |message: &'static str| async move {
        let error = CratestackError::BadRequest(message.to_owned());
        sealer.seal_error(StatusCode::BAD_REQUEST, error).await
    };
    if !resumable {
        return Err(refuse(NOT_RESUMABLE).await);
    }
    if !sealer.chain {
        return Err(refuse(NEEDS_CHAIN).await);
    }
    let checkpoint = match (values.next(), decode(value.as_bytes())) {
        (None, Some(checkpoint)) => checkpoint,
        _ => return Err(refuse(REFUSED).await),
    };
    let Some(principal) = principal(parts) else {
        return Err(refuse(REFUSED).await);
    };
    let params = sealer.inputs.params();
    let bind = sealer.inputs.response_binding(
        &params,
        ResponseBinding {
            request: sealer.request,
            status: StatusCode::OK.as_u16(),
        },
        CBOR_SEQUENCE_CONTENT_TYPE,
    );
    let point = match config.envelope.open_resume(&bind, &checkpoint).await {
        Ok(Some(point)) => point,
        Ok(None) => return Err(refuse(REFUSED).await),
        Err(CratestackError::Unauthorized(_)) => return Err(refuse(REFUSED).await),
        Err(error) => {
            return Err(sealer
                .seal_error(StatusCode::INTERNAL_SERVER_ERROR, error)
                .await);
        }
    };
    match opaque_parts(&point.opaque) {
        Some((owner, cursor)) if owner == principal => {
            parts.extensions.insert(ResumeFrom {
                seq: point.seq,
                cursor,
            });
        }
        _ => return Err(refuse(REFUSED).await),
    }
    Ok(Some(Resume {
        principal,
        from: Some(point),
    }))
}

fn principal(parts: &Parts) -> Option<String> {
    parts
        .extensions
        .get::<VerifiedPrincipal>()
        .map(|principal| principal.0.clone())
}

fn decode(value: &[u8]) -> Option<Vec<u8>> {
    if value.len() > MAX_HEADER_BYTES {
        return None;
    }
    URL_SAFE_NO_PAD.decode(value).ok()
}

/// What a resumable stream's checkpoints feed the sealer: the cursor of
/// each item, bound to the principal.
pub(super) struct Feed {
    cursors: ResumeCursors,
    principal: String,
}

impl Feed {
    /// `None` unless the handler gave cursors, and the stream is resumable.
    pub(super) fn new(resume: Option<&Resume>, cursors: Option<ResumeCursors>) -> Option<Self> {
        Some(Self {
            cursors: cursors?,
            principal: resume?.principal.clone(),
        })
    }

    /// Before `item` is sealed: the cursor valid after it.
    pub(super) fn note(&self, sealer: &mut dyn StreamSealer, item: &[u8]) {
        let Some(cursor) = self.cursors.cursor_of(item) else {
            return;
        };
        if cursor.len() <= cratestack_core::MAX_CURSOR_LEN {
            sealer.note_resume(opaque(&self.principal, &cursor));
        }
    }
}

/// `[principal, cursor]`.
fn opaque(principal: &str, cursor: &[u8]) -> Bytes {
    let mut out = Vec::with_capacity(principal.len() + cursor.len() + 8);
    let mut encoder = Encoder::new(&mut out);
    let _ = encoder
        .array(2)
        .and_then(|e| e.str(principal))
        .and_then(|e| e.bytes(cursor));
    Bytes::from(out)
}

fn opaque_parts(bytes: &[u8]) -> Option<(String, Bytes)> {
    let mut decoder = Decoder::new(bytes);
    (decoder.array().ok()? == Some(2)).then_some(())?;
    let principal = decoder.str().ok()?.to_owned();
    let cursor = Bytes::copy_from_slice(decoder.bytes().ok()?);
    (decoder.position() == bytes.len()).then_some((principal, cursor))
}
