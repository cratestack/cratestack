//! Rewriting a `2xx` response: compact keys, or the texts of an older contract.

use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::Response;
use cratestack_codec_cbor::compact::{cbor_to_compact, cbor_uuids_to_text};
use cratestack_codec_json::compact::json_to_compact;
use cratestack_core::compact::{
    COMPACT_CBOR, COMPACT_CBOR_SEQ, COMPACT_JSON, Direction, OpKeys, compact_media_type_for,
};
use cratestack_core::{CratestackError, MAX_RESPONSE_REBUFFER_BYTES};

use super::layer::CompactLayer;
use super::negotiate::response_base;
use super::seq;
use crate::middleware_error::middleware_error_response;

/// `answer` in compact keys when it is a `2xx` in a plain type whose
/// compact twin is in `wanted`. Otherwise a CBOR `2xx` keeps its names, with
/// the texts an older contract reads, and everything else stays as it is.
pub(super) async fn rewrite(
    layer: &CompactLayer,
    keys: &OpKeys,
    wanted: &[&'static str],
    request_headers: &HeaderMap,
    path: &str,
    answer: Response,
) -> Response {
    if !answer.status().is_success() {
        return answer;
    }
    let target = response_base(answer.headers())
        .as_deref()
        .and_then(compact_media_type_for);
    let Some(target) = target.filter(|target| wanted.contains(target)) else {
        // JSON writes a `Uuid` as text for everybody.
        return match target {
            Some(target @ (COMPACT_CBOR | COMPACT_CBOR_SEQ)) if layer.texts => {
                texts(layer, keys, target, request_headers, path, answer).await
            }
            _ => answer,
        };
    };
    let node = layer.tables.node(keys, Direction::Response).clone();
    let (mut parts, body) = answer.into_parts();
    let body = if target == COMPACT_CBOR_SEQ {
        seq::rewrite_sequence(body, layer.tables.clone(), node, cbor_to_compact)
    } else {
        let Ok(bytes) = axum::body::to_bytes(body, MAX_RESPONSE_REBUFFER_BYTES).await else {
            return failed(request_headers, path, "read the response body");
        };
        let compacted = match (bytes.is_empty(), target == COMPACT_JSON) {
            (true, _) => Ok(Vec::new()),
            (false, true) => json_to_compact(&layer.tables, &node, &bytes),
            (false, false) => cbor_to_compact(&layer.tables, &node, &bytes),
        };
        let Ok(compacted) = compacted else {
            return failed(request_headers, path, "compact the response body");
        };
        parts
            .headers
            .insert(header::CONTENT_LENGTH, HeaderValue::from(compacted.len()));
        Body::from(Bytes::from(compacted))
    };
    if target == COMPACT_CBOR_SEQ {
        parts.headers.remove(header::CONTENT_LENGTH);
    }
    parts
        .headers
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(target));
    parts.headers.append(
        header::VARY,
        HeaderValue::from_static("Accept, Cratestack-Contract"),
    );
    Response::from_parts(parts, body)
}

/// `answer` with its names, and as text each `Uuid` that the contract of
/// `keys` calls a `String`. `target` tells a sequence from one item.
async fn texts(
    layer: &CompactLayer,
    keys: &OpKeys,
    target: &str,
    request_headers: &HeaderMap,
    path: &str,
    answer: Response,
) -> Response {
    let node = layer.tables.node(keys, Direction::Response).clone();
    let (mut parts, body) = answer.into_parts();
    // Another client of the same URL may read another contract.
    parts.headers.append(
        header::VARY,
        HeaderValue::from_static("Accept, Cratestack-Contract"),
    );
    if target == COMPACT_CBOR_SEQ {
        parts.headers.remove(header::CONTENT_LENGTH);
        let body = seq::rewrite_sequence(body, layer.tables.clone(), node, cbor_uuids_to_text);
        return Response::from_parts(parts, body);
    }
    let Ok(bytes) = axum::body::to_bytes(body, MAX_RESPONSE_REBUFFER_BYTES).await else {
        return failed(request_headers, path, "read the response body");
    };
    if bytes.is_empty() {
        return Response::from_parts(parts, Body::empty());
    }
    let Ok(named) = cbor_uuids_to_text(&layer.tables, &node, &bytes) else {
        return failed(request_headers, path, "rewrite the response body");
    };
    parts
        .headers
        .insert(header::CONTENT_LENGTH, HeaderValue::from(named.len()));
    Response::from_parts(parts, Body::from(named))
}

fn failed(headers: &HeaderMap, path: &str, what: &str) -> Response {
    tracing::error!(target: "cratestack", cratestack_operation = "compact", "could not {what}");
    middleware_error_response(
        headers,
        path,
        CratestackError::Internal(format!("could not {what}")),
    )
}
