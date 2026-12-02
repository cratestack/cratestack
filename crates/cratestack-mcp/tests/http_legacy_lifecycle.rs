//! The 2025-11-25 handshake over Streamable HTTP, end to end, behind the
//! guard (cratestack#1033's decision, reversed: only that one version with
//! an `initialize` is served again). A 2025-11-25 client names its version
//! in the `MCP-Protocol-Version` header and sends no per-request `_meta`.
//! No session is opened: every request is answered on its own, so the
//! caller the guard authenticated is the caller of each one.

mod support;

use axum::body::Body;
use http::StatusCode;
use serde_json::{Value, json};
use support::FakeTools;
use support::http_app::{post, rpc, send, served, token};

const SUPPORTED: [&str; 2] = ["2025-11-25", "2026-07-28"];

fn legacy(
    token: Option<&str>,
    version: Option<&str>,
    method: &str,
    params: Value,
) -> http::Request<Body> {
    let mut body = json!({ "jsonrpc": "2.0", "method": method, "params": params });
    if method != "notifications/initialized" {
        body["id"] = json!(1);
    }
    let mut request = post("/mcp", token, &body)
        .body(Body::from(body.to_string()))
        .unwrap();
    let headers = request.headers_mut();
    headers.remove("mcp-protocol-version");
    if let Some(version) = version {
        headers.insert("mcp-protocol-version", version.parse().unwrap());
    }
    request
}

fn initialize(token: Option<&str>, version: &str) -> http::Request<Body> {
    let params = json!({
        "protocolVersion": version,
        "capabilities": {},
        "clientInfo": { "name": "legacy", "version": "0" },
    });
    legacy(token, Some(version), "initialize", params)
}

fn echo(token: Option<&str>, version: Option<&str>) -> http::Request<Body> {
    let params = json!({ "name": "echo", "arguments": { "text": "hi" } });
    legacy(token, version, "tools/call", params)
}

#[tokio::test]
async fn a_2025_11_25_client_initializes_lists_and_calls() {
    let tools = FakeTools::default();
    let app = served(&tools);
    let t = token("u-1");

    let init = send(&app, initialize(Some(&t), "2025-11-25")).await;
    assert_eq!(init.status, StatusCode::OK, "{}", init.text);
    assert_eq!(init.result()["protocolVersion"], "2025-11-25");
    assert_eq!(init.result()["serverInfo"]["name"], "cratestack-mcp");
    assert!(init.result()["capabilities"]["tools"].is_object());
    assert!(
        init.headers.get("mcp-session-id").is_none(),
        "{:?}",
        init.headers
    );

    let ready = legacy(
        Some(&t),
        Some("2025-11-25"),
        "notifications/initialized",
        json!({}),
    );
    assert_eq!(send(&app, ready).await.status, StatusCode::ACCEPTED);

    let list = send(
        &app,
        legacy(Some(&t), Some("2025-11-25"), "tools/list", json!({})),
    )
    .await;
    assert_eq!(list.result()["tools"][0]["name"], "echo", "{}", list.text);

    let ping = send(
        &app,
        legacy(Some(&t), Some("2025-11-25"), "ping", json!({})),
    )
    .await;
    assert_eq!(ping.result(), json!({}), "{}", ping.text);

    let call = send(&app, echo(Some(&t), Some("2025-11-25"))).await;
    assert_eq!(
        call.result()["structuredContent"],
        json!({ "text": "hi" }),
        "{}",
        call.text
    );
    assert_eq!(tools.runs(), 1);
}

/// The guard's 401 comes before any MCP handling, so the unauthenticated
/// `initialize` gets no `serverInfo` and no call runs.
#[tokio::test]
async fn a_2025_11_25_request_without_a_token_is_401_on_every_method() {
    let tools = FakeTools::default();
    let app = served(&tools);
    let requests = [
        initialize(None, "2025-11-25"),
        legacy(
            None,
            Some("2025-11-25"),
            "notifications/initialized",
            json!({}),
        ),
        legacy(None, Some("2025-11-25"), "ping", json!({})),
        legacy(None, Some("2025-11-25"), "tools/list", json!({})),
        echo(None, Some("2025-11-25")),
    ];
    for request in requests {
        let reply = send(&app, request).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{}", reply.text);
        assert!(!reply.text.contains("serverInfo"), "{}", reply.text);
        assert!(reply.headers.contains_key("www-authenticate"));
    }
    assert_eq!(tools.runs(), 0);
}

/// 2025-06-18 and older have no place here: `initialize` is told which
/// versions exist, and every other request is refused before `rmcp`.
#[tokio::test]
async fn older_versions_get_32022_and_the_list() {
    let tools = FakeTools::default();
    let app = served(&tools);
    let t = token("u-1");
    for version in ["2025-06-18", "2025-03-26", "2024-11-05"] {
        let init = send(&app, initialize(Some(&t), version)).await;
        assert_eq!(
            init.json()["error"]["code"],
            -32022,
            "{version}: {}",
            init.text
        );
        assert_eq!(init.json()["error"]["data"]["supported"], json!(SUPPORTED));
        assert!(init.json().get("result").is_none(), "{}", init.text);

        for request in [
            echo(Some(&t), Some(version)),
            legacy(Some(&t), Some(version), "tools/list", json!({})),
        ] {
            let reply = send(&app, request).await;
            assert_eq!(
                reply.status,
                StatusCode::BAD_REQUEST,
                "{version}: {}",
                reply.text
            );
            assert_eq!(reply.json()["error"]["code"], -32022, "{}", reply.text);
            assert_eq!(reply.json()["error"]["data"]["supported"], json!(SUPPORTED));
        }
    }
    let unnamed = send(&app, echo(Some(&t), None)).await;
    assert_eq!(unnamed.json()["error"]["code"], -32020, "{}", unnamed.text);
    assert_eq!(tools.runs(), 0);
}

/// A second version header cannot smuggle an unsupported one past the check.
#[tokio::test]
async fn a_repeated_version_header_is_refused() {
    let tools = FakeTools::default();
    let mut request = echo(Some(&token("u-1")), Some("2025-11-25"));
    request
        .headers_mut()
        .append("mcp-protocol-version", "2025-06-18".parse().unwrap());
    let reply = send(&served(&tools), request).await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{}", reply.text);
    assert_eq!(tools.runs(), 0);
}

#[tokio::test]
async fn a_2026_07_28_request_works_as_before() {
    let app = served(&FakeTools::default());
    let body = rpc("tools/list", json!({}));
    let request = post("/mcp", Some(&token("u-1")), &body)
        .body(Body::from(body.to_string()))
        .unwrap();
    let reply = send(&app, request).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    assert_eq!(reply.result()["tools"][0]["name"], "echo");
}
