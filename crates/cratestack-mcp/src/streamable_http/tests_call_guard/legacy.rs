//! The 2025-11-25 shape (version in the header only, no per-request
//! `_meta`) is below the guard's caller check on every method too. The
//! parent's `every_method.rs` sends `_meta` with every version; this sends
//! what a 2025-11-25 client does, so the shape `rmcp` serves statelessly is
//! covered: no `initialize` result (`serverInfo`, capabilities), no list,
//! no `ping`, no tool call without the caller, and the same request with
//! the caller is answered.

use bytes::Bytes;
use http_body_util::Full;
use serde_json::{Value, json};

use super::{answer, server, user};
use crate::streamable_http::caller::hand_over;

const INITIALIZE: &str =
    r#"{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"t","version":"0"}}"#;

fn legacy(method: &str, params: &str, name: Option<&str>) -> http::Request<Full<Bytes>> {
    let params: Value = serde_json::from_str(params).unwrap();
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    let mut builder = http::Request::post("/mcp")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2025-11-25");
    if let Some(name) = name {
        builder = builder.header("mcp-name", name);
    }
    builder
        .body(Full::new(Bytes::from(body.to_string())))
        .unwrap()
}

#[tokio::test]
async fn no_2025_11_25_method_answers_below_the_guard() {
    let http = server();
    let inner = &http.service().shared.inner;
    let methods = [
        ("initialize", INITIALIZE, None),
        ("ping", "{}", None),
        ("tools/list", "{}", None),
        ("prompts/list", "{}", None),
        ("resources/list", "{}", None),
        (
            "tools/call",
            r#"{"name":"whoami","arguments":{}}"#,
            Some("whoami"),
        ),
    ];
    for (method, params, name) in methods {
        let unguarded = answer(inner.handle(legacy(method, params, name)).await).await;
        assert_eq!(
            unguarded["error"]["code"],
            json!(-32603),
            "{method}: {unguarded}"
        );
        assert!(unguarded.get("result").is_none(), "{method}: {unguarded}");
        assert!(
            !unguarded.to_string().contains("serverInfo"),
            "{method}: {unguarded}"
        );

        let (mut parts, body) = legacy(method, params, name).into_parts();
        hand_over(&mut parts, user());
        let guarded = answer(inner.handle(http::Request::from_parts(parts, body)).await).await;
        assert!(
            guarded["result"].is_object(),
            "{method} with the caller: {guarded}"
        );
    }
}

/// With the caller, the answer is the 2025-11-25 `initialize` result, and
/// an older version is still `-32022` with the list (`rmcp` alone would
/// have agreed on 2025-11-25 for it).
#[tokio::test]
async fn an_authenticated_initialize_agrees_on_2025_11_25_only() {
    let http = server();
    let inner = &http.service().shared.inner;
    let (mut parts, body) = legacy("initialize", INITIALIZE, None).into_parts();
    hand_over(&mut parts, user());
    let reply = answer(inner.handle(http::Request::from_parts(parts, body)).await).await;
    assert_eq!(
        reply["result"]["protocolVersion"],
        json!("2025-11-25"),
        "{reply}"
    );

    let older = INITIALIZE.replace("2025-11-25", "2025-06-18");
    let mut request = legacy("initialize", &older, None);
    let header = request.headers_mut();
    header.insert("mcp-protocol-version", "2025-06-18".parse().unwrap());
    let (mut parts, body) = request.into_parts();
    hand_over(&mut parts, user());
    let reply = answer(inner.handle(http::Request::from_parts(parts, body)).await).await;
    assert_eq!(reply["error"]["code"], json!(-32022), "{reply}");
}
