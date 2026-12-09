# Domain errors: an application's own status and body

A service built on CrateStack sometimes has to answer with an error the framework does not
own: a status no `CratestackError` variant names (410, 413, 502, 504), and a body in a shape
its clients already parse. A gateway that proxies an upstream API is the usual case: the
upstream's error body is the contract, and wrapping it in CrateStack's envelope breaks every
client that reads it.

`DomainError` (in `cratestack-core`, re-exported by the `cratestack` facade) is that error.
REST answers its status and its body byte for byte, with no envelope. Every other transport
carries it in a `domainError` member, and every generated client gives it back typed, the body
exactly as sent.

```rust
use cratestack_core::{CratestackError, DomainError};

fn window_closed() -> CratestackError {
    DomainError::json(
        410,
        "window_closed",
        r#"{"error":{"message":"Re-engagement window closed","code":131047}}"#,
    )
    .and_then(|error| error.with_header("Retry-After", "120"))
    .expect("a valid domain error")
    .into_error()
}
```

## The constructor

| Call | Checks |
|---|---|
| `DomainError::new(status, code, content_type, body)` | `status` is 400 to 599. `code` is 1 to 128 characters of `A-Z a-z 0-9 _ . : -`. `content_type` is a printable `type/subtype`, at most 255 characters. `body` is UTF-8 and at most `MAX_DOMAIN_ERROR_BODY_BYTES` (64 KiB). |
| `DomainError::json(status, code, body)` | The same, with `application/json`. |
| `.with_header(name, value)` | Refuses the framing headers (`Content-Type`, `Content-Length`, `Transfer-Encoding`, the hop-by-hop ones) and `cratestack-domain-error`, and a value with any character other than printable ASCII (space included) or tab. |
| `.into_error()` | The `CratestackError::Domain` to return. There is no `From` impl, as for `AuthRefusal`: the conversion is explicit. |

Every check fails with `DomainErrorInvalid` (`#[non_exhaustive]`). Nothing is truncated or
replaced silently.

**Why UTF-8 only.** The body has to reach every transport unchanged. REST could send raw bytes,
but an RPC error body, a batch frame and a stream's final item are JSON or CBOR, and in JSON
arbitrary bytes need an encoding of their own (base64) that each client would have to undo.
A UTF-8 string is the same text in all of them and is never re-serialised. JSON, text, XML and
form bodies are all UTF-8. A binary error body is out of scope.

`CratestackError::domain_error()` returns the `DomainError` an error is, if it is one. The
`CratestackError` methods answer:

| Method | Answer |
|---|---|
| `status_code()` | The domain error's status. |
| `code()` | `"DOMAIN_ERROR"`. The application's code is `DomainError::code()`. |
| `public_message()` | The status's reason phrase (`"Gone"`), never the body. |
| `detail()` | The application's code only. |

The RPC code (`cratestack_core::rpc::rpc_code(&error)`) is derived from the status by `rpc_code_for_status`.
| `with_details(..)` | Ignored: the body is the details. |

## On the wire

| Transport | What is sent |
|---|---|
| REST | The domain error's status, its `Content-Type` and its body, byte for byte, plus its extra headers and `cratestack-domain-error: <code>`. No envelope, and no content negotiation: the body has one encoding, whatever the request's `Accept`. |
| REST `@stream` procedure (SSE, cbor-seq) | Before the stream starts, the REST answer above. Once it has started, the terminal error frame, whose body has the `domainError` member. |
| Subscription open, REST or RPC (SSE, cbor-seq) | A refusal before the stream starts is the subscribe endpoint's JSON `RpcErrorBody` with the domain error's status and the `domainError` member: no raw body, no `cratestack-domain-error` header and no extra headers. Once it has started, the terminal error frame, with the same member. |
| RPC unary | The domain error's status and extra headers. The body is the `RpcErrorBody` in the negotiated codec: `code` from the status, `message` the reason phrase, and `domainError: {status, code, contentType, body}`. |
| RPC batch frame | The frame's `RpcErrorBody`, with the same `domainError` member. No headers. |
| RPC stream or subscription (SSE, cbor-seq, WebSocket, WebTransport) | The terminal error frame, with the same member. No headers. |
| MCP | The CrateStack envelope, with the same `domainError` member. |

`rpc_code_for_status` maps 401 to `unauthenticated`, 403 to `permission_denied`, 404 and 410 to
`not_found`, 409 to `conflict`, 412 and 428 to `failed_precondition`, 429 to
`resource_exhausted`, 503 and 504 to `unavailable`, any other 4xx to `invalid_argument`, and
anything else to `internal`.

**CORS.** A browser lets a page read `cratestack-domain-error` only when the server sends
`Access-Control-Expose-Headers: Cratestack-Domain-Error`. Without it, a browser client reads a
REST domain error as an ordinary error with the same status and raw body, but untyped.

## In the clients

| Client | Where it arrives |
|---|---|
| Rust | `ClientError::Domain(DomainError)` and `RpcClientError::Domain(DomainError)`, with `domain_error()` on both. It is read on REST (the marker header, then an envelope's member), RPC unary, batch frames and subscription frames. Over FFI it is `code: Remote`, with `http_status`, `remote_code` and `remote_body` set to the raw body. |
| TypeScript | `CratestackDomainError {status, code, contentType, body}`, as `.domain` on `CratestackHttpError`, `CratestackRpcError`, `CratestackRpcStreamError` and `CratestackSubscriptionError` (not `CratestackRpcTransportError`). `domainErrorOf(error)` reads `CratestackHttpError` in the REST runtime, and `CratestackRpcError`, `CratestackRpcStreamError` and a batch frame's error body in the RPC runtime; on a subscription use `.domain`. |
| Dart | `CratestackDomainError {status, code, contentType, body}`, as the `domainError` getter on `CratestackRestException`, `CratestackRpcException`, `RpcErrorBody` and `CratestackSubscriptionException`. `CratestackRestException.rawBody` holds the bytes as received. |

The client never parses the body: it is the application's, to read by `contentType`.

## Idempotency, logs and traces

- **Replayed.** A domain error is a deliberate answer, not a failure of the handler, so
  `IdempotencyLayer` records it like any other 4xx or 5xx. A retry with the same key gets the
  same status, headers and body, byte for byte, without running the handler again.
- **Never logged.** `Display` is `"<status> <code>"`, and `Debug` shows the status, the code,
  the content type, the body's length and the names of the extra headers. Neither shows the
  body or the header values. Where the framework logs an error's `detail()` (the audit log,
  the idempotency and envelope layers), a domain error gives its code. The body can carry what
  a log should not (an upstream's error text, an identifier). Log it yourself if you need it.
- **Not a refusal.** `AuthRefusal::with_member` ignores the name `domainError`, so an
  authentication refusal cannot pass for a domain error.

## Limits

- The body is UTF-8 text of at most 64 KiB.
- Extra headers ride on REST and RPC unary answers only. A batch frame and a stream's final
  item have no headers of their own.
- The Rust client's `@stream` pump does not decode the terminal error item (CBOR tag 48900)
  for any error, so there a domain error, like any other error, arrives as a codec error. The
  TypeScript and Dart clients read it.

## Related

- [How idempotency works](idempotency.md)
- [Known limits](known-limits.md)
