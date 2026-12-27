//! Packed bodies, client side: values by position and no names (ADR 0027).
//! Opt-in with [`with_packed_shapes`](CratestackClient::with_packed_shapes),
//! which the generated `Client::with_packed` calls.
//!
//! It is the compact machinery with another body: the same start
//! ([`CompactStart`](crate::CompactStart)), the same memory of what an op
//! answered, the same pin per `Idempotency-Key`. For an op with a wire shape
//! `Cratestack-Contract` names the shape and the call accepts packed or named
//! CBOR. A list that the generated client reads item by item is asked for as
//! one packed body. What has no packed form goes on with compact keys: a
//! `@stream`, an op without a shape, a codec that is not CBOR, a sealed (COSE) call and a
//! [`PreparedCall`](crate::PreparedCall).

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use cratestack_codec_cbor::packed::{
    Limits, MEDIA_TYPE, Shape, header_value, pack_request, unpack_answer,
};
use cratestack_core::CONTRACT_HEADER;
use reqwest::header::{CONTENT_LENGTH, CONTENT_TYPE, HeaderValue};

use crate::client::compact::{CompactCall, CompactClient};
use crate::client::compact_wire::{Prepared, header};
use crate::client::core::CratestackClient;
use crate::client::helpers::headers_to_runtime;
use crate::client::http::HttpResponse;
use crate::codec::{HttpClientCodec, media_type_matches};
use crate::error::ClientError;
use crate::runtime::wire::RuntimeResponseWire;
use crate::transport::TransportResponse;

const CBOR: &str = "application/cbor";
const CBOR_SEQ: &str = "application/cbor-seq";

/// Canonical shape texts by op, each read when its op is first called: a
/// schema has many ops and a client uses few of them.
#[derive(Clone, Default)]
pub(crate) struct PackedShapes(Arc<HashMap<&'static str, Lazy>>);

struct Lazy {
    text: &'static str,
    shape: OnceLock<Option<Arc<Shape>>>,
}

impl PackedShapes {
    /// `texts` holds one shape a line; the first of an op is its current one,
    /// and a client speaks only that.
    fn new(texts: &'static str) -> Result<Self, ClientError> {
        let mut shapes = HashMap::new();
        for text in texts.lines() {
            let key = text
                .strip_prefix(r#"{"key":""#)
                .and_then(|rest| rest.split_once('"'))
                .map(|(key, _)| key)
                .ok_or_else(|| ClientError::BadInput("invalid PACKED_SHAPES".to_owned()))?;
            let shape = OnceLock::new();
            shapes.entry(key).or_insert(Lazy { text, shape });
        }
        Ok(Self(Arc::new(shapes)))
    }

    fn get(&self, op: &str) -> Option<Arc<Shape>> {
        let lazy = self.0.get(op)?;
        let read = || Shape::from_canonical(lazy.text).ok();
        lazy.shape
            .get_or_init(|| read().filter(|s| !s.is_streamed()).map(Arc::new))
            .clone()
    }
}

impl CompactCall {
    /// The same call packed, when its op has a shape and the caller reads CBOR.
    pub(crate) fn or_packed(mut self, content_type: &str, plain_accept: &str) -> Self {
        let mut accepted = plain_accept.split(',').map(str::trim);
        let reads_cbor = accepted.any(|entry| entry == CBOR || entry == CBOR_SEQ);
        if content_type == CBOR
            && reads_cbor
            && let Some(shape) = self.state.shapes.get(&self.op)
        {
            self.selector = header_value(shape.prefix());
            self.packed = Some(shape);
        }
        self
    }

    /// The 2xx of a list that is read item by item: a packed one is read whole
    /// and handed on as one named list, any other goes on as it is.
    pub(crate) async fn open_packed_list(
        &self,
        response: HttpResponse,
    ) -> Result<HttpResponse, ClientError> {
        let packed = media_type_matches(&response.content_type(), MEDIA_TYPE);
        self.state.set_compact(&self.op, packed);
        let Some(shape) = self.packed.as_ref().filter(|_| packed) else {
            return Ok(response);
        };
        let (status, url) = (response.status(), response.url().clone());
        let mut headers = response.headers().clone();
        let mut wire = RuntimeResponseWire {
            status_code: status.as_u16(),
            headers: headers_to_runtime(&headers),
            body: response.bytes().await?.to_vec(),
        };
        open(shape, MEDIA_TYPE, &mut wire)?;
        headers.insert(CONTENT_TYPE, HeaderValue::from_static(CBOR));
        headers.remove(CONTENT_LENGTH);
        let named = TransportResponse::buffered(status, headers, wire.body);
        Ok(HttpResponse::Transport(url, named))
    }
}

/// The request as it goes out. A value that packed cannot hold goes out named:
/// the answer may be packed all the same.
pub(super) fn prepare(
    shape: &Shape,
    send_packed: bool,
    body: Option<Vec<u8>>,
    content_type: &'static str,
) -> Prepared {
    let packed = body
        .as_deref()
        .filter(|_| send_packed)
        .and_then(|named| pack_request(shape, named, &Limits::default()).ok());
    let (body, content_type) = match packed {
        Some(packed) => (Some(packed), MEDIA_TYPE),
        None => (body, content_type),
    };
    Prepared {
        body,
        content_type,
        accept: format!("{MEDIA_TYPE}, {CBOR}"),
    }
}

/// Turn a packed 2xx into named CBOR. `false` for an answer in another type,
/// which is left as it is.
pub(super) fn open(
    shape: &Shape,
    content_type: &str,
    response: &mut RuntimeResponseWire,
) -> Result<bool, ClientError> {
    if !media_type_matches(content_type, MEDIA_TYPE) {
        return Ok(false);
    }
    // A proxy may drop the repeated header; another shape's name is a mix-up.
    let named = header(&response.headers, CONTRACT_HEADER);
    if named.is_some_and(|name| name != header_value(shape.prefix())) {
        return Err(ClientError::InvalidResponse(
            "the packed answer names another contract".to_owned(),
        ));
    }
    response.body = unpack_answer(shape, &response.body, &Limits::default())?;
    for entry in &mut response.headers {
        if entry.name.eq_ignore_ascii_case("content-type") {
            entry.value = CBOR.to_owned();
        }
    }
    Ok(true)
}

impl CompactClient {
    fn packed(&self, shapes: PackedShapes) -> Self {
        let mut state = self.starting(self.start);
        state.shapes = shapes;
        state
    }
}

impl<C> CratestackClient<C>
where
    C: HttpClientCodec,
{
    /// Speak packed for every op that has a shape in `shapes`, canonical shape
    /// texts one a line (the generated `PACKED_SHAPES`). Call it after
    /// [`with_compact_key_bytes`](Self::with_compact_key_bytes): the calls that
    /// have no packed form use compact keys. The generated `Client::with_packed`
    /// does both.
    pub fn with_packed_shapes(mut self, shapes: &'static str) -> Result<Self, ClientError> {
        let shapes = PackedShapes::new(shapes)?;
        let state = self.compact.as_ref().ok_or_else(|| {
            ClientError::BadInput("packed needs compact keys: turn those on first".to_owned())
        })?;
        self.compact = Some(Arc::new(state.packed(shapes)));
        Ok(self)
    }
}
