//! What [`super::CborOnlyLayer`] checks and rewrites on one request.

use axum::extract::Request;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::Response;
use cratestack_codec_cbor::CborCodec;
use cratestack_core::CratestackError;
use cratestack_core::rpc::RpcErrorBody;

use crate::transport::HttpTransport;

const CBOR: &str = "application/cbor";
const JSON_PROTOCOL: &str = "cratestack.rpc.v1+json";
const CBOR_PROTOCOL: &str = "cratestack.rpc.v1+cbor";

/// The request to forward, with JSON taken out of what it negotiates, or the
/// CBOR refusal to answer instead.
pub(super) fn admit(mut req: Request) -> Result<Request, Box<Response>> {
    if declares_json(req.headers().get(header::CONTENT_TYPE)) {
        return Err(refuse(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            CratestackError::UnsupportedMediaType(
                "this service speaks application/cbor only".to_owned(),
            ),
        ));
    }
    if query_names_json_codec(req.uri().query()) {
        return Err(not_acceptable("`codec=json` is not served: use CBOR"));
    }
    if let Some(accept) = req.headers().get(header::ACCEPT).cloned() {
        match without_json(&accept) {
            Some(Some(rewritten)) => {
                req.headers_mut().insert(header::ACCEPT, rewritten);
            }
            Some(None) => {
                return Err(not_acceptable("this service answers application/cbor only"));
            }
            None => {}
        }
    }
    if let Some(offered) = req.headers().get("sec-websocket-protocol").cloned() {
        match without_json_protocol(&offered) {
            Some(Some(rewritten)) => {
                req.headers_mut()
                    .insert("sec-websocket-protocol", rewritten);
            }
            Some(None) => return Err(not_acceptable("a JSON WebSocket subprotocol is not served")),
            None => {}
        }
    }
    Ok(req)
}

fn is_json(media: &str) -> bool {
    let media = media
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    media == "application/json" || media == "text/json" || media.ends_with("+json")
}

fn declares_json(content_type: Option<&HeaderValue>) -> bool {
    content_type
        .and_then(|value| value.to_str().ok())
        .is_some_and(is_json)
}

fn query_names_json_codec(query: Option<&str>) -> bool {
    query
        .into_iter()
        .flat_map(|query| query.split('&'))
        .any(|pair| pair.eq_ignore_ascii_case("codec=json"))
}

/// `None`: nothing to remove. `Some(None)`: only JSON was asked for.
/// `Some(Some(value))`: the header without its JSON ranges.
fn without_json(accept: &HeaderValue) -> Option<Option<HeaderValue>> {
    // An `Accept` that is not text names no JSON the server could select.
    let accept = accept.to_str().ok()?;
    let kept: Vec<&str> = accept
        .split(',')
        .map(str::trim)
        .filter(|range| !range.is_empty() && !is_json(range))
        .collect();
    let all = accept
        .split(',')
        .filter(|range| !range.trim().is_empty())
        .count();
    if kept.len() == all {
        return None;
    }
    if kept.is_empty() {
        return Some(None);
    }
    Some(HeaderValue::from_str(&kept.join(", ")).ok())
}

fn without_json_protocol(offered: &HeaderValue) -> Option<Option<HeaderValue>> {
    let offered = offered.to_str().ok()?;
    let tokens: Vec<&str> = offered.split(',').map(str::trim).collect();
    if !tokens.contains(&JSON_PROTOCOL) {
        return None;
    }
    if !tokens.contains(&CBOR_PROTOCOL) {
        return Some(None);
    }
    let kept: Vec<&str> = tokens
        .into_iter()
        .filter(|token| *token != JSON_PROTOCOL)
        .collect();
    Some(HeaderValue::from_str(&kept.join(", ")).ok())
}

fn not_acceptable(message: &str) -> Box<Response> {
    refuse(
        StatusCode::NOT_ACCEPTABLE,
        CratestackError::NotAcceptable(message.to_owned()),
    )
}

/// A CBOR [`RpcErrorBody`] at `status`, whatever the request asked for.
fn refuse(status: StatusCode, error: CratestackError) -> Box<Response> {
    let body = RpcErrorBody::from_cratestack(&error);
    Box::new(
        CborCodec
            .encode_response(CBOR, status, &body)
            .unwrap_or_else(|_| {
                let mut response = Response::new(axum::body::Body::empty());
                *response.status_mut() = status;
                response
            }),
    )
}
