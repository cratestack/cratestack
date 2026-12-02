# Changelog

## Unreleased

### New crate `cratestack-catalog`: the RFC 9727 API catalogue at `/.well-known/api-catalog`

Additive. Services that published an [RFC 9727](https://www.rfc-editor.org/rfc/rfc9727) catalogue each carried their own copy of the same code; this crate is that code once, with the union of their rules. It is a library mounted by hand beside the generated routes, not schema codegen, and the macros do not change.

- **API.** `CatalogSection` / `ApiSection` / `LinkSection`: the `catalog` block of a configuration file (serde, camelCase, unknown keys refused at every level), also buildable in code. `CatalogSection::rules(prefix) -> Vec<CatalogError>`: every rule the block breaks, in file order. `Catalog::from_section(&section)` / `from_section_at(&section, prefix) -> Result<Catalog, CatalogErrors>`: the rules, then the answer built once (body, a SHA-256 `ETag`, headers). `Catalog::response(&Method, &HeaderMap) -> http::Response<Bytes>`: `GET` 200, `HEAD` 200 with no body, a matching `If-None-Match` (weak comparison, or `*`) 304, any other method 405 with `Allow: GET, HEAD`; `Content-Type: application/linkset+json; profile="https://www.rfc-editor.org/info/rfc9727"`, `Link: <…>; rel="api-catalog"`, `Cache-Control: public, max-age=N` (default 300, at most 86400). `Catalog::router()` behind the default-on `axum` feature. Plus `url()`, `body()`, `etag()` and the constants `WELL_KNOWN_PATH`, `MEDIA_TYPE`, `PROFILE`, `INTERNAL_SEGMENTS`.
- **The document.** An RFC 9264 linkset: the catalogue's own context first (`item` per API, `api-catalog` per other catalogue), then one context per API with `service-desc`, `service-doc`, `status` and `service-meta` as arrays of link objects; every URL absolute (`/path` resolves against `baseUrl`); an empty relation left out.
- **The rules.** `baseUrl` a bare http(s) origin; at least one API, each with a 1-120 character title, a `status` link and a `serviceDesc` or `serviceDoc` link, and no anchor listed twice; every URL absolute http(s) or a `/path`, without credentials or a fragment, and without a query on an anchor or a catalogue; no path segment `admin`, `internal`, `metrics`, `debug`, `pprof` or `actuator`, compared case-insensitively **after percent-decoding** (`/adm%69n`, `/%61dmin`, `/v1/a%2Fmetrics`) and without a `;parameter` suffix (`/actuator;x/health`); a link `type` that looks like a media type. Each refusal is a `CatalogError` with the key and a `Rule` (`#[non_exhaustive]`, a fixed sentence): it never holds the value, so a credential written by mistake does not reach a log.
- **Facades.** A `catalog` feature on `cratestack-pg` and `cratestack-api` re-exports the crate as `cratestack::catalog`, router included. Off by default; `cratestack-client` and `cratestack-sqlite` have none (CI's `facade-disjointness` job asserts all three states). `cratestack-api`'s macro-support `__private` module moved to its own file to keep `lib.rs` under the 200-line ceiling; its paths are unchanged.
- **Not yet.** `service-desc` is written by hand; filling it from the schema is a later step.

**Transport parity.** Not a request surface of the schema: a well-known route outside REST and RPC dispatch, served the same whatever the schema's transport.

## 0.21.0 (2026-11-21)

### Wire change: `Bytes`, `Geography` and `Geometry` travel as CBOR byte strings (cratestack#1425)

**Breaking on the wire, CBOR only; upgrade readers first.** Under CBOR, generated types now write a schema `Bytes` field, and `Geography`/`Geometry` (EWKB), as a byte string (RFC 8949 major type 2: `{"data": h'0102ff'}` is `a1 64 64617461 43 0102ff`) instead of an array of integers (`… 83 01 02 18 ff`). A field takes about half the bytes it did (each byte from 24 up took two), and a generic decoder holds one value per field instead of one per byte; a 4 MiB value is 4,194,309 bytes on the wire. This applies to model responses (REST and RPC `get`/`list`, `Page`/`CursorPage` items, included relations, `@computed` values, write responses), `type` blocks, procedure `Args` and CRUD inputs (including patch shapes) sent by the Rust client, `/rpc/batch` frames and CBOR WebSocket/WebTransport/cbor-seq items. **JSON is byte-identical**: the helpers write the old form whenever the serializer is human-readable, so JSON bodies, SSE, audit snapshots, outbox/event payloads, keyset cursors, MCP, WireMock stubs and JSON Schema do not move. A patch's `Some(None)` is still `null`, an untouched patch field is still absent, `@server_only` still wins, and `Uuid` is untouched.

- **Hard cutover, no switch.** There is no opt-out: a server on this version writes byte strings to every CBOR reader. Deploy readers before writers, and upgrade the clients below first.
- **Readers that break against a new server.** Flutter apps resolving `cratestack_cbor` below 0.19.6; Rust clients up to 0.20.6 that go through `RuntimeHandle` or the Flutter bridge's `FlutterRuntime` (`execute`, `rpc_call`, `rpc_batch`) under the CBOR codec, which decoded every response into `serde_json::Value`, and Rust clients up to 0.20.6 that read projection views (`get_view`, `list_view`, `list_view_paged`, and the RPC `view` calls), which decoded CBOR into `serde_json::Value` and refuse a byte string; Rust clients before 0.8.15; Rust subscribers up to 0.20.6 whose item type holds a `serde_json::Value` (`subscribe::<ModelEvent<serde_json::Value>>` over a CBOR WebSocket, WebTransport or cbor-seq), which refuse a byte string in an item; and hand-written decoders that accept only an array (a plain `Vec<u8>` field now needs `#[serde(deserialize_with = "cratestack::deserialize_bytes")]`, or a `LenientBytes`).
- **Readers.** Servers have accepted both forms since 0.8.15 (cratestack#783). The Rust client's projection views, the `RuntimeHandle`/`FlutterRuntime` bridge and a `ModelEvent<serde_json::Value>` socket item now decode through `RpcFrameValue`, so they read a byte string and an array alike (a byte string reaches a `serde_json::Value` as the integer array a JSON body carries). TypeScript needed no change (`@cratestack/cbor` yields a `Uint8Array`, which revival keeps). Dart needs `cratestack_cbor` 0.19.6 or later, whose `decodeJson` hands a byte string over as an integer list; generated Dart packages now require `>=0.19.6` (it was `>=0.9.3`), which moves existing lock files.
- **Client writers.** The Rust client now sends byte strings; TypeScript has since 0.8.15. **Dart still sends integer arrays** (its CBOR bridge takes JSON text, which has no byte type); servers accept them.
- **Not changed.** Bare procedure returns (`Bytes`, `Bytes?`, `Bytes[]`, `@stream`) stay integer arrays; Rust subscription arguments (the generated client builds them with `serde_json::to_value`, so a `Bytes` argument is an integer array inside the CBOR frame on WebSocket and WebTransport, and in the query string on SSE and cbor-seq; servers accept the array); `Uuid` inside a projection view; your own `Vec<u8>` fields (use `#[serde(serialize_with = "cratestack::serialize_bytes_shape")]`). Follow-ups: bare procedure returns (reader first, then writer); the Dart client's byte-string writer.
- **Hashes and signatures.** COSE envelopes are unaffected (they sign the bytes sent, never a re-encoding); ETags (`@version`) and op-contract digests do not move. The idempotency request hash covers the raw body, so retrying one `Idempotency-Key` across a client upgrade gets a payload-mismatch refusal within the TTL. Code that signs or hashes `CborCodec.encode(&generated_value)` and re-encodes to verify must verify over the stored bytes instead: bytes signed before the upgrade no longer re-encode to themselves.
- **New API (`cratestack-core`, re-exported by the facades).** `BytesShape`, `WireBytes`, `serialize_bytes_shape`.

**Transport parity.** REST and RPC share the projection and struct emitters; covered by `bytes_end_to_end.rs`, `bytes_end_to_end_rpc.rs` (including `/rpc/batch`), and the batch and cbor-seq socket tests. Both TypeScript layouts and both Dart presets are covered by the regenerated snapshots. MCP is JSON and exempt (ADR 0002 D5).

### Database errors keep table, column and schema; log-safe accessors (a24-context#745)

A database error now says which table, column and schema it came from, so a caller can tell a CHECK or a partition miss (`23514` with a table and no constraint) from another without matching the message text. `Display` keeps the server message, which can quote row values: the accessors are the stable, log-safe path, so log them, not `Display`.

- **New accessors (`cratestack-core`, re-exported by the facades).** `CratestackError::db_table()`, `db_column()`, `db_schema()` and `db_message()` next to `db_sqlstate()` and `db_constraint()`. They read `DatabaseTyped` and `ConflictTyped`; `db_message()` is the server's own text, for the caller that wants it on purpose. A table is present when the server names one: a trigger's custom SQLSTATE carries it only when the trigger sets `USING TABLE = ...`, so a plain `RAISE ... USING ERRCODE` gives `db_table() == None`.
- **Source-breaking edge.** `DbErrorInfo` gains table, column and schema and is now `#[non_exhaustive]`: a struct literal outside `cratestack-core` no longer compiles. Build one with `DbErrorInfo::new(detail)` and the `with_sqlstate`, `with_constraint`, `with_table`, `with_column` and `with_schema` setters; read the three new values with `table()`, `column()` and `schema()` (they are private fields behind one box, so `CratestackError` stays under clippy's `result_large_err` threshold).
- **Serde shape.** The three new values serialize nested under a `location` object (`{"detail", "sqlstate", "constraint", "location": {"table", "column", "schema"}}`), and `location` is omitted when none is set. A value written before this change, `{detail, sqlstate, constraint}`, still deserializes.
- **One source for the detail, and what `Display` prints.** The format is unchanged (`database: {detail}`), but `detail` is now the server's message text, from one function shared by `cratestack_error_from_sqlx` and the unique-violation classifier. So the generic path no longer ends in sqlx's ` at line N` suffix, and at the sites below, which used to print sqlx's `error returned from database: ` prefix, that prefix is gone.
- **No URL or password from a connection error, in the result or the log.** sqlx `Configuration` and `Tls` errors map to a fixed message (`database connection configuration error`, `database TLS error`); the cause is dropped, and the error-level log line names only the kind (`kind = "configuration"` or `"tls"`), never the cause text. Both stay `Database`, so a TLS or configuration fault is still not retryable.
- **Previously untyped errors now carry their SQLSTATE.** The migration runner (`apply_pending`, `status`, the migrations table DDL), the idempotency store, the audit-table bootstrap and the materialized-view refresh used `Database(error.to_string())`. They now go through `cratestack_error_from_sqlx`, so SQLSTATE, constraint and table survive, and a lost or refused connection, a closed pool or a pool timeout is `Unavailable` (503) instead of a 500. At these sites a connect or I/O failure therefore shows `Unavailable`'s text in place of the old sqlx text. No newly typed site can return a missing row, so none gains `NotFound`.
- **`cratestack-service`: `run_migrations` classifies its connect like the pool.** It now connects through `PgPoolConfig::connect`, so an unreachable server is `Unavailable`, and a rejected role or database, a bad URL or a TLS fault is `BadRequest`, the same as the service's own pool; no message echoes the URL.
- **`cratestack-service`: `ServiceConfig` no longer prints credentials.** Its `Debug` redacts the password of `database_url` and `redis_url` (a value that does not parse as a URL is hidden whole) and `object_storage_secret_key`; every other field still prints.
- **Not changed.** The embedded (rusqlite) mapping, the wire shape and the public message of every 5xx (still "internal error"). Nothing reaches `cratestack-client`.

## 0.20.6 (2026-11-20)

### A byte-payload subscription backplane, and a CBOR `NOTIFY` envelope (A24 decision 366 O2)

Needed by A24, which fans CBOR-encoded rows out across replicas over Postgres `NOTIFY`: the backplane carried text only. **Breaking edges:** under the CBOR envelope a plain-text `publish` or topic message must fit in about **5,900 bytes** (a one-character channel; less the channel's length: 5,866 for a 35-character topic channel), against about 7,870 (7,840) under JSON, because the 7900-byte `NOTIFY` limit now applies to base64 text. A text payload between those sizes used to be sent and now errors (`BadRequest`) unless `use_json_envelope()` is on, which keeps the JSON figure; a model event over the limit still falls back to its outbox row. **Source-breaking edges:** `BackplaneMessage` gains `Bytes` and is now `#[non_exhaustive]` (a `match` on it outside `cratestack-core` needs a wildcard arm, this release and every later one that adds a variant), and `SubscriptionBackplane` gains `publish_bytes`, which is defaulted, so a hand-written backplane still compiles but **refuses bytes** with an `Internal` error ("this backplane does not carry byte payloads") until it overrides it. `LocalHub::deliver` (`#[doc(hidden)]`) now takes a `BackplaneMessage`, not an `Arc<str>`. A **rolling deploy from 0.20.5 needs the option below.**

- **API (`cratestack-core`, re-exported by the facades).** `BackplaneMessage::Bytes(Arc<[u8]>)`; `SubscriptionBackplane::publish_bytes(&self, channel, payload: &[u8]) -> BackplaneFuture<Result<(), CratestackError>>`. `InProcessBackplane` and `PgNotifyBackplane` implement it. A subscriber receives exactly what was published, in order: `Payload` for text and `Bytes` for bytes, mixed on one channel.
- **Text-only consumers skip a stray `Bytes`.** The model feed (`model_events`), a topic's `subscribe` and the revocation follower treat a byte message on their channel as malformed: a `warn!`, the message skipped, the stream or follower keeps running (a revocation follower's "no payload can end it" property is unchanged).
- **The `PgNotifyBackplane` envelope is CBOR.** A `NOTIFY` on `cratestack_events` is now `cbor:` followed by the base64 (standard, padded) of a CBOR map `{"v": 1, "c": channel, "t": text | "b": bytes | "r": outbox event_id (16 bytes), "n": nonce}`; the `cbor:` marker cannot be confused with the legacy JSON, which starts with `{`. Unknown keys are skipped; an unknown `v` is refused. The 7900-byte limit now applies to that final text (so a byte payload fits up to about 5.8 KB). A text model event over it still goes as a reference to its outbox row; `publish_bytes` over it has no row to refer to and returns `BadRequest` naming the payload size, the encoded size and the limit, never truncating.
- **The reader accepts both envelopes**, so a 0.20.6 replica reads a 0.20.5 replica's notifications (leading whitespace before the JSON is allowed, as 0.20.5 allowed it). A notification that is neither, or is ambiguous, is logged (`warn!`) and skipped; the listener keeps running: bad base64 or CBOR, an unknown version, no payload, a duplicate key, more than one payload key (`t`/`b`/`r`, or JSON `p`/`r`/`b`), or bytes after the CBOR map. The nonce is ignored whatever its type or sign.
- **Rolling deploy from 0.20.5.** A 0.20.5 reader cannot read the CBOR envelope: its JSON parse fails and it skips the notification, so model events and topic messages written by a 0.20.6 replica would not reach it. `PgNotifyBackplane::use_json_envelope()` (and `with_json_envelope()`, a thin wrapper for a builder chain) switches **every notification this process writes** to the legacy JSON envelope: every `PgNotifyBackplane` in the process, built before or after the call, and the writers that hold no backplane (a model event's write path, a topic's `publish_in_tx`). It is a process switch, not a per-backplane setting: call it once at startup, before the first write (earlier writes went out as CBOR), and it cannot be undone in-process. A byte payload goes as base64 in a new field, `b`, which 0.20.5 readers ignore, so bytes reach 0.20.6 replicas only. Step 1: deploy 0.20.6 with the switch on every replica. Step 2, once no 0.20.5 replica is left: remove it and redeploy.
- **A model event whose notification cannot fit even by reference** fails the write with `CratestackError::Internal` (the model name is the schema's, not the caller's input), instead of committing an event no subscriber is told of. In 0.20.5 the same case failed the statement with a database error, but only from a model name of about 7,900 characters; under CBOR the channel (`cratestack.model.<name>`) plus the reference is over the limit from a name of about 5,880 characters (JSON: about 7,860).

**Transport parity.** Server-internal; no request or response surface changes (REST, RPC and the generated clients are untouched, and MCP is exempt).

## 0.20.5 (2026-11-20)

### Ending a live subscription when its principal is revoked, suspended or signed out (cratestack#1381)

Additive on the wire; **one source-breaking edge**: `CratestackError` (already `#[non_exhaustive]`) gains the variant `StreamEnded(StreamEndNotice)`, so an exhaustive-looking `match` with a wildcard is unaffected but a hand-written mapping of every variant needs an arm. A stream authenticated once, at open, and only its credential's `exp` ended it; a device revoked a minute later kept receiving events. Now the app calls `revoke` and every stream and socket session of that principal ends, on every binding (SSE, cbor-seq, WebSocket, WebTransport), REST and RPC alike.

- **New in `cratestack_core` (re-exported by the facades):** `StreamRevocations` (`revoke(key, reason, until) -> usize`, `watch`, `watch_context`, `end_all`, `publish`, `follow`, `follow_with`, `with_max_tombstones`, `with_keys`, `with_clock`, `keys_of`, `watching`, `tombstones`), `RevocationKey::{Subject, Session, Signer, Custom}`, `RevocationWatch`, `RevocationKeysFn`, `default_revocation_keys`, `ResyncPolicy::{EndAll, Ignore}` (default `EndAll`), `REVOCATION_CHANNEL` (`"cratestack.revocation"`), `DEFAULT_MAX_TOMBSTONES`, `StreamEndReason` (`#[non_exhaustive]`: `CredentialExpired`, `StreamLifetime`, `SessionEnded`, `PrincipalSuspended`, `DeviceRevoked`, `RevocationResync`), `StreamEndNotice { reason, message }`, `CratestackError::StreamEnded`, and `SubscriptionDispatcher::revocations()` (defaulted to `None`). In `cratestack-axum`: `until_principal_ends` and `StreamBounds` (`until_credential_expires` stays, as a wrapper). Runtime: `SqlxRuntime::{with_stream_revocations, stream_revocations}`; generated `Cratestack::stream_revocations()` and `CratestackBuilder::with_stream_revocations(..)` (on `db = None`, only for a schema that declares a `topic` or a `subscription procedure`, as `Cratestack` stays the zero-field `Copy` marker otherwise).
- **Wire.** Every terminal end carries `details: {"reason": "<snake_case>"}`. The two ends that existed keep their code and message (`unauthenticated` / `"credential expired"`, `unavailable` / `"stream lifetime"`); new: `session_ended` (401), `principal_suspended` and `device_revoked` (403 `permission_denied`), `revocation_resync` (503 `unavailable`). A socket session gets its own `{id: 0, err}` and closes 4401 / 4403 / 4500 (4500 = retry, not sign out).
- **Tombstones.** `until` keeps the key refused for new stream opens (and socket `Init`s) until then, so a cached context cannot reopen; `None` ends live streams only. They refuse stream opens only: refusing unary calls stays the `AuthProvider`'s job. A flood is bounded by `with_max_tombstones` (soonest-lapsing dropped first, with a `warn!`); the open path checks lapse at lookup and never scans, and pruning and eviction use an index ordered by `until`, so they cost O(log n).
- **Keys.** `default_revocation_keys` reads `subject()`, a `sid` claim only when it is a string (`sid` is not a reserved claim), and the signer thumbprint of a signed open. `with_keys` replaces it for streams and sockets alike.
- **Across replicas.** `publish(&backplane, key, reason, until)` revokes locally and sends on `cratestack.revocation`; `tokio::spawn(registry.follow(backplane))` applies what other replicas send (resubscribing after a gap). A `Resync` / `Lagged` / dropped listener ends every watched stream with `revocation_resync` unless `follow_with(.., ResyncPolicy::Ignore)`. **The follower cannot be ended by a payload.** An `until` too far ahead to represent used to panic the follow task, and every later revoke was then lost; it now still revokes, and clamps the tombstone to 24 hours only for an `until` no `SystemTime` can hold (`until` is integer seconds since the epoch; a fraction or numeric string, as `extract(epoch from ...)` yields, is accepted and rounded up, and a negative, NaN or non-numeric one revokes with no tombstone and a `warn!`). A `stream_lifetime` or `revocation_resync` revoke keeps no tombstone, since the client retries those reasons without a cap. A malformed payload is logged (`warn!`) and skipped. A `reason` this version does not know (a newer replica, during a mixed-version rollout) still revokes the key, as `session_ended`, rather than failing open. However the follower ends (returning, panicking, being dropped or aborted) it applies its `ResyncPolicy` last, so no stream is left trusted with nothing listening. `publish` revokes locally first and keeps that when the backplane then refuses: it returns `Err`, the count is lost, and only other replicas missed it (retry).
- **Behaviour changes.** WebTransport now closes the session with 4401 at the credential's `exp` (WebSocket already did). A WebSocket / WebTransport `Init` refresh re-registers the session but does not extend streams already open (unchanged, now pinned by a test). A hand-written `SubscriptionDispatcher` gets none of this, as with expiry. **Every open subscription is told why before the socket closes.** On a revocation or an expiry the WebSocket session sends each open subscription its own `{id, err}` frame, in id order, then `{id: 0, err}` and the close (the streams' own frames come from other tasks and lost the race to the close, so a client read a bare close); WebTransport has one stream per subscription, so the session announces the end to every stream task and waits (at most 1 s) for them to write their `err` before it refuses and closes. Both bindings now check revocation first and an `Init` refresh checks the watch it is replacing, so a revoke landing mid-refresh ends the session instead of being forgotten. A WebSocket now reads the peer to its `Close` (1 s at most) before dropping the socket: closing with the peer's `Pong` unread made the kernel reset the connection, which could destroy the frames just sent.
- **Clients: the end reason, typed.** Every generated client reads `details.reason` of the terminal `err` frame (and of the `{id:0, err}` frame a closed socket session sends), on REST and RPC, over every binding. Rust: `ClientError::stream_end_reason() -> Option<StreamEndReason>` (`None` for a refusal, an end without a reason, or a reason this client does not know: fall back to the code). TypeScript: `CratestackSubscriptionError.endReason`, an exported `StreamEndReason` union, `isTerminalEndReason`, `shouldResubscribe` and `resubscribeDelayMs` (`src/subscription-end.ts`, re-exported from `subscriptions.ts`; emitted with every package that has a subscription). Dart: `CratestackSubscriptionException.endReason` and the `CratestackStreamEndReason` enum (`unknown` for a reason a newer server sent, `null` for none), with `isTerminal` and `resubscribes`. **A session's `{id: 0, err}` is the terminal error of every subscription on that socket**: the Rust WebSocket client, the TypeScript socket runtime (for every open route, and for subscriptions opened later on that dead socket) and the Dart socket reader read it as the stream's own error, with its code, message and `details`, instead of skipping it and ending cleanly (Rust, Dart) or reporting a details-less `socket closed (4401)` (TypeScript), so a stream a revoke ended is never resubscribed as if the socket had merely dropped. The TypeScript WebTransport runtime moves to its own template (`src/subscription-webtransport.ts`, with `src/subscription-socket-support.ts` for what both sockets share), re-exported from `subscription-sockets.ts` so imports are unchanged.
- **Retry helpers no longer retry suspension or revocation.** Riverpod's `cratestackSubscriptionRetry` returns `null` (no retry) for `session_ended`, `principal_suspended` and `device_revoked`, and jitters the default backoff for `stream_lifetime` and `revocation_resync`; `credential_expired` keeps the default retry, since only your app can refresh the credential. The `--tanstack` `useSubscriptionQuery` used to set `retry: false`; it now retries `stream_lifetime` and `revocation_resync` (jittered, with no cap on the count: a stream that ends `stream_lifetime` every hour is reopened every hour, where a five-failure cap stopped it after about five) and nothing else. Riverpod's default retry gives up after ten tries, so for those two ends `cratestackSubscriptionRetry` computes its backoff from a bounded count and never returns `null`. The `--swr` `useSubscription` did not retry at all; it now reopens those two ends after a jittered backoff and surfaces every other end as `error`, as before.
- **Not in this change.** A periodic policy re-check.

**Transport parity.** The bound sits in the generated open functions every REST and RPC subscription open goes through; MCP is exempt (ADR 0002 D5).

## 0.20.4 (2026-11-16)

### A signed subscription open: the generated clients (cratestack#1378, part B2)

Additive on the wire; **one source-breaking change for hand-built Rust code** (the first bullet). Part B2 of #1378, the client half of the signed open the server serves since B1: the generated Rust, TypeScript and Dart clients open a subscription marked `@frames(unsigned)` signed, and read the plain frames that answer. The rule that "a client with an envelope never sends a plain subscription" is unchanged: what changed is that the one kind that can be sealed now is, instead of every subscription being refused locally.

- **Rust: `SubscriptionTarget` gains two fields**, `frames: Option<FramesMode>` and `seal_route: String`. This is a **source break for a hand-built `SubscriptionTarget { .. }` literal** (add `frames: None, seal_route: String::new()` to keep the old behaviour); generated code is unaffected. `FramesMode` is re-exported from `cratestack_client_rust` (and so `cratestack::client_rust`).
- **Rust: what `subscribe()` does with an envelope.** A target marked `Some(FramesMode::Unsigned)` is opened by sealing the request (`POST` with the input as its CBOR body on RPC, `POST /rpc/subscribe/{op}`; `GET` with the canonical query and the sealed message as the body on REST) with `Accept: <stream type>, application/cose`. `SubscriptionTransport::Auto` picks **cbor-seq** (never a socket); `Sse` and `CborSeq` are honoured. **Every `subscribe()` seals anew, with a fresh nonce**, so a resubscribe is never a replay. Everything else is `EnvelopeError::StreamsUnsupported`, refused **before anything is sent**: an unmarked subscription, a `WebSocket` or `WebTransport` pin, a REST route on `wasm32` (a `GET` with a body is not sendable by `fetch`; use `transport rpc`), and a `@stream` procedure. (Before this a client with an envelope and a socket-capable build could open an *unsealed* socket; it cannot now.)
- **The answer is checked, because the frames are hints.** A response that is not a COSE message is accepted as the stream only if it is a 2xx with `Cratestack-Frames` exactly once, with the value `unsigned`, and a `Content-Type` that is the stream type that was asked for. Anything else is the new **`EnvelopeError::UnsignedFramesRefused`** (code `envelope_unsigned_frames_refused`; `RuntimeErrorCode::InvalidResponse` over the bridge): a plain `200` a proxy forged, or a stream whose marker a proxy stripped, is never read as frames. A COSE answer is opened: a non-2xx is the remote error it carries (`ClientError::Remote`), a 2xx is `InvalidResponse`. An unsigned non-2xx is `ContractUnsupported` for the `426` contract refusal and `Unsigned` otherwise, as on a unary call. `EnvelopeError` is `#[non_exhaustive]`, so a new variant is not a break.
- **TypeScript: `createSealedSubscriptions({ cose, contracts })`** in `@cratestack/cbor` (and `@cratestack/cbor/cose`), passed to the generated runtime as `subscriptions: { seal }`. **RPC only**: a REST route is a `CoseFailure("misuse", ..)` before any `fetch`, because `fetch` refuses a body on a `GET` (cratestack#1407). It never opens in plain: an op `cose` declines, or with no contract, is a `SealRequired`. The generated runtime sends a `POST` of the input's CBOR through the sealer's `fetch`; `"auto"` picks `"cbor-seq"` when a sealer is set; an unmarked subscription or a socket pin (`"websocket"`, `"webtransport"`) is a `CratestackSubscriptionError` with code **`streams_unsupported`**, with nothing sent. The same marker and type check throws **`UnsignedFramesRefused`** (a `CoseFailure`, code `rejected`). **The sealed `fetch` is sent with `redirect: "error"`**, and an answer that comes back `redirected` anyway is refused as a `CoseFailure` (code `rejected`): a hop never gets the signed open. An **unsigned** non-2xx answer (a status any hop can forge) is returned as a bodiless, tagged response and read as a `CratestackSubscriptionError` with code **`unsigned_refusal`** and its status, never with a `code` taken from its body; a refusal the sealer opened keeps its real code. A sealed success is now a `CoseFailure("rejected", "a subscription answered with a sealed success")`. The generated package gains `src/subscription-open.ts` (the open and codec both readers share) and `src/subscription-sealed.ts` (the sealed choice of reader). A sealed refusal's CBOR body is now read as the error it is. **`createSealedFetch` (REST) now refuses, with a `misuse` before any `fetch`, a call whose `Accept` names a stream type**: it never sealed one correctly.
- **Dart: the generated client never seals; the app's `CratestackHttpTransport` does, and the app opts in.** The new **`CratestackSubscriptionOptions.sealsSubscriptions`** (default `false`) says the transport seals requests. **Off, nothing changes from before this feature**: no `extra`, no marker check, and an answer without `Cratestack-Frames` is accepted. **On**, `CratestackSubscriptionTarget`'s new optional `frames` and `sealRoute` take effect: for a marked target the HTTP readers put `cratestack.frames`, `cratestack.route` and `cratestack.contract` in `CratestackHttpRequest.extra` (never on the wire), and refuse a 2xx that is not the unsigned stream asked for with a `CratestackSubscriptionException` whose code is **`unsigned_frames_refused`**. With the opt-in on, an unmarked subscription and a `webSocket` or `webTransport` pin (a socket has no sealed open) are **`streams_unsupported`**, thrown before anything is connected or sent, and `auto` reads `cborSeq`, as in Rust and TypeScript. `CratestackHttpResponse` gains **`opened`** (default `false`): a sealing transport sets it on a refusal it verified and opened. With the opt-in, any other non-2xx is unsigned, a hint any hop can forge, and is **`unsigned_refusal`** with its status, its body never read for a code; an opened refusal keeps its real code (JSON, or the CBOR it opened to). A refusal or `err` frame whose `code` is not a string is a typed exception (`unknown`), not a `TypeError`. The riverpod `cratestackSubscriptionRetry` does not retry `unsigned_frames_refused`, `streams_unsupported` or `unsigned_refusal`, which repeat. The seam doc documents what a sealing transport must do.
- **Browsers: expose `Cratestack-Frames` for a cross-origin client.** The marker is not a CORS-safelisted response header, so a cross-origin browser client (the TypeScript one, on `fetch`) cannot read it unless the server sends `Access-Control-Expose-Headers: Cratestack-Frames`; without it every sealed open fails closed with `UnsignedFramesRefused`. Same-origin clients, native Rust and Dart need nothing. See the signed-transport guide.
- **Not in this change.** The Flutter bridge (`RuntimeHandle::with_envelope` still has no streamed open; the follow-up), a REST `POST` open (browsers cannot send the REST form, #1407), and a client with its own session cap: the server's `RateLimitLayer::for_subscriptions` still applies. A forged `unavailable` frame can make a client resubscribe in a loop: use a jittered backoff.
- **Tests.** Rust: unit tests of the header checks, and end-to-end against the generated server, on REST and RPC, through a tampering proxy (stream; marker stripped; forged `200`; wrong `Content-Type`; unsigned error; unmarked and socket-pinned with nothing sent; `@allow` `403`; replayed bytes `401` while a second `subscribe()` works; the lifetime ending as `Remote` `unavailable`). TypeScript: package tests for the sealer and the REST refusal, generator and real vitest runs of the generated runtime. Dart: generator assertions for both modes of the opt-in and a fixture test with a fake transport, run by `just verify-dart`; the `flutter-riverpod` example was regenerated for the new seam doc and `opened` field. Also Rust: the choice of binding is a unit-tested function (a socket pin, an unmarked target and a REST route on `wasm32` are refused), a sealed success is a unit-tested `InvalidResponse`, and end-to-end a redirect is not followed and an unsigned `426` is `ContractUnsupported`.

**Transport parity.** All three generated clients land together, as does the server half already on `main` (REST and RPC). The two transports differ only where the platform forces it: a sealed REST open is a `GET` with a body, sendable from Rust on native targets and not from a browser, so TypeScript is RPC-only and Rust refuses REST on `wasm32`. MCP is exempt (ADR 0002 D5).

### A signed subscription open that streams unsigned frames: the server half (cratestack#1378, part B1)

Additive on the wire, with **one behaviour change on RPC** (the second bullet). Part B1 of #1378: the envelope layer now serves a signed open of a subscription marked `@frames(unsigned)`. The open is verified like a unary call; the stream that answers carries **plain, unsigned frames** (a client may treat them only as hints, ADR 0006), labelled `Cratestack-Frames: unsigned`. **No generated client opens one yet:** the Rust, TypeScript and Dart clients still refuse a sealed subscription open locally (`StreamsUnsupported`), unchanged, and they follow in a later PR. Until then this is reachable only by sealing the open by hand (`ClientEnvelope::seal_call`).

- **What opens signed.** Only a subscription the schema marks `@frames(unsigned)`, over a router whose layer holds the generated `SUBSCRIPTION_FRAMES` table (the generated `envelope_layer(..)` passes it). Every other signed subscription open is as before: on RPC a sealed `406` **before** the handler runs; on REST the handler runs and its stream is replaced by a sealed `406`. An empty table (the default for a hand-built layer) opens nothing, so this fails closed.
- **RPC now binds `POST /rpc/subscribe/{op_id}`.** The resolver used to bind only `GET` and `HEAD` there, so a `POST` to it was *unresolved*. Under `policy(EnvelopeMode::Required)` that was already refused (a `405`), and it is now the coarse unsigned `401`. It reached the handler unsigned under any policy whose `unresolved_mode` is not strict (`Required` and `UnsignedRequestSealedReply` are strict), for example `policy(EnvelopeMode::Required).unresolved_mode(Optional)` or a custom `EnvelopePolicy`: a pre-existing bypass that this closes, since the route is now the op, bound with its real method. Under `policy(UnsignedRequestSealedReply)`, an unsigned `POST /rpc/subscribe/{op}` changes from a `405` to the unsigned sealed-reply path, which refuses a subscription with the unsigned `406` before the handler runs. A `PUT` or `DELETE` is a `405` listing `GET, POST`. The generated handler already served `POST`; this only makes the layer see it.
- **The open must name its stream.** The request's single `Accept` must contain, literally, `application/cbor-seq` or `text/event-stream` (the first one listed wins; parameters and case variants do not match). `*/*` alone, no `Accept`, or two `Accept` headers is a sealed `406`, and so is a sealed `HEAD` on a subscription. The layer reads `Accept` before it rewrites it for the router, then sets it to the one stream type, so the handler negotiates exactly that binding.
- **The answer.** This is the one exception to "a signed request's answer is always sealed", and it holds in **every mode that accepts a signed request** (`Required`, `Optional` and `UnsignedRequestSealedReply`): a marked, verified open streams unsigned under all three. A 2xx stream in the requested type is returned **unsealed**, with `Cratestack-Frames: unsigned` and `Cache-Control: no-store` (replacing the encoder's `no-cache`), and without `Cratestack-Payload-Type`. Anything else (a `403` from `@allow`, a malformed input, a stream of another type) goes through the normal response sealing, so a refusal is a **sealed** error and a client never mistakes it for frames. Verification failures are unchanged: the coarse unsigned `401` (replay, tamper, wrong audience, a signer the principal mapper refuses), and the unsigned `426` for an old op digest. The handler sees the verified signer and the mapped principal, as on a unary call.
- **A stream lifetime.** Plain frames mean one signed open vouches for a stream for a bounded time. `EnvelopeLayerBuilder::max_signed_stream_life(Duration)` (default `DEFAULT_MAX_SIGNED_STREAM_LIFE`, one hour; `build` refuses zero, and anything above `MAX_SIGNED_STREAM_LIFE`, 24 hours, with a `Validation` error naming the cap) puts a `SignedStreamDeadline` in the request extensions, and the generated handlers, now calling `serve_subscription_with(binding, &extensions, open)`, end the stream with the terminal `err` `unavailable` / `"stream lifetime"` when it passes; the client resubscribes with a fresh signed open. The credential's own `exp` still applies and wins if it comes first (`unauthenticated` / `"credential expired"`). Because the cap keeps the lifetime representable, a configured lifetime can never fail to produce a deadline; the per-open overflow path remains only as a defensive fallback. Clients should resubscribe with **jittered backoff**: a forged unsigned `err` frame is indistinguishable from a real one.
- **A busy source cannot starve a deadline.** `until_stream_deadline` and the pre-existing `until_credential_expires` polled the item stream before the clock, so a source that was always ready never reached it. Both now check the clock first: a passed lifetime or expiry ends the stream before the next item. The deadline needs the runtime's timer to run, as it does with any hyper body, which yields on socket I/O: a source that never yields to the runtime at all would still block it.
- **New.** `cratestack_core::FRAMES_HEADER` (`"Cratestack-Frames"`); in `cratestack::rpc`, `serve_subscription_with`, `SignedStreamDeadline` and `until_stream_deadline` (`serve_subscription` is unchanged and delegates); `EnvelopeLayerBuilder::max_signed_stream_life`, `DEFAULT_MAX_SIGNED_STREAM_LIFE` and `MAX_SIGNED_STREAM_LIFE`. The four generated handlers call `serve_subscription_with`, so **a crate must rebuild against this version**: the generated code references the new function.
- **Limits, stated.** The frames of a signed stream are not authenticated, and neither is `Cratestack-Frames`: a client reads both as hints. Refusal detail is lost once sealed (a client sees the status and the sealed body, not the plain message). There is no per-principal cap on concurrent signed streams: front the router with `RateLimitLayer::for_subscriptions`. A sealed REST open is a `GET` with a body, which browsers, `fetch` and wasm cannot send (#1407); the RPC `POST` is the form every client can use. Design `subscriptions-websocket.md` §7.4; ADR 0006 is amended in cratestack-docs.

**Transport parity.** The server half lands on REST and RPC together (all four generated handlers take the deadline; the REST lookup is method-qualified, the RPC one is by op id). The client half (Rust, TypeScript, Dart, and the swr and riverpod layers) is the next PR, recorded here rather than silently omitted: until it lands no client opens a signed subscription, so none can be wrong. MCP is exempt (ADR 0002 D5).

### `@frames(unsigned)` on a `subscription procedure`: accepted and recorded in the contract, no runtime effect yet (cratestack#1378, part A)

Additive; **no behaviour change at runtime.** Part A of #1378, the signed subscription open: the schema syntax, its checks, its place in the contract digest and a generated table. The runtime half, where a sealed open actually streams, is the second half of #1378 and is **not in this release**: until it lands, a subscription under a required envelope is still refused with the sealed `406`, marked or not.

- **Syntax.** `subscription procedure feed(args: A): T @frames(unsigned)`. `@frames(sealed)` (signed frames, #1020) and `@frames(chain)` (chain mode, #1008) are reserved and refused with a message naming that issue; any other argument is refused; so is a second `@frames`. `@frames` is refused on a unary `procedure`, a `model` (including an `@@subscribe` model feed, which is deferred) and a field. Model feeds take no frames mode yet.
- **Contract.** `@frames` is **not** on the drop list, so adding or removing it moves that subscription's op-contract digest and the whole-client digest, and no other op's digest. **Marking an existing subscription `@frames(unsigned)` therefore changes the whole-client digest:** an older signed client then gets a `426` on a signed `/rpc/batch` bound to the old digest, as with any breaking contract change. In the contract classifier, adding or removing it is **wire-incompatible** and fails closed, with a reason that says it is a trust decision on the stream: `contract check` refuses a lock whose older generation lacked, or had, the attribute. `print-ir` and `contract print` show it.
- **New, in `cratestack-core` (all four facades glob-re-export `cratestack_core::*`).** `FramesMode` (`#[non_exhaustive]`, one variant `Unsigned`, serialised as `"unsigned"`), `Procedure::frames()`, `parse_frames_attribute`, `parse_frames_argument`, `is_frames_attribute`, `SubscriptionFrames` and `subscription_frames(&Schema)`.
- **Generated.** `include_server_schema!` emits `SUBSCRIPTION_FRAMES: &[(&str, FramesMode)]` beside `ACCEPTED_CONTRACTS`, keyed like it (`procedure.<name>` on RPC, `GET /$procs/<name>` on REST): exactly the marked subscriptions, empty when there are none. The generated `axum::envelope_layer` passes it to the new `EnvelopeLayerBuilder::subscriptions(..)`, which stores it. **Nothing reads it**: the default is empty, which the runtime half must treat as "no subscription may open signed" (fail closed).
- **Skills and docs.** Not updated in this release, on purpose: the attribute does nothing at runtime, and documenting a surface that does not work yet would teach agents to generate code that fails. Both are written with the runtime half.

## 0.20.3 (2026-11-16)

### Subscriptions over `application/cbor-seq`: the server binding and the Rust, TypeScript and Dart clients (cratestack#1001)

Additive on the wire; **one source-breaking change for Rust clients** (below). PR 2 of 2 for #1001. A subscribe route now answers `Accept: application/cbor-seq` with a CBOR sequence of the frames SSE carries, CBOR-encoded, so a CBOR-only client (or one behind a proxy that mangles `text/event-stream`) can subscribe over plain HTTP with items in their CBOR shapes: a `Uuid` is a byte string, as on a unary CBOR call and on the sockets.

- **Wire.** Each item of the sequence is one `ServerFrame` (design `subscriptions-websocket.md` §7.3): `{id: 1, ready: {}}` first, then `{id: n, next: <item>}` per event (`n` counts up from 2, as on SSE), then exactly one terminal frame, `{id, err}` (a model feed's overflow is `unavailable`) or `{id, end: {}}` when the source simply ends. SSE sends nothing when a source ends; cbor-seq sends `end`. While nothing is due a bare CBOR `null` (`0xf6`) goes out every 15 s. It is a keep-alive, not a frame. A refusal before the stream (bad auth, policy, `406`, a bad body) is the same JSON error body as for SSE, with its own status. The ids count up per frame, as on SSE; WebTransport instead carries one subscription id on every frame. The response carries `Content-Type: application/cbor-seq`.
- **`Vary: Accept`.** Every subscribe response, SSE or cbor-seq, and every refusal the generated subscribe handler makes, now carries `Vary: Accept`, set once by the handler, so a cache keeps the two bindings of one URL apart. A compact answer (`application/vnd.cratestack.compact+…`) adds its own second `Vary` line naming `Cratestack-Contract`; caches combine the lines. A refusal made before the handler runs (axum's `413` body limit, a `405`, a path rejection, the `RateLimitLayer` `429`, an `EnvelopeLayer` error) does not. The literal `Accept` matching is unchanged (q-values are not parsed).
- **Routes.** All four generated subscribe routes get it at once, REST and RPC together: `GET` and `POST /rpc/subscribe/{op_id}`, `GET /$procs/<name>` and `GET /<plural>/$subscribe`. REST has no `POST` subscribe form for SSE either, so none is added. The bounds are SSE's: the credential-expiry cut-off (`until_credential_expires`, inside the feed both bindings share) and the open's rate limit apply; `SessionRegistry::admit`, the per-principal session cap, is used only by the WebSocket and WebTransport bindings, not by SSE, so cbor-seq does not use it either.
- **`Accept` negotiation.** `application/cbor-seq` selects `SubscribeBinding::CborSeq`; `text/event-stream` and `*/*` stay SSE. Entries are matched literally, as before, and **the first entry this server speaks wins**, so `application/cbor-seq, text/event-stream` is cbor-seq and `text/event-stream, application/cbor-seq` is SSE. A missing or unacceptable `Accept` is still `406` before authentication. **The `406` message changed** to `subscription endpoint requires Accept: text/event-stream or application/cbor-seq`; match on the status or the `not_acceptable` code, not the text. `validate_subscribe_accept_header` (deprecated) is unchanged and still SSE-only, with the old message.
- **New, in `cratestack::rpc`.** `SubscribeBinding::CborSeq`, `SubscribeBinding::codec()` and `SubscribeCodec` (the JSON or CBOR codec a dispatcher encodes items with; the generated handlers now pass `binding.codec()` where they passed `SseCodec`), `encode_subscription_cbor_seq_response` and `decode_subscribe_open_body`; the media type is the existing `cratestack::CBOR_SEQUENCE_CONTENT_TYPE` (at the crate root, not under `rpc`, on both the `cratestack-pg` and `cratestack-api` facades). `SseCodec` stays.
- **`POST /rpc/subscribe/{op_id}` takes a CBOR body.** The open body is decoded by `Content-Type`: `application/cbor` is CBOR, anything else (including none) is JSON, as before. A CBOR byte string in the input reads as the integer array a JSON `Bytes` would.
- **Rust client (`cratestack-client-rust`).** New `SubscriptionTransport::CborSeq`: it `GET`s the SSE route with the new `Accept` and reads the body incrementally. **Breaking for an exhaustive `match` on `SubscriptionTransport`** (the enum is not `#[non_exhaustive]`): add an arm. `Auto` never picks it; pin it with `ClientConfig::with_subscription_transport`. A `null` keep-alive is skipped; one frame is capped by the existing per-event cap (`ClientError::EventTooLarge`, default 1 MiB), also settable as `ClientConfig::with_max_subscription_frame_bytes` (the same field as `with_max_sse_event_bytes`, which stays); a response whose `Content-Type` is not `application/cbor-seq`, or whose first frame is not `ready` (an `err` first is the open's refusal), is an `InvalidResponse` error; so is a body that ends inside a frame, or between frames without `end` or `err`, never a quiet end, because the server always sends a terminal frame and a stop without one is the connection dropping.
- **TypeScript client.** `subscriptions: { transport: "cbor-seq" }`. Frames are split by `./cbor-item`'s structural walker (the one the `@stream` scanner is built on) and decoded by `@cratestack/cbor`, loaded on first use (a dependency of an RPC package, an optional peer of a REST one). The cap is `maxEventBytes`; the errors are `CratestackEventTooLargeError` and `CratestackSubscriptionError`. Before the first frame it refuses a response whose `Content-Type` is not `application/cbor-seq` and a stream that does not open with `ready`; an item that is not a map is a `CratestackSubscriptionError` (`invalid_response`). A model event's `event_id`, a 16-byte CBOR byte string on this binding, is revived to the canonical UUID string, as `data`'s `Uuid` fields are. A REST package with a subscription now also emits `src/cbor-item.ts` and `src/cbor-argument.ts`, which an RPC package already had; other packages are unchanged. `"auto"` never picks it.
- **Dart client.** `CratestackSubscriptionTransport.cborSeq` (a new enum value; **an exhaustive `switch` over it needs an arm**), reading through the same `cbor_item` walker and `cratestack_cbor` codec as any CBOR response, with `maxEventBytes` as the cap (`CratestackEventTooLargeException`) and the same stop-short errors. It refuses a response whose `Content-Type` is not `application/cbor-seq`, a first frame that is not `ready`, and a frame that is not a map (`CratestackSubscriptionException`, `invalid_response`). `CratestackModelEvent.eventId` now reads a 16-byte `event_id` (a list of 16 integers through the bridge) as the canonical UUID string, on every binding. `auto` never picks it.
- **Not in this change.** `Auto` selection of cbor-seq, compression, resumption, and MCP (exempt, ADR 0002 D5).

**Transport parity.** REST and RPC ship together (all four routes), and so do the Rust, TypeScript and Dart clients, including the swr and riverpod layers, which use the same runtime. MCP is exempt (ADR 0002 D5).

### `cratestack::rpc`: `negotiate_subscribe_binding` and `serve_subscription`; a bad `Accept` is 406 before authentication, now tested (cratestack#1001)

Additive; no behaviour change. PR 1 of 2 for #1001: the four generated subscribe routes (RPC `GET` and `POST /rpc/subscribe/{op_id}`, REST procedure `GET /$procs/<name>`, REST model `GET /<plural>/$subscribe`) now share one path, so the cbor-seq binding in PR 2 lands in one place.

- **New, in `cratestack::rpc` (`cratestack-axum`).** `negotiate_subscribe_binding(&HeaderMap) -> Result<SubscribeBinding, CratestackError>` chooses the wire binding from `Accept`, with exactly the old matching (`text/event-stream` or `*/*`, literal per comma-separated entry). `serve_subscription(binding, open)` awaits the open future and encodes its stream, or the open failure as the subscribe endpoint's JSON refusal. `SubscribeBinding` is `#[non_exhaustive]` (only `Sse` today), so a later binding is not a breaking change. These are for generated code; hand-written code rarely needs them.
- **Deprecated, unchanged behaviour.** `cratestack::rpc::validate_subscribe_accept_header` keeps its signature and results (a test pins the full 16-row negotiation table) and now calls `negotiate_subscribe_binding`. Move to that function; the old one is deprecated since 0.20.3.
- **The 406-before-401 guarantee, now tested.** A subscribe request with a wrong or missing `Accept` is refused `406` before the caller is authenticated, so an unauthenticated caller with the wrong media type gets `406`, not `401`, and no credential work or feed registration happens. This was already the behaviour; integration tests now pin it at all four routes.

**Transport parity.** No request surface changes. MCP is exempt (ADR 0002 D5).

### `cratestack contract ops`: every op's roles and principal requirement (cratestack#1388)

Additive, non-breaking. `cratestack contract ops --schema <file> [--json]` is a read-only report of every op the schema exposes, with the rules written on it, the roles they name and whether the op can be called with no principal. It exists so a consumer that gates its own artefacts on policies (a relay allowlist per client app, an API gateway's route table) can derive and completeness-check them from CrateStack instead of keeping a hand port of the policy grammar.

- **One analysis, not a second parser.** The `@allow`/`@deny` expression grammar, the term recognisers (`hasRole`/`inTenant`/`auth().isSystem()`, the `auth() ==/!= null` spellings, set membership and comparison) and the extraction of a rule from its attribute moved from `cratestack-macros` into `cratestack-policy`, and the macros call them there, as does their attribute audit. The verb-to-rule-slot table is `model_verb_policy_slot`, read by the macros (descriptor and subscription feed) and by the CLI, so they cannot diverge. `analyse_op_policy` classifies the terms the shared reader produces, so `contract ops` reads every policy exactly as the generated server does, quirks included; how literals holding quotes, escapes, operators or parentheses are read is unchanged and is tracked in cratestack#1392. **Not breaking: a schema that compiled before generates the same code, and one that was refused is refused with the same message.** Checked by lowering every model descriptor, view, procedure, query and subscription module over every `.cstack` in the repository, the docs and skills companions and a set of literal edge cases, on `origin/main` and on this branch: every row identical, `Err` versus `Ok` and the error text included. `crates/cratestack-macros/src/policy/model/tests_literal_readings.rs` pins the edge cases.
- **Newly public in `cratestack-policy`** (every enum `#[non_exhaustive]`): `PolicyDialect`, `OpPolicyAnalysis`, `analyse_op_policy`, `ModelPolicySlot`, `model_verb_policy_slot`, `PolicyAst`, `parse_policy_ast`, `ModelTerm`, `read_model_term`, `ProcedureTerm`, `read_procedure_term`, `parse_string_literal`, `split_list_elements`, `model_rule_expression`, `procedure_rule_expression`, `authorize_attribute_inner`, and the attribute audit (`audit_model_attributes`, `audit_procedure_attributes`, `check_attribute`, `check_count`, `policy_names_in`, `PROCEDURE_POLICY_NAMES`). `cratestack-core` exports the op list the digests are keyed by (`client_ops`, `ClientOp`, `OpTarget`; all `#[non_exhaustive]`).
- **`--json`.** `{ "ok": true, "schema", "transport", "ops": [ { "key", "kind", "allow", "deny", "roles", "requires_principal", "unanalysed", "contract_digest" } ] }`. `key` and `contract_digest` are what `contract digest` prints (an RPC `op_id`, or `"<METHOD> <route>"` on REST). `kind` is `procedure`, `subscription` or `model.<verb>`. `allow`/`deny` are the rule texts as written, in order. Model ops are listed per verb with the `@@allow`/`@@deny` of that verb: `list` reads `list`, `read`; `get` and `subscribe` read `detail`, `read` (a feed decides each event like `get`); `create`, `update`, `delete` their own name; `all` fills every slot. The field set only grows, and the keys come out in this order. Without `--json` it prints a table.
- **`roles`** is every `hasRole("...")` literal *named* anywhere in an `@allow`, sorted and deduplicated: a superset of the roles that grant access, never the grant. A `@deny` adds none. An allowlist must also check `requires_principal` and refuse a non-empty `unanalysed`.
- **`requires_principal`** is `true` exactly when every `@allow` is *always false* for a caller with no principal, or there is none (denied to everyone, empty `allow`). It is never `true` for an op an anonymous caller can pass. Each node is *always false* or *maybe true*: `auth() != null`, `hasRole`, `inTenant`, `auth().isSystem()`, `false` and any comparison with an `auth()` side are always false; `true`, `auth() == null`, comparisons of inputs or fields, `in [...]` and bare booleans are maybe true. `&&` is always false if any branch is, `||` only if all are, several `@allow` lines are alternatives. **Relation quantifiers:** `some` and to-one hops keep an `auth()` comparison always false, but `none` and `every` make it maybe true (`NOT EXISTS (.. AND FALSE)` holds for every row; `every` is vacuously true with no related rows), so `memberships.none.userId == auth().id` reports `false`. Anything not understood is maybe true. `@deny` is not consulted.
- **`unanalysed`** lists the rules the analysis does not understand (a malformed expression, an unknown function, an unrecognised term shape) and any attribute the macros' own audit would refuse (a mis-spaced `@allow (x)`). Such an op reports `requires_principal: false`, so a consumer that gates on it must refuse an op with a non-empty `unanalysed`.
- **Exit codes.** 0 ok; 2 for an unreadable schema, which with `--json` prints `{ "ok": false, "error": ... }` like `contract check`, the message without terminal colour codes.

**Transport parity.** Read-only tooling; no request surface changes. MCP is exempt (ADR 0002 D5).

## 0.20.2 (2026-11-15)

### Published crates require their siblings exactly (cratestack#1390)

Release hygiene, non-breaking for a consumer that already moved every `cratestack-*` pin together. Every `cratestack-*` crate now requires its siblings as `=x.y.z`, not a caret, so one consumer build resolves exactly one CrateStack version. Before, a consumer pinning `cratestack-client = "=0.20.0"` could still resolve `cratestack-core` and `cratestack-policy` at 0.20.1 beside 0.20.0 of everything else, and `cratestack-macros` 0.20.0 then generated code against a core API it was not built with.

- **Upgrading.** Move all your `cratestack-*` pins to the same version in one change: edit the pins, then run `cargo update`. `cargo update -p <one sibling>` on its own now fails, because the siblings require each other exactly, so the whole family moves together. What newly fails to resolve is an older facade pinned beside a newer sibling (for example `cratestack-client` 0.20.0 next to `cratestack-core` 0.20.1) instead of silently resolving a mix.
- **Maintainers.** `just bump` keeps the `=`. New CI job `sibling-pins` (`just check-sibling-pins`, `.ci/sibling-pins-check.sh`) fails on any non-exact `cratestack` / `cratestack-*` requirement (caret, tilde, range, bare version, renamed dependency, target-specific table) in `[workspace.dependencies]` or a published workspace member manifest, and its fixture tests run beside it (`just sibling-pins-test`, `.ci/sibling-pins-tests.sh`). The guard checks the shape of a pin, not its value; a stale value fails at the `cargo metadata` inside `just bump`.

### Security hardening: one SSE event is size-capped in the Rust, TypeScript and Dart subscription clients (cratestack#1379)

Behavioural change: a stream that used to grow without bound now ends. **Breaking for one Rust pattern:** `ClientConfig` gained a `pub` field, so constructing it with a struct literal no longer compiles. `ClientConfig::new(url)` with the builder methods is unaffected. Everything else is additive (`ClientConfig` is not `#[non_exhaustive]` in this change). Every SSE subscription reader buffered bytes until it saw the blank line ending an event, with no limit, so a hostile or broken server (or any intermediary) that never sent the delimiter could exhaust the client's memory. The same class as the CBOR depth limit (cratestack#1315).

- **The cap.** One event may span at most **1 MiB**. The Rust client counts the raw bytes received, line endings and the terminating blank line included; the generated TypeScript and Dart clients count UTF-8 bytes after `\r\n` -> `\n` normalization (blank line included), so they may accept up to one more byte per line. Either way the bound is linear in the cap. The count covers every buffered byte of the event being read: many `data:` lines, and also one endless line with no newline at all. A longer event ends the subscription with a typed error, the connection is dropped, and nothing buffered behind it is delivered.
- **Rust.** `ClientConfig::with_max_sse_event_bytes(n)` (field `max_sse_event_bytes`, default `DEFAULT_MAX_SSE_EVENT_BYTES`); the stream yields `ClientError::EventTooLarge { limit }` once and ends. `ClientError` is `#[non_exhaustive]`, so a downstream `match` already needs its catch-all arm; the RPC client has its own typed `RpcClientError::EventTooLarge { limit }` (`RpcClientError` is `#[non_exhaustive]`, so this is additive), and the Flutter bridge's runtime error conversion maps it to its invalid-response code. Parsing is linear: events inside a chunk are parsed with a moving offset, the buffer is compacted once per chunk, and every delimiter search resumes where the last one stopped (a chunk of 256 KiB of blank lines took 256 s in a debug build before, 65 ms after).
- **TypeScript (generated).** `subscriptions: { maxEventBytes }` on the client options; the reader throws `CratestackEventTooLargeError` (a `CratestackSubscriptionError`, code `event_too_large`, with `.limit`) and cancels the `fetch` body. A `\r` that ends one network chunk is carried to the next, so a CRLF delimiter split across chunks is recognised (the reader used to miss it).
- **Dart (generated).** `CratestackSubscriptionOptions(maxEventBytes: ...)`; the stream throws `CratestackEventTooLargeException` (a `CratestackSubscriptionException`, code `event_too_large`, with `.limit`) and cancels the request. A `\r` ending one chunk is carried to the next, so a split CRLF delimiter is recognised and the buffer is no longer re-normalized per chunk. With `--preset riverpod` the generated subscription stream providers pass `retry: cratestackSubscriptionRetry`, which defers to Riverpod's own `ProviderContainer.defaultRetry` except for the oversize error: Riverpod 3 retries a failed provider (up to 10 times, with backoff) unless the error is an `Error` or `ProviderException`, and a `CratestackEventTooLargeException` is an `Exception`, so without this it would have been retried by reconnecting. It is not retried now; other errors keep Riverpod's default retry.
- **Scope.** Only the SSE readers. The WebSocket and WebTransport bindings are not changed. An event refused for size is not retried and `Auto` does not fall back on it. A server whose single frame legitimately exceeds 1 MiB must raise the cap.

**Transport parity.** The cap lives in the SSE reader, which both the REST and the RPC subscription routes use; the generated TypeScript and Dart readers are shared by both. No request surface changes. MCP is exempt (ADR 0002 D5).

### `PgPoolConfig`: a bounded Postgres pool with session settings, no sqlx at the call site (cratestack#1385)

Additive, plus one behaviour change below. `Cratestack::builder(pool)` takes a `PgPool`, and until now the only public way to build one was `ServiceConfig::state()` (fixed at 5 connections, no timeouts) or naming sqlx. `PgPoolConfig` is the builder, exported from `cratestack-pg` (`cratestack::PgPoolConfig`), `cratestack-sqlx` and, under its `postgres` feature, `cratestack-service`.

- **API.** `PgPoolConfig::from_url(&str) -> Result<Self, CratestackError>`, then `max_connections(u32)` (default 5), `acquire_timeout(Duration)`, `test_before_acquire(bool)` and `session_setting(name, value)` and `application_name(&str)`, then `connect_lazy(&self) -> Result<PgPool, _>` or `async connect(&self) -> Result<PgPool, _>` (opens one connection; see the error classes below). `verify_settings(&self, &PgPool)` is the start-up check.
- **Session settings win over the URL.** They are startup `-c` options appended after the URL's own `options=`, and the server keeps the last `-c` for a name; a test pins `options=-c statement_timeout=999999` plus `session_setting("statement_timeout", "30000")` giving 30 s. Names must match `[a-z_][a-z0-9_.]*` and values hold no control character, else `BadRequest` when the pool is built (the setters chain, so the error is reported by `connect_lazy` / `connect`). A name set twice keeps its last value. `max_connections(0)` is `BadRequest`. A URL whose `options` value ends in an odd number of backslashes is `BadRequest` (an unpaired one would escape the separator before our options; a trailing escaped `\\` is accepted). A URL `options` that sets one of the five sqlx-owned names (`-c TimeZone=…`, `-cdatestyle=…`, `--client_encoding=…`) is also `BadRequest` from `from_url`, since sqlx's own startup parameter would silently override it.
- **Five names are excluded from `session_setting`**: `DateStyle`, `client_encoding`, `TimeZone`, `extra_float_digits` and `application_name`, in any case. sqlx sends them itself as startup parameters, which the server applies after `-c` options, so a `-c` for them would silently lose; they are refused with `BadRequest` naming the setting. `application_name(&str)` sets the one that matters through sqlx's own option and is tested to apply.
- **`connect()` classifies its errors.** `BadRequest` (a configuration fault, message names the class, never the URL): SQLSTATE class `28` (invalid role) or `3D` (unknown database), `42704` (unknown setting), `22023` and any other `22xxx`/`42xxx` (bad value), `55P02` (a `postmaster`/`sighup` setting such as `shared_buffers`, which cannot be set per session), `sqlx::Error::Configuration`, and `Tls` ("TLS negotiation failed"). `Unavailable`: `Io`, `PoolTimedOut`, `PoolClosed`, `WorkerCrashed`, and SQLSTATE `57P01`/`57P02`/`57P03` and class `08` (server shutting down or connection broken; transient). `55000` is left on the generic mapping. Anything else goes through `cratestack_error_from_sqlx`.
- **`verify_settings`** reads each setting from one pooled connection and compares it with the expected value as the server renders it (inside a rolled-back transaction it runs `set_config(name, expected, true)` and compares that with `current_setting`), so `30000` and `30s` agree. A mismatch is `Unavailable` ("the server reports X for Y, expected Z"); it catches a pooler (pgbouncer in transaction mode) that drops startup options, and equally a server that ignores startup options or normalises a value differently. An unset custom setting is a mismatch even when `""` was expected; an unknown name is `BadRequest`; a setting `set_config` cannot change (`backend`/`superuser-backend`: cannot be verified after connection start; `postmaster`/`sighup`: cannot be a session setting) is `BadRequest`, never a 500.
- **URLs only.** A libpq key=value DSN (`host=... dbname=...`) is refused with a `BadRequest` that says to use a `postgres://` URL. A bad URL is `BadRequest`; no message echoes any part of the input, so a password never reaches a log.
- **No `connect_timeout`.** sqlx has no such knob; opening a connection happens inside `acquire`, so `acquire_timeout` bounds both the wait and the connect.
- **`ServiceConfig::state()`** is rebuilt on it, same defaults (5 connections, lazy) and the same `Internal("invalid database url: ...")` error, now without the underlying parser text. It also now rejects any scheme other than `postgres://`/`postgresql://` and trims surrounding whitespace in the URL.
- **Facades.** `cratestack-api`, `cratestack-sqlite` and `cratestack-client` are unaffected (`cargo tree -p cratestack-api -e normal` shows no sqlx).

### Behaviour change: connection-class sqlx errors are `Unavailable` (HTTP 503) (cratestack#1385)

`cratestack_error_from_sqlx` mapped every non-`Database`, non-`RowNotFound` error to `CratestackError::Database(String)` (HTTP 500). `PoolTimedOut`, `PoolClosed`, `WorkerCrashed` and `Io` now map to `CratestackError::Unavailable` (code `UNAVAILABLE`, HTTP **503**), so a caller can tell "could not reach the database" from a protocol or decode failure (still `Database`, 500) without matching strings. The `Unavailable` string is the public message, so it is the fixed `database unavailable`; the cause (an `Io` error can carry the host and port) is logged at `warn`. A caller that matched `Database(_)` for these cases, or alerted on 500s from the generated routes during a database outage, sees 503 now. `Tls` is deliberately not in that list: a TLS failure (`sslmode=require` against a server without TLS, a certificate-name mismatch) is a permanent configuration fault, so it keeps its previous `Database(String)` mapping (and is `BadRequest` from `PgPoolConfig::connect`). No in-tree caller matched on the old variant.

A store built on `cratestack_error_from_sqlx` that uses `StoreErrorPolicy::Allow` (`cratestack-exec/src/store_error.rs`) now serves through on pool exhaustion (`PoolTimedOut` becomes `Unavailable`). That policy is opt-in and fail-open by design, but callers can cause pool exhaustion, so security stores such as rate limiting should not use `Allow`.

**Transport parity.** No request surface changes; the status code change applies to REST and RPC alike through `CratestackError`. MCP is exempt (ADR 0002 D5).

## 0.20.1 (2026-11-15)

### `@@map` / `@map` storage names (cratestack#1375)

Additive, non-breaking: a schema without the markers is unchanged. `@@map("<table>")` on a model and `@map("<column>")` on a stored field of a model or mixin set the table and column the generated SQL uses, so a schema can sit on an existing database. Design: `docs/design/storage-name-mapping.md`.

- **Storage only.** REST paths, RPC op ids, client accessors, generated identifiers, wire field names, sort and cursor keys, op digests and contract locks are unchanged; the generated TypeScript, Dart and WireMock output is byte-identical with and without the markers. `cratestack diff` reports a changed `@@map` as internal. Hand-written SQL (a view's `@@server_sql`, `query` blocks, `up.pre.sql`) must use the mapped names.
- **Name grammar.** One double-quoted name matching `^[a-z_][a-z0-9_]*$`, at most 63 bytes, no `.`, not a PostgreSQL or SQLite reserved word (including `true`, `false`, `values`; a column also not a PostgreSQL system column such as `xmin` or `ctid`; generated SQL does not quote names, so `@@map("user")` or `@@map("order")` are refused), and a table not starting `cratestack_`, `sqlite_` or `pg_`. One marker per model or field. Refused where it would rename nothing: on a view, relation, `@computed`, `type` or `auth` field. Final table names must be unique across models and views, final column names among a model's stored fields (including the implicit `deleted_at` of `@@soft_delete`, which a field may be neither mapped to nor, as `deletedAt`, mapped away from); the generated-identifier collision check on field names (`fooBar` vs `foo_bar`) is unchanged by `@map`.
- **`migrate diff` refuses an undeclared storage rename.** Tables and columns are matched by name, so adding, changing or removing a marker would have dropped the table or column. It is now `TableStorageNameChanged` / `ColumnStorageNameChanged`, naming the `@@rename(from = "...")` / `@rename(from = "...")` to add (with it, a `RenameTable` / `RenameColumn`). To adopt an existing database, write the marker and run `cratestack migrate baseline`; the baseline snapshot records which model and field each matching table and column stores, so a later change is refused too (a snapshot that records neither refuses a new mapped model or column that appears while an unrecorded table or column disappears: `TableStorageNameUnrecorded` / `ColumnStorageNameUnrecorded`). The baseline drift report still shows a name the database and schema disagree on, not a refusal. `TableProjection` gains `model` and `field_columns` (skipped when empty, so introspected projections and baseline checksums are unchanged; older snapshots read as the derived names); new snapshots carry them, a one-time textual diff. Index and foreign-key names derive from the mapped names, so the first diff after a baseline may drop and re-add indexes.
- **Fix: audit redaction missed a mapped `@pii` / `@sensitive` column.** Redaction matched the descriptor's SQL column names against a snapshot keyed by field name through a `snake_to_camel` guess, so `@pii @map("ssn_enc")` logged the value in clear, and a mapped `@id` recorded a null primary key. They are now translated through `ModelDescriptor::rust_name_of` first.
- **Embedded (`include_embedded_schema!`) has no migrate step.** Adding or changing `@@map` on a device creates a new empty table (the old rows stay orphaned) and adding `@map` to an existing column errors; re-sync or wipe an embedded cache.
- **Tooling.** The studio browses and writes through the mapped names (its deployed-API URL stays the REST route); the LSP offers `@@map`.

**Transport parity.** No request surface changes: the markers move neither a REST route nor an RPC op id, and no client reads them. MCP is exempt (ADR 0002 D5).

## 0.20.0 (2026-11-15)

### `cratestack --require-version` refuses a mismatched binary (cratestack#1372)

Additive, non-breaking. The `cratestack` binary gains a global `--require-version <REQ>` flag and a `CRATESTACK_REQUIRE_VERSION` environment variable. Before any subcommand runs, the binary's own version is checked against `REQ`; if it does not satisfy it, the CLI prints the running version, the requirement and the executable path (with a hint that another install may be earlier on `PATH`) to stderr and exits 1. `REQ` uses Cargo's `VersionReq` syntax (`=0.20.0`, `>=0.19.6, <0.21`), except that a bare version such as `0.20.0` means exactly `=0.20.0`, not caret. An unparsable `REQ` is an error. The flag wins over the env var; an empty env var is ignored. Use it in CI and scripts to fail loudly when a stale install shadows the pinned one.

### `requireSealed` makes `createSealedLink` / `createSealedFetch` fail closed (cratestack#1371)

Additive, non-breaking. `@cratestack/cbor/cose`'s `createSealedLink` (and its REST sibling `createSealedFetch`) send a call unsealed when its route has no `OP_CONTRACTS` entry or the `cose` source returns `undefined`. The new opt-in `requireSealed: true` refuses such a call locally, before any `fetch`, rejecting with the new exported `SealRequired` (a `CoseFailure` with code `misuse`, carrying the `route`). It covers unary and `batch` calls alike. The default (`false`/absent) is today's behaviour.

### Breaking: remove the deprecated `HmacEnvelope` / `SealedEnvelope` (cratestack#1357)

**Breaking, Rust API.** `cratestack_core::HmacEnvelope` and `cratestack_core::SealedEnvelope` are gone. They were deprecated since 0.19.6 (cratestack#1018) with removal promised for the next minor release, which is this one (0.20.0). Code that still names either type no longer compiles.

**Migration.** COSE_Mac0 replaces the HS256 envelope. Build a `cratestack_cose::CoseEnvelope` in `CoseMode::Mac0` (`CoseEnvelope::server(CoseMode::Mac0, ..)` / `CoseEnvelope::client(CoseMode::Mac0, ..)`), load the same secrets through `KeyProviderMacKeys::load`, serve it with `cratestack-axum`'s `envelope_layer`, and seal client calls with `CratestackClient::with_envelope` (`cratestack-client`'s `cose` feature). See ADR 0006.

**Unchanged.** `KeyProvider`, `NonceStore`, `InMemoryNonceStore` and `StaticKeyProvider` stay, at the same paths (`cratestack_core::{..}` and `cratestack_core::envelope::{..}`); `cratestack-cose` builds on them. `cratestack-core` no longer depends on `hmac` or `subtle`.

## 0.19.8 (2026-11-15)

### Keystore callback signer for the Dart COSE client; SPKI P-256 keys (cratestack#1151)

Additive. Closes the keystore half of #1151: `package:cratestack_cbor/cose.dart` gains `ExternalSigner.esp256(publicKey:, sign:, timeout:)` (see the `cratestack_cbor` CHANGELOG), so a P-256 key in the Android Keystore, the iOS Secure Enclave or WebCrypto can sign a `COSE_Sign1` request without leaving it.

- **`cratestack-cose`.** `CoseVerifyKey::p256_spki(der)` and `CoseVerifyKey::p256_public(bytes)` (a SEC1 point, uncompressed or compressed, or a `SubjectPublicKeyInfo`). The SPKI is parsed strictly, in Rust: algorithm id-ecPublicKey, curve prime256v1, an uncompressed on-curve point, definite minimal DER, nothing after it; anything else is `Validation`. `ExternalSigner::esp256` is unchanged (SEC1 only).
- **`cratestack-client-flutter` (`cose`).** `FlutterClientEnvelope::esp256_external(public_key, sign, ..)`, with the callback a Dart function returning a `FlutterSignOutcome` value (a throw would panic the glue). A per-call slot carries the cancelled, timed out and failed kinds out of the seal, because `cratestack-cose` wraps signer errors as an opaque `Internal`; they reach Dart as `FlutterCoseErrorKind::SignerCancelled`/`SignerTimedOut`/`SignerFailed` (previously nothing produced them). DER or raw signatures, low-`s` and verify-before-send stay in `ExternalSigner`. The default build of the crate stays free of `cratestack-cose`.
- **`cratestack-cbor-wasm` (`cose`).** The callback of `ClientEnvelope.external` may resolve to `{ outcome: "cancelled" | "timedOut" | "failed", message? }` instead of bytes; the seal rejects with `signer_cancelled`, `signer_timed_out` or `signer_failed`. Backward compatible: a callback that returns bytes, throws, or resolves to anything else behaves as before. `publicKey` for `esp256` also accepts a P-256 SPKI. Asymmetry: the signer key accepts SPKI, but ESP256 server keys (here, in `cratestack-client-flutter` and in the Dart `CoseServerKey.p256Sec1`) remain SEC1 only. `@cratestack/cbor-web` and `-node` do not expose the new codes yet (follow-up); the codec-only artifact is unchanged.
- **Example server.** `cose_roundtrip_server --mode sign1` also trusts the published `p256` test key, for the Dart live ESP256 round trip.
- **CI.** The frb-glue job and the release gate also assert `FlutterSignOutcome`, `esp256External` and the wasm `ClientEnvelope.external` are present. `cbor-verify-package` runs the new Dart tests (the four ESP256 vectors, the outcome kinds, the live round trip) and the wasm outcome tests.

**Transport parity.** No REST or RPC request surface changes: this is the client's signing path, identical on both. MCP is exempt (ADR 0002 D5).

## 0.19.7 (2026-11-14)

### `@device_auth` procedure marker; `generate-dart --preset fespalier` emits a `DeviceAuthServer` (cratestack#1303)

Additive. Not breaking: the marker is an ordinary procedure attribute read through a core reader (`cratestack_core::schema::parse_device_auth_attribute`, as `@authn` is), so `Procedure` and the IR gain no field.

- **Marker.** `@device_auth(role: "...")` on a top-level `procedure` or `mutation procedure`. The roles are the method names of fespalier's `DeviceAuthServer`: `beginEnrolment`, `confirmEnrolment`, `beginRenewal`, `confirmRenewal`, `revoke`, plus the optional `sendEnrolmentCode` (asks the server to send the one-time code before leg one, for a server such as Authkestra that checks the code before it issues a challenge). `proof: "<field>"` on `confirmEnrolment` names the field of its argument that carries the one-time code; without it the proof is ignored.
- **What the parser refuses**, each at the marker, naming the procedure, role and field: an unknown role or key; two markers on a procedure; a role on two procedures; any of the five interface roles missing (they are all-or-nothing, since `DeviceAuthServer` cannot be implemented partially); a leg that is not exactly `@allow(true)` (a device has no session when it calls it), and **a `revoke` whose policy admits a caller with no session** (anyone could revoke any device by its id; the device signs this call). That is decided on the policy's meaning, not its text: `@allow(true || auth() != null)` is refused, `@allow(true)` with `@deny(auth() == null)` is accepted, as is `@allow(auth() != null)`; a `revoke` with no `@allow` is denied to everyone (deny-by-default), which is not public but means no device can be revoked, and a `proof:` field that is not `String` or `String?`; the marker on a model, field, query or view, with `@stream`, or on a subscription procedure; and any shape the generator maps: each leg takes one `type` argument and returns one `type`; `beginEnrolment` takes `ambient` (a JWK `type` of `kty`, `crv`, `x`, `y`) and optionally `userPresent` (`Jwk?`) and returns `ambient` and `userPresent` challenges (the user-present key is in all four enrolment shapes or in none); `confirmEnrolment` takes the signatures and whatever `beginEnrolment` answered (same name, same type), and answers `deviceId`, `userId`, `ambient`, `userPresent?`, optional `name` and `email`; `beginRenewal` takes exactly `deviceId` and `role`, and answers a `challenge`; `confirmRenewal` takes a `signature` and what `beginRenewal` answered, and answers an `attestation`; `revoke` takes exactly `deviceId`. Any other field is text, carried through `EnrolmentStart.fields`, `data` and `AuthUser.claims`.
- **Generated class (Dart, `--preset fespalier` only).** A schema with markers gets `lib/src/device_auth_server.dart`, exported from the library: `<Prefix>DeviceAuthServer implements DeviceAuthServer` over the generated client, built over `AuthConfig.transport` (no session on it). A `403` on `beginRenewal`, `confirmRenewal` and `confirmEnrolment` is an `AuthRejected`. Every fespalier name is imported under a prefix (`fsign`, `fauth`, `fkey`, `ftransport`), so a schema type named like one (`RoleChallenge`, `AuthUser`, `Attestation`) does not make an ambiguous import. A `fieldErrors` callback (for example `errors.fieldErrorsOf`) turns an error into a form's `FieldErrors`, so the package depends on neither `fespalier` nor `fespalier_cratestack`; a `userOf` callback builds the `AuthUser` yourself (by default `userId` is the id, `name` and `email` are those fields, the rest is `claims`). `revoke` is signed by the device through a transport that signs it with the `DeviceSigner` it is handed. `unsignedPaths(baseUri)` lists the unsigned legs' paths for `DeviceAuthBackend(unsignedPaths: ...)`. Each call runs in a `TransportZone` with no abort trigger of the caller's: a workaround for a suspected, unconfirmed `fespalier_auth` issue (a page leaving might abort a renewal shared by every waiting request), documented in the generated code. REST and RPC both.
- **Pubspec.** A generated package that uses the marker also depends on `fespalier_auth`, `fespalier_keypair` and `fespalier_sign_keypair` by git at the same `--fespalier-ref` as `fespalier_transport` (`fespalier_sign_keypair` pins its siblings at its own release tag, so one ref is the only one that resolves, and with the marker `--fespalier-ref` must be a release tag, `vMAJOR.MINOR.PATCH`: generation fails with a clear error for a branch or a commit, which only the plain `fespalier` preset still accepts), and its SDK floor is Dart 3.12 and Flutter 3.44, which `fespalier_sign_keypair` requires. `DEFAULT_FESPALIER_REF` stays `v0.21.0`: `DeviceAuthServer`, its types, `DeviceSigner.signFor` and `fespalier_transport` are byte-identical from v0.21.0 through v0.26.0. It now pins two fespalier interfaces (`fespalier_transport` and `server.dart`); a fespalier change to either bumps it and the `fespalier_*` snapshots together.
- **Other generators.** The `default` and `riverpod` presets, the TypeScript generator, the WireMock generator and the macros (`include_server_schema!`, `include_client_schema!`, `include_embedded_schema!`) ignore the marker; their output is byte-identical with and without it (tests in each crate). MCP is not affected (ADR 0002 D5).
- **Digests.** The marker is on the op-contract drop list (it changes no wire type, route, op id or decode, so no per-op digest, and so no COSE AAD, moves) and is part of the whole-schema identity (`x-cratestack-schema-sha`).
- **Tooling.** `cratestack check` reports the errors above with their line; `print-ir` shows the markers in `Procedure::attributes`; the language server completes `@device_auth` and shows the role and the `DeviceAuthServer` method on hover; the VS Code grammar needs no change.
- **CI.** `just verify-dart-fespalier` (run by `just verify-dart`, the `dart (generated packages)` job) no longer skips without `FESPALIER_TRANSPORT_PATH`: the fespalier tags are public, so it resolves them from GitHub. It now also generates, analyzes and tests `device_auth_{rest,rpc}.cstack`, so CI compiles the generated class against the pinned `DeviceAuthServer` and runs its behaviour under `FakeTransport`.

## 0.19.6 (2026-11-14)

### Fix: generated TypeScript and Dart clients read and send `Uuid` over CBOR (`cratestack#1359`)

Over CBOR the server writes a `Uuid` as a 16-byte byte string and `uuid::Uuid` refused any other form there. A TypeScript or Dart client holds a `Uuid` as a plain string, so its requests (CBOR text) were refused with `unexpected type string ... expected bytes`, and its responses mis-decoded: a `Uint8Array` under a `string` type in TypeScript, a refused body (native) or an index-keyed map (web) in Dart. Fixed by being lenient on the way in and reviving on the way out, the same shape as `Bytes` (`cratestack#783`); a client does not encode a `Uuid` to bytes, because JSON text has no byte-string primitive and a TypeScript `Uuid` is indistinguishable from any other string at encode time.

- **Server.** A `Uuid` is now accepted as a text string *or* 16 bytes under CBOR in every request position: model fields and CRUD inputs, procedure arguments, `type` fields (nullable, list, patch-wrapped), the `{ id }` frames of RPC `get`/`update`/`delete`, `<Model>Where` operands (`eq`, `ne`, `in`, `lt`, ...), `/rpc/batch` frames, and the REST and RPC transports alike. A text string of the wrong form or a byte string of the wrong length is still a `400 invalid_argument`. Responses still send 16 bytes. **The JSON wire is unchanged, error text included**: `LenientUuid` delegates to `uuid::Uuid` under a human-readable format. The Rust client (`include_client_schema!`) shares the struct emitters, so it becomes lenient on decode too. New `cratestack_core` surface: `LenientUuid`, `deserialize_uuid` and its optional/list/patch variants, and `FieldFilterInput::map_values`. **Behaviour change:** under a non-human-readable format the generated types now decode `Uuid` via `deserialize_any`, so non-self-describing serde formats (bincode, postcard) no longer decode generated types that have a `Uuid` field; the same already holds for `Bytes` since `cratestack#783`. CBOR and JSON are unaffected.
- **TypeScript.** The generated `wireShapes` registry gains `uuidKeys`, and both the default and the `--swr` runtimes (the SWR layout keeps its own copy) revive a 16-byte `Uint8Array` into the canonical lowercase hyphenated string at every position (field, optional, list, nested `type`, and a bare `Uuid` procedure return through `reviveWireScalar(.., "uuid")`). A string passes through (JSON, and servers from before this fix). A `Uint8Array` of another length, or any other value, throws a `TypeError` naming `Type.field`, because a silent wrong `Uuid` is worse than a loud failure. REST is JSON in the generated TypeScript client, so for it the revival is a no-op.
- **Dart.** Every generated `Uuid` decode, in both transports, the default and riverpod presets, and `UuidFilter.fromWire`, goes through a new runtime helper `cratestackDecodeUuid`, which accepts the canonical string or a list of 16 integers and throws a `FormatException` naming `Model.field` for anything else. The `cratestack_cbor` bridge feeds it: `decodeJson` no longer refuses a body with a CBOR byte string on native, and no longer writes it as an index-keyed object on web; both now write a JSON integer array (see the `cratestack_cbor` CHANGELOG). **Dart needs a `cratestack_cbor` release that carries this fix** to read a `Uuid` response; the generated helper also reads the string form, so it is backward compatible.

**Transport parity.** The server fix is on REST and RPC (`cbor_uuid_text_rest.rs`, `cbor_uuid_text_rpc.rs`, and Postgres-backed `uuid_end_to_end.rs`, `uuid_end_to_end_rpc.rs`). Both TypeScript layouts and both Dart presets are covered. MCP is JSON and exempt.

**Version skew.** A new TypeScript or Dart client against a server at 0.19.5 or older still has its `Uuid` requests refused, because those servers are strict: upgrade the server first, or together with the client. A new server against an old client accepts the requests but the client still mis-decodes responses: regenerate it.

**Not covered.** Items yielded by the user-level `runtime.stream()` (cbor-seq) are raw decoded values, so a `Uuid` there is still a `Uint8Array`. TypeScript and Dart subscriptions are JSON and need nothing.

### Dart call options carry per-call transport attributes (`extra`, cratestack#1207)

Additive. `CratestackCallOptions` (REST) and `CratestackRpcCallOptions` (RPC) gain `extra` (`Map<String, Object?>`, default `const <String, Object?>{}`), merged into `CratestackHttpRequest.extra` after the adapter's own entries (so `options.extra` wins on key collision, while `useRustTransport` keeps its key when not overridden). `extra` is never sent on the wire and is not persisted by `prepare` / `prepareCall` / `executePrepared`; `CratestackFespalierTransport` forwards it as `TransportRequest.attributes`.

### Fix: subscription frames carry `Uuid` and `Bytes` in their CBOR forms (`cratestack#1360`)

Over the CBOR WebSocket and WebTransport bindings, the generated feeds turned every item into a `serde_json::Value` (`serde_json::to_value` is always human-readable), so a `Uuid` went out as 36-character text instead of the 16-byte string a unary CBOR response carries (every model event's `eventId` among them), and a `Value::Bytes` inside a `Json` field went out as base64, which the Rust client read back as `Value::String`. The frame types held a `serde_json::Value` too, which has no byte-string arm, so a CBOR request `input` holding one closed the socket with 4400. Frames now carry `RpcFrameValue` (as `/rpc/batch` frames do since #1352) and the dispatcher encodes each item with the binding's own codec (`RpcFrameValue::encode_with`), so a CBOR item matches the unary CBOR response of the same value. JSON output, SSE included, is byte-identical to before on every binding, and the generated TypeScript and Dart clients (JSON frames only) need no change. A schema `Bytes` field was never lost: it is an integer array on every wire, unary CBOR included.

**Breaking, wire (CBOR sockets only).** A Rust client from before this fix fails on the first model event from a newer server over WebSocket or WebTransport (`Uuid` is bytes now, and it read text). Upgrade clients together with servers, or pin `SubscriptionTransport::Sse` meanwhile. A newer client still reads an older server: an item the CBOR rules refuse is read once more as the text form it had.

**Breaking, Rust API.** `SubscriptionDispatcher::open(request, codec)` takes the binding's codec and yields `SubscriptionStream<RpcFrameValue>`; the generated `open_query(.., codec)` takes it too (the SSE endpoints pass `cratestack::__private::SseCodec`, the JSON codec). `ServerFrame.next` and `ClientFrame.input` (and `ClientMessage::Request.input`) are `RpcFrameValue`, and `ServerFrame::next` / `ClientFrame::request` take `impl Into<RpcFrameValue>`. `cratestack_webtransport::Subscription::next` yields `RpcFrameValue`, and `WebTransportClient::subscribe` takes `impl Into<RpcFrameValue>`. Hand-written dispatchers add `<C: CratestackCodec>(.., _codec: C)` and yield `json!(..).into()`. Direct callers of `open` / `open_query` pass `cratestack::JsonCodec` to keep JSON-shaped items. A partial model event (`fields`) read as `ModelEvent<serde_json::Value>` over a socket now fails on a `Uuid` field: read it into a struct of `Option<_>` fields, or use SSE.

**Limits.** Map keys must be strings, CBOR tags other than bignums are refused, and a `Uuid` subscription *argument* must still be text (the argument becomes a JSON query string).

### Fix: react-nextjs-daisyui example `lint` runs Biome and CI runs `next build` (`cratestack#1061`)

`examples/react-nextjs-daisyui/web`'s `lint` script was `next lint`, which Next 16 removed (it failed with "Invalid project directory"). It is now `biome check .`, the linter the other JS examples use, with a nested `web/biome.json` that extends the root config and skips generated files (`public/`, `tsconfig.json`, `next-env.d.ts`, Tailwind `globals.css`); the example's sources are reformatted to match. The `js (react-nextjs-daisyui example)` CI job now also runs `lint` and the full `build` (release wasm with the pinned binaryen, the napi addon, then `next build --webpack`). Example tooling and CI only; no framework behaviour changes.

### Deprecation: `HmacEnvelope` and `SealedEnvelope` are deprecated in favour of COSE_Mac0; removal planned for the next minor release (`cratestack#1018`)

`cratestack_core::HmacEnvelope` and `SealedEnvelope` now carry `#[deprecated(since = "0.19.6")]`. The HS256 envelope MACs a JSON re-serialization of the body while the wire carries CBOR, and costs 147 B of overhead per message against 41 B for COSE_Mac0 (ADR 0006). **Migration:** build a `cratestack_cose::CoseEnvelope` in `CoseMode::Mac0` (`CoseEnvelope::server(CoseMode::Mac0, ..)` / `CoseEnvelope::client(CoseMode::Mac0, ..)`) over the same `KeyProvider` secrets (`KeyProviderMacKeys`), serve it with `cratestack-axum`'s `envelope_layer`, and seal client calls with `CratestackClient::with_envelope` (`cratestack-client`'s `cose` feature). Mac0 binds the request's audience, method, route and contract as external AAD and rejects replays through a nonce store. Affected: code that names either type now gets a `deprecated` warning (an error under `-D warnings`); behaviour is unchanged until removal in the next minor release (0.20). `KeyProvider`, `NonceStore`, `InMemoryNonceStore` and `StaticKeyProvider` are not deprecated. The `rpc-client` and `rpc-streaming-client-rust` examples no longer point readers at `HmacEnvelope`.

### Fix: generated code no longer infers over `From` impls of `CratestackError` (`cratestack#1097`)

Two generated sites relied on `CratestackError: From<_>` having a single candidate: the REST query-filter parser for `String` fields (`(Ok(value.to_owned()))?`, whose error type was left to inference) and the projection `decode_page` (`collect::<Result<Vec<_>, _>>()?`). Any crate in a build adding an `impl From<X> for CratestackError` (as `cratestack-cose` did during #1006) turned them into E0282/E0283 in every consuming crate. Both now name `CratestackError`. `tests/from_impl_ambiguity.rs` in `cratestack-pg`, `cratestack-api` and `cratestack-sqlite` define such an impl and expand a spread of fixture schemas, so a new inference site fails to compile. Affected: nobody at runtime; generated code only.

### Fix: `generate-wiremock` placeholders satisfy the field's own validators (`cratestack#1307`)

Stub values for fields carrying `@range`, `@length`, `@iso4217`, `@email`, `@uri` or `@regex` used to ignore them (`BigInt @range(min: 1)` came out as `"0"`, `@iso4217` as `"string"`, `Bytes @length(min: 1)` as `[]`), so a client that validated what it received, or a test that fed the value back into a request, failed on the mock for a reason the real server never has. Placeholders are now deterministic and chosen per validator: zero clamped into the `@range` (so the lower bound for a positive range); `"EUR"`; a `"string"` padded with `a` to the `@length` minimum (truncated to the maximum); `"user@example.com"`; `"https://example.com"`; a byte array of `@length(min)` zeros; and for `@regex` a sample built from the pattern's parsed form (literals, a printable class member, repetitions at their minimum, lengthened to meet a `@length` minimum). Every candidate is checked against the same `cratestack_core::validate_*` helpers and `regex` crate the generated server uses. REST and RPC stubs and the model CRUD create-time defaults agree. When no placeholder satisfies a field's validators together (for example `@email` with `@length(max: 4)`), generation still succeeds: the best candidate is emitted and the stub's `metadata.cratestackUnsatisfiedValidators` lists `{ "path", "validators" }` for each affected field; a validated `String` default containing quote, backslash or `{}` is served as a fixed (non-stateful) field. See `docs/design/wiremock-stubs.md` section 11.

### Fix: `/rpc/batch` frames carry `Uuid` and `Bytes` in their CBOR forms (`cratestack#1352`)

A batch frame's `input` and `output` were `serde_json::Value`, which has no byte-string arm. Over CBOR the server decoded the frames through `deserialize_any`, so a byte string (a `Uuid`, a `Bytes` field) failed with `invalid type: byte array` and the whole batch got `400`; a CBOR tag other than a bignum failed likewise. That left three failures: the Rust client's `.queue(&mut batch)` sent a `Uuid` as text, which the typed server decode refused as `invalid_argument`; an output carrying a `Uuid` could not be turned into a response frame; and a TypeScript batch containing a `Uint8Array`, which the TS client already writes as a native CBOR byte string, was refused with `400` for the whole batch. `RpcRequest.input` and `RpcResponseFrame.output` are now `cratestack_core::rpc::RpcFrameValue`, a `serde_json::Value` plus a `Bytes` arm that is lossless for CBOR byte strings (serde only, no new dependency, still builds for `wasm32`, works with custom codecs). The wire is unchanged and JSON output is byte-identical (objects keep sorted keys, numbers stay `serde_json::Number`); CBOR output is byte-identical for anything JSON can represent. TS and Dart clients need no change. `BatchableCall::queue` now builds its frame from the same bytes the awaited path sends. Limits that remain: map keys must be strings, CBOR tags other than bignums are still refused, and `f16`/`f32` widen to `f64`.

**Breaking** for Rust code that builds or reads batch frames by hand: `RpcRequest { input: serde_json::json!(..).into(), .. }`, `serde_json::Value::from(frame.output.unwrap())`, or `RpcFrameValue::encode_with(&codec, &v)` / `frame.input.decode_with::<_, T>(&codec)` replace direct `serde_json::Value` use. `RpcResponseFrame::ok` takes `impl Into<RpcFrameValue>`. `BatchResults` gained a codec type parameter, `BatchResults<C = CborCodec>`, which `BatchBuilder::send` fills in; it decodes each output the way a unary response is decoded.

### Fix: `@regex("...")` patterns are now unescaped like every other `.cstack` string literal (`cratestack#1314`)

The pattern of `@regex("...")` reached the regex engine with only its quotes stripped, so
`@regex("^\\+[0-9]{6,15}$")` compiled to `^\\+...` ("one or more backslashes") and rejected `+237670000001`
with nothing at generation time pointing at the cause. The pattern is now unescaped once, in
`cratestack_core::schema::regex_literal::parse_regex_attribute`, which the parser's compile check, the generated
server validator and Studio's write-time check all call, so they agree. Recognised escapes are `\\`, `\"`, `\'`,
`\n`, `\r`, `\t`; any other backslash sequence is a schema error that names the fix, with the field's span.
Only `@regex` changes: `@default("...")`, `@@sql("...")` and policy literals keep their existing unescaping.
Generated TypeScript/Dart clients, WireMock stubs and MCP schemas never carried the pattern, so nothing else moves.

Affected: schemas that used a single backslash, e.g. `@regex("^\d+$")`, which used to work by accident and now fail
to parse; write `@regex("^\\d+$")`. Schemas that doubled the backslash to match `+`, e.g. `@regex("^\\+[0-9]+$")`,
used to match a literal backslash and now match `+`, which is what they said. `[+]` and `[0-9]` style patterns
are unchanged.

### Fix: the generated Rust client sends `Uuid` and `Bytes` in their CBOR forms on typed RPC calls (`cratestack#1312`)

`BatchableCall::new` (behind every typed RPC method: model CRUD and unary procedures) converted the input with `serde_json::to_value` and then CBOR-encoded that value, so a `Uuid` went out as a text string and `Bytes` as an integer array. The generated server decodes the input with the request codec directly, expects the 16-byte / byte-string forms, and answered `400 invalid_argument "invalid request payload"`; `client.rpc().call(...)` worked because it encodes the caller's type directly. An awaited typed call now does the same (`RpcClient::call_encoded`), so every type whose CBOR form differs from its JSON form reaches the server intact. REST was never affected (it encodes the typed input with the codec directly). Not fixed here: `.queue(&mut batch)`. A `POST /rpc/batch` frame carries its `input` as a `serde_json::Value` (`RpcRequest`), on both client and server, so binary-only shapes still cannot ride a batch; that needs a codec-neutral payload type in the batch envelope and is a wire change, tracked separately.

### Fix: `generate-* --check` no longer reports gitignored files as drift when `--out` contains a symlinked directory (`cratestack#1235`)

In a pnpm workspace the generated TypeScript package's `node_modules/` holds symlinked dependency directories. The drift walk followed them, and `git check-ignore` aborts the whole batch (exit 128, "beyond a symbolic link") for a path past a link; that exit was read as "nothing is ignored", so every gitignored file was reported `unexpected`. The walk now never follows symlinks (a symlink is listed as one entry, undescended, so a gitignored one such as `node_modules/dep` is filtered and a stray unignored one is reported as `unexpected`), and a batch exit of 128 inside a work tree falls back to per-path checks instead of disabling the filter. Outside a git work tree behaviour is unchanged. `drift.rs` is split into a `drift/` module, dropping its file-length allowlist entry. The `tar --exclude=./node_modules` workaround is no longer needed.

### Feature: `EnvelopeMode::UnsignedRequestSealedReply` refuses an unsigned request whose reply cannot be sealed, before the handler runs (`cratestack#1313`)

`EnvelopeMode::Optional` answers an unsigned request that carries no valid `Cratestack-Nonce`, or an `Accept` that does not name `application/cose`, by running the handler and replying in plain CBOR: the side effect happens and the caller gets an unauthenticated answer. That is by design for `Optional` (D10) and is unchanged, but a deployment such as device enrollment or server identity bootstrap, where the caller has no registered key yet and the reply must never be unsigned, had no way to say so short of putting its own refusing layer in front. The new, additive mode (`EnvelopeMode` is `#[non_exhaustive]`) accepts a signed request exactly as `Optional` does, and accepts an unsigned one only when its reply can be sealed: exactly one well-formed `Cratestack-Nonce`, an `Accept` naming `application/cose` that the `ResponseSealPolicy` accepts, and an op that is not a subscription. Anything else is refused with an unsigned `406 NOT_ACCEPTABLE` before the handler runs. Replies are sealed strictly, as under `Required` (an unsealable reply becomes a sealed error), a route the resolver cannot bind fails closed like `Required`, and a `/rpc/batch` runs under the strictest mode of its frames (this mode ranks between `Optional` and `Required`). REST and RPC behave identically. Affected: servers that want "unsigned request allowed, unsigned reply never"; opt in by returning the new mode from the `EnvelopePolicy`. Nothing changes for existing `Required`, `Optional` or `Off` policies; code that `match`es on `EnvelopeMode` already needs a wildcard arm.

### Fix: replace polynomial trailing-slash regex (`/\/+$/`) in generated TypeScript runtimes (`cratestack#1236`)

Generated TypeScript runtimes (`rest-runtime.ts.j2`, `rpc-runtime.ts.j2`, `rest-compact.ts.j2`, `subscriptions.ts.j2`) and `@cratestack/cbor`'s `createSealedFetch` now trim trailing slashes with a linear-time `trimTrailingSlashes` character scan instead of `.replace(/\/+$/, "")`, eliminating the CodeQL `js/polynomial-redos` alert while preserving identical URL normalization behavior. `examples/react-vite-swr/client` and runtime snapshots are updated.

## 0.19.5 (2026-11-12)

### Fix: the riverpod Dart preset resolves again on Flutter 3.50 (`riverpod_annotation` 4.0.7, `riverpod_generator` 4.0.9, `build_runner` 2.15.2+, `dart_mappable_builder` 4.9.1)

Flutter stable 3.50.0 (Dart 3.14.0) pins `test_api` 0.7.14 and `matcher` 0.12.20 through `flutter_test`, and
`flutter pub get` stopped resolving a client generated with `--preset riverpod`: the old pins reached `riverpod`
3.3.2, which depends on `test`, and no `test` release that fits the new `test_api` accepts the `analyzer ^12`
that `riverpod_generator` 4.0.4 required. The preset's pubspec now pins `riverpod_annotation: 4.0.7` (which pulls
`riverpod` 3.4.3, the first release without a `test` dependency), `riverpod_generator: 4.0.9`, `build_runner:
">=2.15.2 <2.16.2"` and `dart_mappable_builder: 4.9.1`, all on `analyzer` 13.x (13.3.0 resolves, as for the
`default` preset). `examples/flutter-riverpod/client` is regenerated. Affected: anyone regenerating a riverpod
client; the new pins need `analyzer` 13.3, which needs `meta` ^1.18.3, so they resolve on Flutter 3.50 but not on
Flutter 3.44.x, whose `flutter_test` pins `meta` 1.18.0. A project on an older Flutter must keep its already
generated pubspec. The `default` preset is unchanged. Separately, the `dart-packages/cratestack_cbor` example app's
Gradle wrapper moves from 9.1.0 to 9.3.1 and its Android Gradle Plugin from 9.0.1 to 9.1.1, the minimums Flutter 3.50
accepts; the published plugin ships no wrapper and consumers build with their own app's Gradle, so only the example is
affected.

## 0.19.4 (2026-11-11)

### TypeScript clients can sign: `createCoseClient` in `@cratestack/cbor{,-web,-node}/cose`, sealed links for REST and RPC, a `415` falls back to named (part of #1010)

Additive. `@cratestack/cbor/cose` (and `@cratestack/cbor-web/cose`, `@cratestack/cbor-node/cose`) export
`createCoseClient`: COSE_Sign1 with an Ed25519 or P-256 key, COSE_Mac0 under a session key (HMAC), or an
**external signer**, `sign(toBeSigned: Uint8Array) => Promise<Uint8Array>`, for a non-extractable WebCrypto
key or a platform keystore (DER or raw `r || s`; ESP256 low-`s`; a signature that does not verify under the
public key is refused before anything is sent). All signing, hashing, the canonical query and the AAD (binding
version 2, payload type and accept included) are `cratestack-cose`, through WASM in the browser and the
napi addon in Node; TypeScript carries bytes. Byte-identical to Rust: the shared vectors
(`crates/cratestack-cose/tests/vectors`) are sealed to the same bytes by Rust native, wasm, napi and both
packages. `createSealedLink({ cose, contracts: OP_CONTRACTS })` seals a generated RPC client's unary and
batch calls, `createSealedFetch({ cose, contracts: OP_CONTRACTS, basePath })` a generated REST client's
(`fetch` option); `cose` may be a function picking Sign1 before a session, Mac0 after, or none (anonymous).
Replies that do not open reject with `CoseFailure` (`rejected`, no detail); an unsigned success is never
believed. A `415` to a compact request now sends the op back to named bodies from the next call
(`noteFailure` in the generated compact layer, REST and RPC, sealed or not). The COSE code is a **separate
wasm artifact** (`@cratestack/cbor-web/cose`, ~561 KB, 234 KB gzipped) so the codec bundle is unchanged;
the napi addon grows by the COSE crypto and its prebuilt target list is unchanged. Not in this change:
chunk-fed `StreamOpener` (the Rust `chain` stream opener does not exist yet, #1008) and a founder or
intermediate trust chain (`serverKeys` is the static trust root). Design: `docs/design/ts-cose-signed-mode.md`.

### Cursor (keyset) pagination for generated list routes and procedures (cratestack#1304)

Additive and non-breaking. Offset paging (`limit`/`offset`, `Page<T>`, `PageInput`) is untouched, and
`pageInfo.nextCursor` is omitted from the wire unless a cursor request set it.

- **List routes.** A `@@paged` model's `GET /<plural>` (and RPC `model.<M>.list`, via the new
  `RpcListInput.cursor`) accepts `cursor=`: empty starts at the first page, a previous
  `pageInfo.nextCursor` continues. The server sorts by the requested `sort` plus the primary key as a
  unique tiebreaker, applies the cursor as a `WHERE` keyset bound `AND`ed beside filters and the read
  policy (never `OFFSET`), fetches `limit + 1` to learn whether another page exists, and honours
  `MAX_LIST_LIMIT`. `NULL` ordering is the framework's `NULLS LAST`. Refused with 400 `invalid_argument`:
  `cursor` with `offset`, a cursor on a non-`@@paged` model, relation-path or non-comparable sort
  fields, and a malformed, oversized (> 2048 chars) or other-sort-order cursor. Cursors are opaque
  unsigned base64url tokens; they carry nothing the caller could not already send as a filter.
- **Procedures.** New built-in `.cstack` types `CursorPageInput` (argument: `limit`, `cursor`) and
  `CursorPage<T>` (return: `items`, `nextCursor`), with `cratestack::{CursorPageInput, CursorPage}`,
  `CursorPage::from_rows`, `encode_cursor`/`decode_cursor` and `MAX_CURSOR_LEN` in `cratestack-core`.
- **Both backends.** Postgres gets the generated route; `cratestack-sql` exports the dialect-agnostic
  `parse_keyset_sort`/`keyset_after` (re-exported by `cratestack-pg`, `-api` and `-sqlite`), whose bound
  is an ordinary `FilterExpr`, so the embedded rusqlite backend pages stably too (it has no generated
  HTTP surface, so no route parameter).
- **Clients.** Rust (`PageInfo::next_cursor`, `cursor` query pair), Dart (default and riverpod:
  `PageInfo.nextCursor`, `CursorPageInput`, `CursorPage<T>`, `CratestackListQuery.cursor`) and
  TypeScript (default, `--swr`, tanstack/rtk imports: the same types and `cursor` on the REST and RPC
  list queries). `cratestack-mock-wiremock` stubs `CursorPage<T>`. Example clients regenerated.
- Subscriptions reject `cursor`. Design: `docs/design/cursor-pagination.md`. MCP is exempt (ADR 0002 D5).

### Security: CBOR decode had no nesting depth limit and overflowed the stack on hostile input (#1315)

A run of `0x81` (one-element array) headers about 8000 deep, then one integer, made `CborCodec::decode`
recurse until the native stack overflowed: SIGSEGV or abort, not catchable. It took down any Rust
server or client decoding an attacker-supplied body, `@cratestack/cbor-node` (the process died) and
`@cratestack/cbor-web` (a wasm trap that poisons the module). `minicbor-serde` has no recursion bound.
Decoding now counts array, map and tag nesting with an explicit heap stack before serde runs
(`cratestack_codec_cbor::check_depth`), refuses input deeper than `DEFAULT_MAX_DECODE_DEPTH` (128; a
scalar is depth 0) with `CratestackError::Codec("... nesting too deep ...")`, and leaves the codec
usable. Configurable: `CborCodec::with_max_depth(n)` or `decode_with_max_depth(bytes, n)` in Rust;
`createCborCodec({ maxDepth })` in `@cratestack/cbor-node`, `-web` and `@cratestack/cbor` (a `RangeError`
whose message contains "nesting too deep"; the raw `decode(bytes, maxDepth?)` addon/wasm export takes
the limit as a second argument). Also applied to the Rust client's cbor-seq decoders and the outbox
request-body decoder. Dart (`cratestack_cbor`) inherits the default through the Rust/wasm codec; its
limit is not yet configurable. Input that legitimately nests deeper than 128 levels is now refused;
raise the limit explicitly if you need it.

## 0.19.3 (2026-11-09)

### `rusqlite` 0.41 bundles SQLite 3.54 (RUSTSEC-2026-0459) (dependency)

`rusqlite` 0.40.2 to 0.41.1 and `libsqlite3-sys` 0.38.2 to 0.39.1. SQLite before 3.54.0 could return
uninitialized page-cache memory when a database file is opened next to a `-wal` file whose page size differs
(CVE-2026-119375, RUSTSEC-2026-0459); the `bundled` feature that `cratestack-rusqlite`, `cratestack-sqlite`
and `cratestack-client-store-sqlite` use now builds the patched SQLite. No source changes were needed. A
downstream crate that pins its own `rusqlite` must move to 0.41 too, or Cargo resolves two `libsqlite3-sys`
versions that both declare `links = "sqlite3"`.

### Subscription `err` frames keep their RPC code in the generated Rust client (fix)

`cratestack_client_rust::rpc_error_to_client` put the lowercase RPC code (`resource_exhausted`,
`permission_denied`, `failed_precondition`, ...) into the REST-style error envelope, and reading it back as an
`RpcErrorBody` mapped every such code to `internal`, so `RpcClientError::Remote.body.code` was `internal` for
every subscription `err` frame on WebSocket, WebTransport and SSE (status and `details` were unaffected). The
code now survives the round trip. `cratestack_core::rpc::rpc_code_to_cratestack_error_code` is the new inverse
of `cratestack_error_code_to_rpc_code`. The Dart and TypeScript clients pass the code through verbatim and were
not affected. **Action:** none; code that matched on `"internal"` to detect a throttle should match
`"resource_exhausted"`.

### Subscription opens over WebSocket and WebTransport can be rate-limited (opt-in, additive)

`docs/design/subscriptions-websocket.md` §6.7 routes every subscription `Request` through
`OpExecutor::admit_rate_limit`; as built in 0.18.0 neither binding called a rate limiter, so a caller could
open subscriptions as fast as the per-socket cap let it. `WebSocketConfig::rate_limit` and
`WebTransportConfig::rate_limit` now take a `cratestack_core::subscription_wire::SubscriptionRateLimit`, and
`RateLimitLayer::for_subscriptions()` (or `SubscriptionRateLimiter::new(store, config)`) builds one with the
HTTP layer's store, token bucket, `StoreErrorPolicy` and lookup timeout. Each `Request` (one stream on
WebTransport) costs one token, charged after the per-socket cap and before the subscription's policy, in bucket
`princ:<sha256 of the session's principal key>` or, for an anonymous session, `ip:<peer>` (IPv6 /64); an
anonymous WebSocket served without `ConnectInfo` is refused `failed_precondition`, HTTP's 412 rule. A throttled
open is `{id, err: {code: "resource_exhausted", details: {"retry_after_secs": N}}}` before `Ready` (the
`details.retry_after_secs` member is new, additive and optional); the socket stays open and generated clients do
not fall back to another binding. SSE (`/rpc/subscribe/{op}`, `GET /<plural>/$subscribe`, `GET /$procs/<name>`)
was already charged by `RateLimitLayer` when it wraps the generated router; tests now pin that. Subscription ops
still cannot be `@no_rate_limit`. A WebSocket router merged under `.layer(RateLimitLayer)` also pays one token
for its upgrade request, and a browser upgrade without `ConnectInfo` gets that layer's existing 412.

Not breaking: without `.rate_limit(..)` nothing changes. **Action:** if you rely on `RateLimitLayer` for abuse
protection and serve WebSocket or WebTransport subscriptions, pass `layer.for_subscriptions()` to their
configs; until you do, those opens remain unlimited.

### Dart: `cratestack_builder` no longer excludes the lockstep `cratestack_annotations`

`cratestack_builder` constrained `cratestack_annotations` to `'>=0.8.10 <0.10.0'`, so on the 0.19.x line pub
resolved the stale 0.9.x annotations instead of the matching release. The ceiling is now `<0.20.0`. Root
cause: `just bump` only rewrote the `version:` line of each pubspec, so the hand-written ceiling went stale
after cratestack#838 and nothing noticed. `just bump` now sets it to the next minor after the new version
(the same rule generated clients use, `release_line.rs`) and fails if the rewrite does not land, and a
`cratestack-client-dart` test pins it to the workspace release line. The floor (`0.8.10`) is an API
requirement and is unchanged.

### CI: quality pipeline honours the workflow's `SCAN_TYPE`

`.ci/quality/run.sh` assigned `SCAN_TYPE="${1:-pr}"`, discarding the `SCAN_TYPE` environment variable that
`.github/workflows/quality.yml` sets (`pr` on pull requests, `full` otherwise). Push, schedule and manual
runs therefore did a `pr` scan, and gitleaks scanned `origin/main..HEAD` (empty on main) instead of the full
history. Resolution is now: explicit argument, else `SCAN_TYPE`, else `pr`. Also corrects the stale script
comment claiming the repo has no IaC files (it has one Dockerfile) and the manual-dispatch row of
`docs/quality-pipeline.md`. Heads-up: the first push/scheduled run now scans full history and may surface
findings the empty range hid.

### WireMock procedure stubs honour `@status(<code>)`

`cratestack-mock-wiremock` hardcoded `200` in every procedure stub, so a procedure declaring
`@status(202)` (#511) was stubbed with a status the real server never returns. The generated mapping's
`response.status` is now the procedure's declared `@status` and `200` when absent (RPC procedures, where
`@status` is rejected at parse time, stay `200`). Regenerate committed stubs if you have any procedure
with `@status`. Docs: `docs/design/wiremock-stubs.md` and the crate README updated.

### Documentation sweep: design docs, ADRs, tooling, contributing and READMEs brought up to 0.19.x (docs only)

No behaviour change and nothing breaking. About eighty files: the design docs and ADRs under `docs/`
(layering, RPC transport, subscriptions, route suppression, `no-database-mode`, `migrate baseline`,
wiremock stubs and others) plus `docs/adr/layers.toml`, the tooling and publishing guides, the
contributing and quality-pipeline docs, the root `AGENTS.md`/`README.md`/`ROADMAP.md`/`RELEASE.md`/
`CONTRIBUTING.md`, and the crate, example and package READMEs now describe the 0.19.x surface.
`CLAUDE.md` dates the facade split to 0.4.2 and lists `cratestack-mcp`, `-cose`, `-exec`, `-auth`,
`-auth-conformance`, `-service`, `-outbox`, `-sync` and `-mock-wiremock`. Stale doc comments fixed:
`OpKind::Subscription` (WebSocket shipped in 0.18.0), the `ReadSource` module doc (the read builders
already take `&'static dyn ReadSource`), and the `--tanstack` help text (`--refine` also composes with
every transport).

## 0.19.2 (2026-11-09)

### Documentation and metadata corrections: CLI list, version pins, facade claims (docs only)

No behaviour change and nothing breaking. `CLAUDE.md` now lists the real top-level CLI subcommands
(`init|run|eject` are `studio` subcommands) and all four declared changelogs. The crate READMEs'
dependency snippets and the root README pin the current `0.19` instead of `0.4`-`0.17`. The root
README and `ROADMAP.md` no longer say routers lack per-request codec negotiation or that
`application/cbor-seq` is unimplemented. `cratestack-lsp`'s README documents references, highlights
and rename. `cratestack-client`'s description no longer claims `tower`/`hyper`/`tower-http` are absent
(only `axum` is; they arrive through `reqwest`). Doc comments fixed: `cratestack-rusqlite`'s
`create_table_sql` declares `BLOB` columns, the `server_basic` example curls `/articles`, and the
nonexistent `cratestack migrate verify` is no longer cited.

## 0.19.1 (2026-11-08)

### `examples/shared-types-import`: two services `import` one shared `.cstack` (#910)

The only committed multi-file example, `react-vite-swr`, splits one schema with `part`; nothing
showed `import`, the half that exists for reuse. `examples/shared-types-import` has two embedded
services, `billing` and `shipping`, each with its own root schema and its own SQLite database.
Both import `shared/common.cstack` (the `Money` type and the `OrderRecord` mixin), which itself
imports `shared/currency.cstack` (the `Currency` enum). Billing reaches `Currency` only through
that transitive import. Shipping also imports it directly, so its graph is a diamond and the file
loads once. The tests run in plain `cargo test` with no database server. They show that both
services generate the same `Currency` variants and a wire-compatible `Money`, that each service
stores the imported enum and the mixin's fields in its own table, that each `SCHEMA_FILES` lists
the shared files in that schema's load order, and that a `model` in a shared file is refused. No
framework code changed.

### LSP refuses rename in a file another schema imports (#910)

A shared file that holds only `type` / `enum` / `mixin` and has no directive of its own used to be
renamed in place when opened alone, silently breaking every schema that imports it. The server now
records the client's workspace roots at `initialize` and refuses `prepareRename` / `rename` when
any `.cstack` file there (open buffers included) imports the document or lists it as a `part`,
with the usual "rename is not available yet in a schema split across files". With no workspace
roots, or an importer outside them, behaviour is unchanged. `cratestack-parser` gains the public
`directive_targets(source)` and `DirectiveKind`, a lenient scan of a source's `part` / `part of` /
`import` paths.

## 0.19.0 (2026-11-08)

### Multi-file schemas: `part` / `part of` to split one schema, `import` to share types (#910)

A schema can now span several files. Splitting changes nothing it compiles to: the generated
code, `SCHEMA_SHA256` and the `migrate diff` snapshot are identical to the single file the parts
replace, and a golden test holds that against a hand-written concatenation
(`docs/design/multi-file-schemas.md`, ADR 0023 in `cratestack-docs/internals/`).

- **`part "<path>"`** in the root lists a file holding more of the same schema. **`part of
  "<path>"`** in that file names its root. Both halves must agree. Parts share the root's
  namespace, so a model in one part can relate to a model in another and `@use` a mixin from a
  third. `datasource`, `auth`, `transport` and `mcp` belong in the root only.
- **`import "<path>"`** brings in another file's `type`, `enum` and `mixin` declarations: flat,
  transitive, and loaded once however many files import it (keyed by canonical path, so `..`
  spellings and symlinks dedupe). An imported file may declare nothing else, so an import never
  creates a table, a route or a procedure in the importer, and a file that declares `part of`
  cannot be imported, because a part is locked to its root. Import cycles are refused with the
  whole cycle.
- Paths are relative to the file that contains the directive, use `/`, and end in `.cstack`. The
  macro argument is still relative to `CARGO_MANIFEST_DIR`. A directive resolves against the
  directory of the holder's canonical path, so a symlinked file resolves its own `part`s and
  `import`s from where it really is, whichever spelling loaded it first.
- Files load in a fixed order: the root, its parts in listed order, then each file's imports.
- Every error that involves two files names both, in the message and as a second labelled
  location (`SchemaError::related()`).

The three `include_*_schema!` macros load the whole graph. A schema spanning more than one file
also gets `SCHEMA_FILES: &[(&str, &str)]`, one `include_str!` per file, so editing any file, or
listing a new part, rebuilds the crate. CI proves it with real builds (`just
verify-multi-file-rebuild`). `SCHEMA_SOURCE` is still the root file's text. A single-file schema's
generated output is byte-identical.

`cratestack_parser::parse_schema_file` loads the graph, and so does every `cratestack` command
that takes `--schema`. The single-source entry points (`parse_schema`, `parse_schema_named`,
`parse_schema_diagnostics`, `parse_schema_unvalidated`) refuse a directive, because they have no
file to resolve its path against. This is additive: no existing public signature changed, and a
schema without a directive behaves as before. New API in `cratestack-parser`: `load_schema`,
`load_schema_diagnostics`, `LoadOptions`, `LoadedSchema`, `LoadDiagnostics`, `SchemaFile`,
`FileRole`, `SchemaSources`, `FsSources`, `OverlaySources`, `canonical_schema_path`,
`FileDirectives`, `PathDirective`, `RelatedSpan`, `SchemaError::related()` and
`reserved_multi_file_keywords`; and in `cratestack-core`, `schema::without_source_positions`.
Source spans in a multi-file `Schema` are offsets into one address space spanning all files, not
into any single file.

`examples/react-vite-swr` is split across `schema/` (#924). Its two committed generated clients
did not change.

### `cratestack check --list-files`, `check` on a part, `print-ir --no-spans` (#914)

`cratestack check --schema <root> --list-files` prints the files the schema is made of, with
their role (`root`, `part`, `import`, `import part`). In JSON it adds a `files` array.
`check` given a part checks the whole schema through its root and says so. The other commands
take the root and refuse a part, naming the part as given and its
root resolved from there, so the advice works from where you ran the command. `--format json`
diagnostics gain a `related` array when an error names a second location. Without these flags and for single-file schemas, output is unchanged.
`cratestack print-ir --no-spans` prints the IR with every source position zeroed, the form in
which a split schema and its single-file equivalent are identical. Studio's workspace loader
also reads the whole graph.

### LSP: multi-file schemas (#921)

`cratestack-lsp` analyzes the whole schema a file belongs to, using open buffers before disk.
Diagnostics land on the file they come from, with related locations. A part opened on its own
is checked through its root. Editing any file refreshes the whole schema. Go-to-definition and
completion cross files. Rename is refused in a schema split across files until cross-file rename
lands (also in a file that carries a `part`, `part of` or `import` line). References and
highlights stay within the current file. Closing a file reverts it to its disk text, and a file
that an edit drops from its root is analysed on its own (a part still naming the root shows the
"does not list it" error). The VS Code grammar highlights
`part`, `part of` and `import`.

## 0.18.1 (2026-11-07)

### Durable compact idempotent calls

Compact-capable keyed calls retain their initial encoding while a client instance
lives. The pin table is bounded (1024 keys in Rust, 512 in TypeScript and Dart) and
evicts its oldest key when full, so a prompt retry stays pinned and new keys keep
negotiating compact. In Rust, the key must be supplied in per-call headers for
pinning; an authorizer-only key on a call with a body is refused before send.
Keys injected later by custom HTTP defaults or middleware are outside that guarantee.
Duplicate `Idempotency-Key` or `If-Match` entries are refused before compact
planning, including on ordinary compact streaming calls. For retries across client recreation, the
Rust, TypeScript and Dart runtimes expose prepared unary mutation snapshots;
store the snapshot before sending and restore it with the same service and
contract. See [prepared calls](docs/design/prepared-idempotent-calls.md).


## 0.18.0 (2026-11-06)

### Compact wire keys: integer field keys negotiated per op contract

**What was missing.** Every CBOR and JSON body repeated its field names. Single procedure calls
are a few hundred bytes, so gzip cannot help them, and field names were a third to almost half
of each body.

**What changed** (`docs/design/compact-wire-keys.md`).

- **Opt-in, per client.** A client that turns compact keys on asks for
  `application/vnd.cratestack.compact+cbor` (`+json`, `+cbor-seq` for streams) and sends
  `Cratestack-Contract` with its op's contract digest prefix. Clients that leave it off send
  and receive exactly what they did before.
- **Server.** The generated router answers compact when it knows that digest: the schema's
  current contracts, plus every older one a `contracts =` lock accepts. Each digest is served
  with its own key numbering, so a newer server still answers an older client compactly. A
  compact request with an unknown selector is a `415`. `/rpc/batch`, error bodies and
  framework wrappers stay named.
- **Numbering.** Keys come from the op contract (fields in contract order, procedure arguments
  in declaration order). They need no schema syntax and no new ledger.
- **One implementation, in Rust.** `cratestack_core::compact` derives the key tables, and
  `cratestack-codec-cbor`/`-json` transcode the bodies. `@cratestack/cbor` and
  `cratestack_cbor` expose `createCompactKeys(tables)` over the same code.
- **Clients.**
  - Rust: `CratestackClient::with_compact_keys` / `with_compact_key_bytes`, and a generated
    `Client::with_compact_keys`.
  - TypeScript: `compactKeys: true` on the RPC and REST runtimes. It feature-detects
    `createCompactKeys`, so it stays named until that package version is installed.
  - Dart: a `compact: CratestackCompactHooks` adapter parameter, wired to
    `createCompactKeys`.
  - Every generated client emits its `KEY_TABLES` artifact.
- **Adaptive requests.** A client sends an op's request body compact only after that op answered
  compact once, so a server without the mode is never sent a body it cannot read.
- **Signed transport (COSE).** A sealed body carries compact keys under the compact payload type,
  bound in the AAD like any other (`Cratestack-Payload-Type` / `Cratestack-Payload-Accept`), with
  no binding-version change.
  - Server: list the compact types in the envelope layer's `payload_media_types`, for requests and
    responses together. A route's declared payload types name the plain shape, so a route permits a
    compact type exactly when it permits its plain one. `/rpc/batch` stays CBOR.
    `is_sealable_payload_type` refuses any `+cbor-seq` type, so a signed stream is never compact.
  - Rust client: `with_envelope` plus `with_compact_keys` is adaptive, as unsealed. It asks for the
    compact types first, seals its request compact once the op answered compact, and goes back to
    named after an unsigned `415` (that one call fails and is not retried).
  - `@cratestack/cbor` (web) and `cratestack_cbor` sealers: the call binding takes an optional
    `payloadType` and `payloadAccept`, `openResponse` takes the response's `Cratestack-Payload-Type`
    and reports `payloadType`, and `selectorHeaders(binding)` returns the two headers to send. The
    default is CBOR and byte-identical to before. **Breaking for Rust callers** that build
    `cratestack_cose::CallBinding` with a struct literal: it gains `payload_type` and
    `payload_accept` (set both to `None` for the old behaviour).
- **Payload-size gate.** The gate gains compact columns. The transfer request goes from 130 to
  67 bytes on CBOR and from 193 to 136 on JSON.

### Breaking: native CBOR is the only codec of generated TypeScript and Dart clients

**What was there.** `cratestack generate-typescript` and `cratestack generate-dart` both took
`--no-native-cbor`. On TypeScript it swapped the RPC runtime's `@cratestack/cbor` codec for the
pure-TypeScript `jsonRpcCodec`. On Dart it swapped `cratestack_cbor` for pure-Dart `package:cbor`.

**What changed.** Both flags are removed, and passing either is an unknown-argument error.

- **TypeScript.**
  - Every RPC-transport package depends on `@cratestack/cbor`.
  - The runtime resolves its codec as the native-default mode always did. `codec: jsonRpcCodec`
    still puts JSON on the wire, for a server or a test double that speaks JSON.
  - Removed from `cratestack-client-typescript`: `DEFAULT_NATIVE_CBOR` and
    `TypeScriptGeneratorConfig::native_cbor`.
  - Removed from the generated JSON-mode runtime: the public `codec` property.
  - REST-transport output is unchanged.
- **Dart.**
  - Every generated package depends on `cratestack_cbor`.
  - Removed from `cratestack-client-dart`: `DEFAULT_NATIVE_CBOR` and
    `DartGeneratorConfig::native_cbor`.
- **Custom templates.** Templates still see `native_cbor`, always `true`, so a `--template-dir`
  template that tests it keeps rendering.

**What this drops.**

- **TypeScript on `win32-arm64`:** `@cratestack/cbor-node` has no binding there, and the runtime
  imports `@cratestack/cbor` at the top level, so a generated RPC client does not load.
- **Dart on Linux arm64:** `cratestack_cbor` has no library there.
- **Plain Dart programs:** `cratestack_cbor` is a Flutter FFI plugin, so generated Dart clients now
  need the Flutter SDK. CLIs and servers on the standalone Dart SDK are out.

**Why.** One codec, implemented once in Rust, is what every generated client runs. That is the
ground the compact-wire-keys proposal (`docs/design/compact-wire-keys.md`) builds on.

### A payload-size gate

`cratestack-api`'s `tests/payload_sizes.rs` encodes three representative bodies through the real
`CborCodec` and `JsonCodec`, raw and gzipped, and compares the sizes with the committed
`tests/payload_sizes.baseline`:

- a product create;
- a money transfer;
- a 500-row list.

A change that grows or shrinks a body fails the plain workspace test run until it is
re-baselined with `CRATESTACK_UPDATE_PAYLOAD_SIZES=1`.

### A model feed tells a subscriber when a row leaves its filter — breaking for hand-written event code

**What was missing.** A row updated out of a subscriber's filter, or out of its read policy, produced
no event for that subscriber, so its copy of the row went stale until it refetched.

**What changed** (`docs/design/subscriptions-websocket.md` §5.3; decision O3 is reversed).

- An update that moves a row out of a feed's filter or read policy now sends that subscriber an
  `Updated` event with `matches: false`. Its `data` is the row as the subscriber last saw it (the
  pre-image), never the new values, so nothing it may not read is sent. A subscriber the row never
  matched hears nothing, and an update that stays in the filter is the event it always was.
- `ModelEvent` gains `matches`, `true` unless the event is an exit. It is sent only when `false`, so
  ordinary events are unchanged on the wire, and a payload without it reads as `true`. The generated
  Rust, TypeScript (`matches?: boolean`) and Dart (`matches`) clients expose it, on every binding
  (SSE, WebSocket, WebTransport, REST `$subscribe`). An older client now also receives the exit
  `Updated` event, carrying the pre-image: one that upserts on every `Updated` would re-insert a row
  that left its filter.
- Updates of an `@@subscribe` model that emits `updated` read the row first: one extra round trip per
  update (already done for `@@audit`, and shared with it). The read takes the lock the `UPDATE` will:
  `FOR NO KEY UPDATE`, or `FOR UPDATE` when the update sets the primary key or a `@unique`/`@@unique`
  column. So an ordinary update does not make inserts into referencing tables wait; a key update still
  does, as do the upserts' conflict probes (`FOR UPDATE`, unchanged).
- The pre-image is stored in a new `payload_before` column of `cratestack_event_outbox`. A table an
  earlier version created gets the column in its own short transaction (100 ms lock timeout, one
  attempt at a time, retried at most once a minute) at the start of an update or upsert of an
  `@@subscribe` model that opens its own transaction. Until then, and for an app that only writes inside
  its own transactions (`run_in_tx`), updates send no exit event; nothing fails, and the outbox drain
  and the large-event read work on the old table. Add the column in a migration to be sure.
- Single updates, batch updates and the update branch of single and batch upserts carry the
  pre-image. `update_many` and Studio's routed update do not, so they send no exit event.
- **Breaking, for code that builds or consumes these types by hand.** `ModelEvent` and
  `CratestackEventEnvelope` gain public fields (`matches`, `before`), so struct literals need them.
  `cratestack_axum::rpc::model_events` now yields `FeedEvent<T>`, and `model_feed` takes a route
  function returning `Option<event>` instead of a read predicate. Raw `CratestackEventBus` handlers now
  receive `before` on `Updated` envelopes of an `@@subscribe` model: they see the pre-image.
- Packages without a subscription op are byte-identical.

### Topics work in `db = None` schemas

**What was missing.** A `topic` in an `include_server_schema!(.., db = None)` schema was a compile
error, because `cratestack-api` had no backplane. A procedures-only service could stream a subscription
procedure's own source but not publish to its subscribers from another handler.

**What changed** (`docs/design/subscriptions-websocket.md` §9).

- `InProcessBackplane` moved from `cratestack-sqlx` to `cratestack-core`, with the `LocalHub` fan-out it
  shares with `PgNotifyBackplane`. `cratestack_sqlx::backplane::InProcessBackplane` and
  `cratestack::InProcessBackplane` on `cratestack-pg` still resolve. `cratestack-api` now exports it too.
- `Topic`'s backplane half (`new`, `publish`, `subscribe`, `channel`) is `cratestack_core::TopicHandle`,
  exported as `cratestack::Topic` by `cratestack-api` (and by `cratestack-pg` without its `postgres`
  feature). There, `cratestack::Topic` now names the handle, not the schema-AST `Topic` the glob
  re-export used to give. `cratestack-pg`'s `Topic<T>` wraps the handle, derefs to it, and adds
  `publish_in_tx`; its methods are unchanged.
- A `db = None` schema with a `topic` gets `db.topics().<topic>(key)` and
  `Cratestack::builder().with_backplane(..)`. The default is one `InProcessBackplane` shared by every
  `build()` of that schema in the process, so handles built in different places (a router, a worker)
  reach the same subscribers. It is single replica: pass your own `SubscriptionBackplane` to reach
  other replicas.
- A `db = None` schema with a `topic` has a `Cratestack` that is `Clone` but no longer `Copy`, since it
  holds the backplane. Schemas without a topic are unchanged.
- `cratestack-core` now depends on `tokio` (`sync` only) and `futures-util`. It still builds for
  `wasm32-unknown-unknown`, and `cratestack-api` still has no sqlx in its graph.

### `topics()` on the `@isolation` handle

**What was missing.** `IsolatedCratestack` had no `topics()`. An `@isolation` procedure could not
publish to a topic from inside its transaction, and a publish through another handle was delivered
even when the attempt rolled back or was retried. Separately, two identical `publish_in_tx` messages
in one transaction were delivered once, because Postgres folds identical notifications.

**What changed** (`docs/design/subscriptions-websocket.md` §3.4, S4 status).

- `IsolatedCratestack::topics()` returns the schema's `Topics`, bound to the procedure's attempt. A
  topic's `publish` is delivered only if the attempt commits, never for an attempt that errors or is
  retried after a serialization failure.
- With `PgNotifyBackplane` it notifies inside the transaction. With a backplane a transaction cannot
  notify (`InProcessBackplane`) the message is queued and sent after the commit, like the attempt's
  audit events. Both are discarded with a rolled-back attempt or savepoint.
- Inside `tx_db.transaction(..)`, call `publish_in_tx(tx, &msg)` on the topic, on either backplane.
  A `transaction(..)` that rolls back drops its messages even when the attempt commits.
- Fixed with it: a `tx_db.transaction(..)` that rolled back inside a committing `@isolation`
  attempt still dispatched the audit events it had queued (`dispatch_audit_sink` with a
  `run_in_tx` outcome) to the `AuditSink`. It now drops them,
  as a rolled-back joined call already did.
- Topics from a plain `Cratestack` are unchanged, including the handle given to `@authorize`
  probes and `@computed` resolvers.
- Every topic and model-event `NOTIFY` carries a per-message nonce, so identical messages from one
  transaction are each delivered. Older readers ignore it.

### The Dart client subscribes over WebSocket and WebTransport

**What was missing.** The generated Dart client spoke SSE only.

**What changed** (`docs/design/subscriptions-websocket.md` §8, S6 Dart).

- A package generated from a schema with a subscription op gains a WebSocket binding (native and web,
  `web_socket_channel`) and a WebTransport binding (Flutter web, the browser's own `WebTransport`
  through `package:web`). It also gains `CratestackSubscriptionOptions`, passed to the client as
  `subscriptions:` or, in the riverpod preset, through `<prefix>SubscriptionOptionsProvider`.
- `auto` (the default) tries WebTransport (with `webTransportUrl`), then the WebSocket, then SSE. It
  moves on only when a binding cannot be opened. A refusal is thrown, as before.
- A socket cannot carry the credentials your HTTP transport adds, so set `credentials` (the headers
  `Init` sends). Until you do, `auto` stays on SSE. A pinned `webSocket` or `webTransport` uses
  whatever is given. Self-signed development certificates are pinned with
  `serverCertificateHashes`.
- The client's `subscribe` now takes a `CratestackSubscriptionTarget`. The generated model and
  procedure methods are unchanged.
- The SSE reader no longer misses an event whose `\r\n` is split across two chunks.
- Packages without a subscription op are byte-identical.
### The Rust client subscribes over WebTransport

**What was missing.** The generated Rust client spoke WebSocket and SSE only. A native client could not
use the WebTransport listener at all.

**What changed** (`docs/design/subscriptions-websocket.md` §6a, §8).

- `cratestack-webtransport` has a `client` feature. `WebTransportClient::connect(url, trust, headers)`
  opens and authenticates a session; `subscribe(op, input)` opens one stream per subscription, and
  dropping it cancels. `ServerTrust` is the platform's roots, or pinned SHA-256 hashes for a
  `DevCertificate`.
- `cratestack-client-rust` has a `webtransport` feature (`client-webtransport` on `cratestack-pg` and
  `cratestack-api`; the existing `webtransport` feature on `cratestack-client` now turns it on).
  - `ClientConfig::with_webtransport(url, trust)` names the listener.
  - `SubscriptionTransport::WebTransport` pins the binding.
  - `Auto` now tries WebTransport first, then the WebSocket, then SSE. A session not open within 3 s
    counts as unreachable, and that is remembered for 10 minutes.
- Native targets only. It pulls QUIC and never `axum`, so `cratestack-client` stays axum-free.
- Without the feature nothing changes: `Auto` starts at the WebSocket, as before.

### `examples/realtime-chat`: every binding, and the fallback proven in a browser

**What was missing.** No example put the subscription pieces together. Nothing proved that
`"auto"` falls back when UDP is blocked.

**What changed** (`docs/design/subscriptions-websocket.md` §11, S6).

- `examples/realtime-chat` has:
  - messages as a model feed;
  - typing indicators on a topic behind a subscription procedure, published by a unary
    `sendTyping`;
  - SSE, WebSocket and WebTransport, the last on a `DevCertificate` made at startup, whose hash is
    printed for the page to pin.
- `just test-realtime-chat`, run in CI's WebTransport job, runs:
  - the generated Rust client over the WebSocket and SSE, plus `Auto` falling back to SSE behind
    a proxy that drops upgrades;
  - the generated TypeScript client in Chromium. With UDP open it uses WebTransport (no WebSocket,
    no SSE). With the WebTransport URL on a dead UDP port it falls back to the WebSocket. SSE works
    when chosen.

### The generated Dart client subscribes over SSE

**What was missing.** A Flutter or Dart client had no subscription call.

**What changed** (`docs/design/subscriptions-websocket.md` §8).

- **`client.notes.subscribe(input: ..., onReady: ...)`** returns a
  `Stream<CratestackModelEvent<Note>>`, and **`client.procedures.roomMessages(args)`** a
  `Stream<ChatMessage>`, on REST and RPC packages of a schema with a subscription op.
  - Nothing is emitted before `Ready`. A refusal or a terminal error is a
    `CratestackSubscriptionException` (`code`, `message`, `details`, `status`).
  - Cancelling the listen cancels the request.
- It is SSE through the same `CratestackHttpTransport` every call uses (Dio, fespalier, the Rust
  transport, your own). It needs the generated HTTP adapter.
- **`--preset riverpod`** (and fespalier) carries the same methods, plus a `@riverpod` stream
  provider each: `noteEventsProvider(input: ...)` per `@@subscribe` model and
  `roomMessagesProvider(args)` per subscription procedure. A provider is one subscription per
  distinct input (`CratestackSubscribeInput` compares by its query string), cancelled once nothing
  watches it.
- Schemas without a subscription op generate exactly as before.

### The generated TypeScript client subscribes, over WebTransport, a WebSocket or SSE

**What was missing.** A browser or Node client could reach a subscription only by speaking SSE or
frames by hand. Nothing used WebTransport from the client side.

**What changed** (`docs/design/subscriptions-websocket.md` §8).

- **`client.notes.subscribe(input, { signal, onReady })`** and
  **`client.procedures.roomMessages(args, options)`** return an `AsyncIterable`.
  - Its first `next()` resolves after `Ready`.
  - Items are revived like any response (`Decimal`, `BigInt`, bytes).
  - A refusal or a terminal error is thrown as a `CratestackSubscriptionError`.
  - Breaking out of the loop, or aborting `signal`, cancels the subscription.
- **`subscriptions: { transport, webTransport: { url, serverCertificateHashes } }`** on the client
  options. `"auto"` (the default) tries three bindings in order:
  1. WebTransport, when `webTransport.url` names the server's listener and the platform has it.
     A session that is not `Ready` within 3 s counts as failed, and the failure is remembered for
     10 minutes.
  2. A shared, multiplexed WebSocket.
  3. SSE over `fetch`.

  A refusal is never a reason to fall back. Sessions are shared only between subscriptions with
  the same credentials.
- Both REST and RPC packages get this, but only for schemas with a subscription op; every other
  schema generates exactly as before. Under `--swr`, `useSubscription(key, open)` wraps any of them
  in `swr/subscription`. Under `--tanstack`, `useSubscriptionQuery(key, open)` makes one TanStack
  Query data (the latest item; cancelled with the query's last observer), and
  `subscriptionQueryOptions` gives the same options to `useQueries` or a `QueryObserver`.
- The WebTransport binding is proven in headless Chromium against the real server
  (`just test-ts-webtransport-browser`, in CI's WebTransport job).

### The generated Rust client subscribes: `subscribe()` and subscription procedures

**What was missing.** A Rust client could reach a subscription only by speaking SSE or frames by
hand.

**What changed** (`docs/design/subscriptions-websocket.md` §8).

- **`client.notes().subscribe(&input)`** on an `@@subscribe` model's client, and
  **`client.procedures().room_messages(&args)`** for a subscription procedure, on both REST and
  RPC clients (`include_server_schema!` and `include_client_schema!`).
  - Each resolves once the server says `Ready` to a `ClientSubscription<Item>` (a channel of
    `Result<Item, ClientError>`).
  - A refusal is the call's `Err`, never an item. Dropping the subscription cancels it.
- **The binding is configuration**:
  `ClientConfig::with_subscription_transport(SubscriptionTransport::{Auto, WebSocket, Sse})`.
  - `Auto` (the default) uses a WebSocket with the client's `ws` feature (`client-ws` on
    `cratestack-pg`/`cratestack-api`, native targets).
  - It falls back to SSE only when no socket can be opened, never on a refusal.
  - SSE is a `GET` with the input as the query string, signed like any other call.
- `RpcClientError` now implements `From<ClientError>`.

### Subscriptions over WebSocket: `extension websocket { }`

**What was missing.** A client on a network that blocks UDP could not use the WebTransport
binding. Its only other option was SSE: one connection per subscription, JSON only, and no way to
refresh credentials on a live stream.

**What changed** (`docs/design/subscriptions-websocket.md` §6).

- **The new `cratestack-websocket` crate** serves a schema's subscriptions over one WebSocket,
  using the same frames as WebTransport.
  - `Init`, then `Request`s multiplexed by id, each answered with `Ready`, items, and one `end` or
    `err`.
  - `{id, cancel: {}}` ends a subscription.
  - Binary messages carry CBOR (`cratestack.rpc.v1+cbor`) and text messages carry JSON (`+json`).
- **`extension websocket { }` with the facade's `websocket` feature** (`cratestack-pg`,
  `cratestack-api`) adds `SubscriptionDispatch::websocket(config, auth)`, a router with
  `/rpc/ws` (`/$ws` on REST) to merge into yours.
- **Authentication** uses the router's `AuthProvider`, over the upgrade headers or, for a
  browser, over `Init`'s.
  - A refusal sends `{id: 0, err}` and then closes with 4401, 4403, 4400 or 4500.
  - A further `Init` refreshes the credentials; it must name the same principal.
  - The socket closes with 4401 when the credential expires.
  - Origins are same-origin by default.
- **Limits** (`WebSocketLimits`):
  - 64 subscriptions per socket and 8 sockets per principal;
  - the body limit per message;
  - a 1024-frame outbound queue;
  - a ping every 15 s.
- The frames, admission, `OriginPolicy` and the session registry now live in
  `cratestack_core::subscription_wire`. `cratestack-webtransport` re-exports them unchanged.

### Subscription procedures and topics

**What was missing.** The only subscription was a model feed. Live data that is not a row change,
such as chat messages, progress or presence, had no op, no policy and no way to reach other
replicas.

**What changed** (`docs/design/subscriptions-websocket.md` §3.2–3.4, §7.1).

- **`subscription procedure roomMessages(args: RoomArgs): ChatMessage`**, with `@allow`/`@deny`,
  `@authn`, `@authorize` and `@api_version`.
  - Its `ProcedureRegistry` method resolves to a `cratestack::SubscriptionStream<Output>` once setup
    succeeds. An `Err` refuses before `Ready`.
  - It is served as `procedure.roomMessages` on `/rpc/subscribe` and over WebTransport, and as
    `GET /$procs/roomMessages` on REST. Arguments are JSON-valued query parameters
    (`?args={"roomId":"r1"}`) or the JSON body of `POST /rpc/subscribe/{op_id}`.
  - It works under `db = None` too.
- **`topic RoomMessage(roomId: String): ChatMessage`** generates `db.topics().room_message(&id)`,
  a typed `cratestack::Topic` on the subscription backplane.
  - `publish` delivers to every replica.
  - `publish_in_tx` delivers only if the transaction commits. It needs the default
    `PgNotifyBackplane`.
  - `subscribe().await` is what a handler usually returns.
- **The dispatcher holds the registry** when the schema has subscription procedures:
  `db.subscriptions(registry)`. Without them it stays `db.subscriptions()`.
- **`POST /rpc/subscribe/{op_id}`** takes a subscription's input as a JSON body, model feeds
  included.
- Topics need a backplane. `db = Postgres` has one; `db = None` gained one afterwards (see "Topics work in
  `db = None` schemas" above).

### Subscriptions take a filter, a projection and operations, and REST serves them

**What was missing.** A model feed delivered every readable event of its model; a client wanting
one owner's notes, only creates, or two fields filtered on its side. `@@subscribe` required
`transport rpc`, so a REST schema had no feed at all.

**What changed** (`docs/design/subscriptions-websocket.md` §3.1, §5.3, §7.2).

- **A feed takes `list`'s filter syntax**, plus `operations` and `fields`: for example
  `?body__contains=keep&operations=created&fields=id,body`. On SSE it is the query string. Over
  WebTransport it is the request's input, `{"filters": [{"key": "id", "value": "2"}], "fields": [...],
  "operations": [...]}`, or `where`/`or`. The filter narrows what the read policy allows and never
  widens it.
- **Refused at open with `invalid_argument`**: `limit`, `offset`, `sort`, `include` and the other
  paging keys, relation and full-text filters, a filter over a `@server_only` column, an unknown
  operation or field.
- **REST serves `GET /<plural>/$subscribe`**, and `@@subscribe` no longer requires `transport rpc`.
- A row updated out of a filter produces no event. Refetch on reconnect, as the delivery contract
  already asks.

### Subscriptions refuse a caller who can read nothing, end when the credential expires, and keep SSE alive

**What was missing.** A caller whose read policy no row could pass, such as an anonymous caller on
an `auth() != null` model, got `Ready` and an empty feed that never delivered. A refusal from the
SSE endpoint reached an `EventSource` client as `406`, because its `Accept: text/event-stream`
names no RPC codec. A subscription outlived the credential that opened it. A quiet SSE stream was
dropped by idle-timeout proxies.

**What changed** (`docs/design/subscriptions-websocket.md` §5.1, §6.3, §7.1).

- **Refused at open** when no row could pass the read policy: `unauthenticated` for an anonymous
  caller, else `permission_denied`. This applies on every binding (SSE, WebTransport). A
  row-dependent `@deny`, such as `archived`, never refuses at open.
- **The SSE endpoint's errors are JSON with the error's own status** (401, 403, 500 and so on,
  plus `WWW-Authenticate` for a refusal), whatever the RPC codec.
- **A subscription ends with `unauthenticated` / `"credential expired"`** when its context's `exp`
  claim passes. Resubscribe with a fresh credential.
- **SSE sends a `: keepalive` comment** after 15 s without an item.

### Subscriptions reach every replica: the subscription backplane

**What was missing.** A model event reached only the subscribers of the replica that committed
the write. The write path drained the outbox into that process's own event bus, and nothing told
the other replicas. Behind a load balancer, a subscriber on replica B never saw a write handled by
replica A, and nothing reported it.

**What changed** (`docs/design/subscriptions-websocket.md` §4, slice S2).

- **`cratestack_core::SubscriptionBackplane`** carries published messages to every replica. There
  are two implementations, re-exported by `cratestack-pg`:
  - **`PgNotifyBackplane` is the default.** It uses Postgres `LISTEN`/`NOTIFY`, with one listener
    connection per process, opened by the first subscription.
  - **`InProcessBackplane`** serves a single replica.

  Swap with `Cratestack::builder(pool).with_backplane(Arc::new(..))`. Use the in-process one behind
  a pooler that cannot hold `LISTEN`, such as PgBouncer in transaction mode.
- **Model events of `@@subscribe` models are notified by the writing transaction.** The
  notification is sent by the same statement as the outbox insert, so it is delivered only on
  commit, to every replica, in commit order. `@@emit`-only models send none.
- **Every subscription binding reads the backplane**, through the generated dispatcher, so SSE and
  WebTransport subscribers on any replica see writes committed on any other. If the listener's
  connection drops, events may have been lost: every subscription on that replica ends with
  `unavailable` / `"subscription interrupted"`, and the client resubscribes. Lag still ends a
  subscription with `"subscription lagged"`.
- **SSE sends `event: ready`** (`{"id": 1, "ready": {}}`) before any item. The subscription is live
  from that point; items now start at id 2. A client that expected the first event to be a
  `message` must skip it.
- **The outbox drain claims rows with `FOR UPDATE SKIP LOCKED`**, so two replicas draining at once
  never both run an `on_<model>_<op>` handler for the same row.
- `ModelDescriptor` gains `subscribed` (`with_subscribed()`, `event_target()`).

## 0.17.2 (2026-10-31)

### A refusal before the body no longer burns the `Idempotency-Key` (#1261)

**What was wrong.** The idempotency layer recorded a 401 or 403 like any other error and replayed it
to the next call under the same `Idempotency-Key`. The documented answer to a 401 is to renew the
credential, or step up (`@authn`, ADR 0022; RFC 9470 §3), and send **the same request again under the
same key**, which is what the generated clients' `retry_after_step_up` / `retryAfterStepUp` do. That
retry got the stored 401 back, so a keyed write could never complete after a refusal.

**What changed.** A refusal the generated dispatch produces before any procedure body runs is no
longer recorded: the layer releases the reservation, as it already did for an `@isolation`
procedure's own exhausted retries (GHSA-r67q-4qqq-g9gm), and the same key then runs the call once.
That covers the `AuthProvider::authenticate` refusal (procedures and model routes, REST and RPC),
the `@allow`/`@deny` check, the `@authn` requirement and an `@authorize` model check, on REST, RPC
unary and MCP tools (`/rpc/batch` already refuses the header). A refusal a procedure body returns is
still recorded and replayed, because the body may have written first.

- `AuthRefusal::is_dispatch_owned()` is new. The mark is set only by the `#[doc(hidden)]`
  `CratestackError::__generated_claim_auth_refusal`, which generated code calls, and
  `CratestackError::is_idempotency_replayable` is `false` for a claimed refusal. A claimed
  `Unauthorized`/`Forbidden` becomes an `AuthRefused` with the same code, status and message, so
  responses are unchanged byte for byte.
- Each procedure module gains a `#[doc(hidden)]` `__generated_dispatch_with_db`, which the generated
  REST, RPC and MCP dispatch now call: `invoke_with_db` with the claim of its own authorization
  refusal on. The public `invoke_with_db` is unchanged and never claims; both disown a refusal that
  comes out of the body.
- Design: `docs/design/procedure-isolation.md` §6, "Dispatch-owned refusals".

## 0.17.1 (2026-10-31)

### Step-up end to end: `examples/step-up-procedures`, and a step-up screen in the Flutter and React examples (#1245)

**What was missing.** #1244 lets a procedure state how fresh and how strong the caller's
authentication must be (`@authn`), refuses with RFC 9470's step-up signal, and types the refusal as
`StepUpRequired` in every generated client. No example ran the whole path, from the schema through a
real provider and the generated clients to a UI, so nothing showed that the pieces fit.

**What changed.**

- **New example `examples/step-up-procedures`** (a workspace member, no database, no Authkestra).
  `payInvoice` declares `@authn(maxAge: 300, amr: ["hwk"])` and `balance` declares nothing. The
  server is the generated REST and RPC routers behind `SignedRequestAuthProvider`, CrateStack's
  in-house provider, which copies the id token's `auth_time` and `amr` (plus `pop`) onto the
  principal. The generated Rust clients sign every request with a device key and carry the id token.
  A password session from twenty minutes ago reads the balance, meets `StepUpRequired` on the
  payment, re-proves, and pays through `retry_after_step_up`: on REST, an RPC unary call and an RPC
  batch, where only the payment's frame is refused. Its tests (`cargo test -p
  step-up-procedures-example`) also cover the wire shape, a declined re-proof (no retry) and a
  re-proof that still falls short (one retry, then the second refusal is returned).
- **`examples/react-vite-swr`'s schema gains `clearDoneTasks`**, under `@authn(maxAge: 300, amr:
  ["hwk"])`. The example's `HeaderAuthProvider` (now `src/auth.rs`) also fills `auth_time` and `amr`,
  from two stand-in headers, `x-auth-time` and `x-auth-amr`, like the `x-auth-id` it already
  trusted. `tests/step_up.rs` checks the step-up 401 with no database, and the successful call
  against Postgres. Both committed clients are regenerated (`just regen-examples`).
- **`examples/flutter-riverpod`**: a "Clear done tasks" button through the generated
  `ClearDoneTasksController`, wrapped in `retryAfterStepUp`. The refusal opens a step-up screen
  driven by `StepUpRequired`; confirming retries once. A declined step-up, or any other refusal,
  shows a banner keyed on the refusal code (`error` member, else `code`). Widget tests:
  `app/test/step_up_test.dart`.
- **`examples/react-vite-swr/web`**: the same flow on the generated `useClearDoneTasksMutation`,
  with a step-up dialog and a refusal banner. `web/test/step-up.test.ts` (`pnpm --filter
  react-vite-swr-web test`, tsx and `node:test`, no new dependency) runs the generated
  `clearDoneTasks` and `retryAfterStepUp` against a fake server; CI's `js (react-vite-swr example)`
  job now runs it.

The two app examples send the session's facts as headers, which a real provider must never trust;
their READMEs say so and point at `step-up-procedures`, where the facts come from a verified token.

### Every generated client types a step-up refusal as `StepUpRequired`, and retries once after a re-proof (#1244)

**What was missing.** #1244 lets an operation require a fresher or stronger authentication than the
caller presented, and refuses it with an `AuthRefusal` (ADR 0022): 401 on REST, code
`unauthenticated` on RPC, the extra member `error: "insufficient_user_authentication"` (RFC 9470)
and a `details` naming the requirements (`max_age`, `acr_values`, `amr`) and which of them the
caller failed (`unmet`). #1243 made those members readable, but raw: a caller had to compare the
`error` member by hand, walk an untyped `details`, and write its own "re-prove, then send again
once" loop, in each language.

**What changed.** Each client reads a step-up refusal the same way, on both transports (REST, RPC
unary and RPC batch frames): a refusal is a step-up only when its status is 401 (REST) or its code
`unauthenticated` (RPC) **and** its `error` member is `insufficient_user_authentication`. Reading
never throws: a missing or mistyped field reads as absent or empty.

- **Rust** (`cratestack-client-rust`): `StepUpRequired { max_age: Option<u64>, acr_values,
  amr, unmet: Vec<String> }`; `ClientError::step_up()`, `RpcClientError::step_up()` and
  `RpcRemoteError::step_up()` (a batch frame's error); the `StepUpError` trait over the three;
  `retry_after_step_up(call, reprove)`, which runs `call`, and on a step-up runs `reprove` and,
  when it answers `true`, runs `call` once more and returns that result, a second refusal
  included. `call` may return anything `.await` takes, so a generated RPC method's call fits.
  Also `INSUFFICIENT_USER_AUTHENTICATION`.
- **Dart** (every preset: default, riverpod, fespalier): a `StepUpRequired` class (`maxAge`,
  `acrValues`, `amr`, `unmet`), a `stepUp` getter on `CratestackRestException` and
  `CratestackRpcException` (`null` when the error is not a step-up), and
  `retryAfterStepUp(call, reprove)` with the same rule (`reprove` returns `Future<bool>`; `false`
  rethrows the first refusal). The riverpod providers already rethrow and store the exception
  itself in `AsyncError`, and the fespalier transport's refusals reach the same exception
  classes, so `stepUp` reads the same there.
- **TypeScript**: a `StepUpRequired` interface, a `stepUp` field on `CratestackHttpError` and
  `CratestackRpcError`, `stepUpOf(error)` (in the RPC runtime it also reads a batch frame's
  `error` body), and `retryAfterStepUp(call, reprove)`. The `--rtk` REST error gains an optional
  `stepUp`; `--swr` hooks surface the same error instances.

The committed example clients (`examples/flutter-riverpod/client`, `examples/react-vite-swr/client`)
are regenerated. This is the client side only: the server side that declares the requirement and
emits the refusal is a separate #1244 PR, and nothing here changes what a server sends.

**Migrating.** Nothing to change. The new names (`StepUpRequired`, `retryAfterStepUp`,
`stepUpOf`, `cratestackInsufficientUserAuthentication`, `INSUFFICIENT_USER_AUTHENTICATION`) are
new exports of the generated runtimes and of `cratestack-client-rust`; a hand-written declaration
of the same name in a file that imports the whole runtime would now clash.

### Subscriptions open through one generated dispatcher; `extension webtransport` serves them over WebTransport

**What was missing.** The SSE endpoint carried its own copy of the subscription logic: event-bus
registration and the per-event read policy were generated inline in the axum handler. The
WebTransport binding (`cratestack-webtransport`) was driven through
`cratestack_core::SubscriptionDispatcher`, but nothing generated one, so an application had to
implement it by hand to serve its model feeds over WebTransport.

**What changed** (`docs/design/subscriptions-websocket.md` §11 S5a).

- **The generated `subscriptions` module.** A `db = Postgres` server schema with a `@@subscribe`
  model gets `SubscriptionDispatch`, which implements `SubscriptionDispatcher`.
  `Cratestack::subscriptions()` returns one. Its `open` takes the op id
  (`model.<Model>.subscribe`) and the authenticated context, and owns the policy: it refuses a read
  policy that cannot be decided on an event, and filters every event through the subscriber's read
  policy. A model feed takes no input yet: anything but `null` or `{}` is refused with
  `invalid_argument`.
- **The SSE endpoint is an adapter over it, on the same wire.** `GET /rpc/subscribe/{op_id}`
  checks `Accept`, authenticates, opens through the dispatcher and encodes the stream. Items and the
  overflow frame (`unavailable` / `"subscription lagged"`) are unchanged. A read policy that cannot
  be decided for one event now ends the stream with that error instead of `"subscription lagged"`.
- **`extension webtransport { }`**, gated by a same-named Cargo feature on `cratestack-pg`, like
  `pgvector`. The feature pulls in `cratestack-webtransport` (re-exported as
  `cratestack::webtransport`), and the extension adds `db.subscriptions().webtransport(config,
  auth)`, which binds the WebTransport server to the generated dispatcher. It is a compile error to
  declare the extension without the feature, in a schema with no subscription op, or under
  `include_embedded_schema!`. `cratestack-client` gains a `webtransport` feature as a
  schema-compatibility switch, so a client can still be generated from such a schema; the generated
  subscription clients are a later slice.
- `cratestack_core::ExtensionKind` gains `Webtransport`: a `match` on it needs the new arm.

### WebTransport subscription binding: `cratestack-webtransport` (#1238)

**What is new.** A new crate serves subscriptions over an HTTP/3 WebTransport session. Inside the
session, a control stream carries `Init`/re-authentication and **each subscription gets its own
QUIC stream**: one `Request` in, then `Ready`, items and a terminal `end`/`err` out. Streams don't
hold each other up, a client cancels by stopping a stream, and a session survives the client
changing networks. Design: `docs/design/subscriptions-websocket.md` §6a (slice S5b).

- **Server:** `WebTransportServer::bind(WebTransportConfig, auth_provider, dispatcher)`, then
  `serve()` or `serve_with_shutdown(signal)`. It is a second listener (UDP, QUIC) beside the axum
  router, using the same `AuthProvider`.
- **Codec:** CBOR or JSON, negotiated as the `cratestack.rpc.v1+cbor` / `+json` WebTransport
  subprotocol, with a `?codec=` fallback.
- **Admission:**
  - `Init` must arrive within 10 s; browsers present credentials in it.
  - A later `Init` re-authenticates and must name the same principal.
  - A refused session first gets `{id: 0, err: RpcErrorBody}` on the control stream, carrying an
    `AuthRefusal`'s `details` and extra members (ADR 0021 §1), then closes: 4401 for a 401, 4403
    for a 403 or a changed principal, 4400 for a malformed `Init`, and 4500 when the provider could
    not decide (a 5xx such as a key server outage, which is not a verdict on the credentials).
  - `Origin` allowlist, defaulting to same-origin. 0-RTT is refused.
- **Limits** (`WebTransportLimits`): subscriptions per session (`resource_exhausted` past it),
  sessions per principal (close 4429), frame size, keepalive and idle timeout.
- **`dev-cert` feature:** `DevCertificate::generate`, a short-lived self-signed certificate plus
  the SHA-256 hash browsers take as `serverCertificateHashes`, for local development.
- **Opening a subscription** goes through the new transport-neutral
  `cratestack_core::SubscriptionDispatcher` (with `SubscriptionOpen` and `SubscriptionStream`).
  The schema macro will implement it for every binding in a later slice. The binding is
  deliberately **not wired into generated code yet**, so for now an application implements the
  dispatcher itself.

The QUIC/WebTransport implementation is `web-transport-quinn`. An interop spike against Chromium
chose it over `wtransport`, which did not negotiate the subprotocol, did not map stream reset
codes, and lost session close codes (design §6a.5).

**Also in this change.**

- `CborSeqChunkDecoder` moved from `cratestack-client-rust` to `cratestack-codec-cbor`, so the
  server-side binding shares it. `cratestack_client_rust::CborSeqChunkDecoder` re-exports it, and
  every existing path still compiles.
- `Cargo.lock` moves `quinn-proto` 0.11.17 → 0.11.19 (with `quinn` 0.11.12, `quinn-udp`
  0.5.16), past RUSTSEC-2026-0338, -0340 and -0343. `main`'s lockfile already carried 0.11.17,
  through `reqwest`.
- New `just test-webtransport-browser` and CI job `webtransport-browser`: headless Chromium, end
  to end, against the binding.

### Security: `@@subscribe` events pass the subscriber's read policy

**What was wrong.** `GET /rpc/subscribe/{op_id}` authenticated the caller and then sent it every
event of the model. Row-level `@@allow`/`@@deny` read rules were not applied, so any caller the
`AuthProvider` admitted, including an anonymous one, received every created, updated and
deleted record of a `@@subscribe` model, and `list`/`get` policies did not limit that.

**What changed.**

- Each event is checked against the subscriber's read policy, the model's `detail` and `read`
  rules that `get` applies, before it is sent. An event the subscriber may not read is
  dropped. The check runs in-process against the event's record, with the create path's
  evaluator; a relation predicate still probes the database.
- A policy that reads a column the event does not carry (a `@server_only` field) cannot be
  decided, so the subscription is refused when it opens: 500, with the columns named in the
  server log.
- A policy that cannot be decided for one event, for example when a relation probe fails, ends
  the stream with `Error{unavailable}`, the same terminal event as overflow. The client
  reconnects.
- No schema change is needed. An anonymous subscriber to a model whose read policy requires
  `auth()` now gets a stream that stays open and empty.

Runtime additions: `cratestack_sqlx::{record_readable, missing_policy_columns}` and
`cratestack_axum::rpc::readable_events`, reached by generated code through
`cratestack::__private`.
### The principal contract: reserved claims, a builder, typed readers, `hasRole` over `roles` (#1243)

**What was missing.** Nothing named the claims the framework itself reads. Each reader of "who"
had its own lookup: the audit actor (`principal_actor_id()`) took only a string `id`, MCP's
admission key restated that lookup to accept an integer, and a sync resolver read whatever its
author chose. `hasRole` read only a single `role`, so a provider whose caller has several roles
could not express them. A provider had to know the `actor` / `session` / `tenant` facet layout to
build a context. ADR 0021 §2 (cratestack-docs `internals/auth-seam-adr.md`) fixes the contract.

**What changed.**

- **Reserved claim names with fixed types** (`cratestack::RESERVED_CLAIMS`, `ClaimType`):
  `sub` (string), `roles` (list of strings), `role` (legacy string), `tenant.id` (string),
  `auth_time` (integer seconds), `amr` (list of strings), `acr` (string), `cnf` (map, RFC 7800
  members; `cnf.jkt` a string), `key_role` (`ambient` or `user_present`), `exp` (integer
  seconds). `id` is **not** reserved. Every other name stays free-form.
- **`CratestackContext::builder(sub)`** returns a `CratestackContextBuilder` with `.roles(..)`,
  `.tenant(..)`, `.auth_time(..)`, `.amr(..)`, `.acr(..)`, `.cnf_jkt(..)`, `.cnf(member, value)`,
  `.key_role(KeyRole::..)`, `.expires_at(..)`, `.claim(name, value)` and `.build()`. It fills
  `auth` and `principal` exactly as `from_principal` does for the same claims, so `auth().<path>`
  and every existing reader see the result. It sets no system flag and no verified signer.
- **Typed readers** on `CratestackContext`, each `None` for an absent **or mistyped** claim:
  `subject()`, `roles()`, `auth_time()`, `amr()`, `acr()`, `cnf(member)`, `cnf_jkt()`,
  `key_role()`, `expires_at()`.
- **One "who".** `subject()` reads `sub` (a string), then `actor.id`, then `id`, an integer
  rendered as its decimal digits. The audit actor, MCP's idempotency and rate-limit namespace, and
  the new sync default (`SyncPrincipal::from_subject`, `cratestack_sync::server::subject_resolver`)
  all read it.
- **`hasRole(r)`** is true when `roles` contains `r`, or `role` equals `r`, or `actor.role` equals
  `r`, on every path: procedure policies, read policies lowered to SQL, and the create-time check.
- **The semantic checker** refuses an `auth` block that declares a reserved name with another type
  (`roles String`, `auth_time String`, `cnf String`, or a `tenant` type whose `id` is not a
  string). String-like types (`String`, `Cuid`, `Uuid`, a string enum) count as strings, and a
  `type` or `Json` as a map.
- **`cratestack-auth`.** `principal_to_cratestack_context` also emits `sub` (the user id, or
  `svc:<key id>` for a service caller), `roles` (the verified `role`, or the service caller's
  default role) and, for a user, `cnf` (`kid`, the bound key's id, and `jkt`, its RFC 7638
  thumbprint when the id token carried `cnf.jwk`). Nothing it emitted before is removed. The new
  `principal_to_contract_context` emits only the contract names plus the product claims a
  deployment selects. `SignedRequestAuthProvider::principal_mapper(PrincipalMapper::..)` picks one
  (`product()`, the default; `contract([..])`; or `custom(..)`). New `jwk_thumbprint` and
  `UserPrincipal::bound_key_jkt`.

**Behaviour changes.**

- The audit actor's id now follows `subject()`: an integer `id` is recorded as its digits (it was
  recorded as no actor), a `sub` wins over `actor.id` and `id`, and a context made with
  `CratestackContext::authenticated([("actor", {id})..])` now records the `actor.id`.
- A who-candidate of another kind (a boolean `actor.id`) is skipped and the next one read, where
  the first present candidate used to answer `None`.
- `hasRole` reads `role` and `actor.role` independently: a context whose `role` is `user` and
  whose `actor.role` is `merchant` now passes `hasRole("merchant")`. It used to stop at `role`.
- MCP's namespace for a context with `sub` hashes `sub`, so a provider that adds `sub` next to a
  different `id` moves its callers to a new idempotency and rate-limit namespace once.
- The product mapping's contexts gain the top-level claims `sub`, `roles` and `cnf`.

**Migrating.**

- `principal_actor_id()` returns `Option<Cow<'_, str>>` (it was `Option<&str>`): `.as_deref()` gives
  the old shape; `.map(str::to_owned)` becomes `.map(Cow::into_owned)`. Prefer `subject()`.
- A schema whose `auth` block declares a reserved name with another type now fails to check. Declare
  the contract's type (`roles String[]`, `auth_time Int`) or rename the field.
- `UserPrincipal` gains `bound_key_jkt`: a struct literal adds `bound_key_jkt: None`.

Not in this change: the `auth_time` / `amr` policy operators and `cratestack-auth`'s `auth_time` /
`amr` claims (#1244), `CoseAuthProvider` on the builder (a later story of #1243).

### An `AuthProvider` refusal can shape its response: extra members and `WWW-Authenticate` (#1208)

**What was missing.** A provider could only refuse with `CratestackError::Unauthorized` or
`Forbidden`, so every refusal reached the client as the same `UNAUTHORIZED` /
`unauthenticated` code with a message. A client that must tell "renew your credential and retry
once" from "your key is gone, sign out" could not. Device-signed sessions classify refusals by an
`error` member, and OAuth resource servers by `WWW-Authenticate`. Such a provider had to verify
and refuse in a tower layer in front of the generated router.

**What changed.**

- **`AuthRefusal`** (`cratestack::AuthRefusal`), turned into the new
  `CratestackError::AuthRefused` by `refusal.into_error()`. There is deliberately no
  `From<AuthRefusal> for CratestackError`: a second `From` impl on `CratestackError` would make
  every `?` whose error type was inferred through `From<T> for T` ambiguous (E0283), in generated
  code and in an app's code alike.
  - `AuthRefusal::unauthenticated(message)` is a 401 and `AuthRefusal::forbidden(message)` a 403.
    The codes stay `UNAUTHORIZED` / `FORBIDDEN`, and on RPC `unauthenticated` /
    `permission_denied`, so existing clients read a refusal as before.
  - `.with_member(name, value)` adds a top-level envelope member next to `code` and `message`.
    The names `code`, `message` and `details` are ignored (`RESERVED_ENVELOPE_MEMBERS`).
  - `.with_details(value)` sets `details`.
  - `.with_challenge(value)` adds a `WWW-Authenticate` header. A value that is not printable
    ASCII is ignored.
- **The envelopes carry the members.** `CratestackErrorResponse` and `RpcErrorBody` gain a public
  `extra` map. It is written after `code`, `message` and `details`, and it collects the unknown
  members of an envelope read from the wire.
- **Same on both transports.** REST, RPC unary and RPC batch send the same status, members and
  challenges. A batch refusal still answers the whole batch, since the envelope is authenticated
  once. The RPC binding's re-encoding of a handler's error keeps the `WWW-Authenticate` header.
  The SSE and middleware error paths attach it too.
- **No byte changes elsewhere.** Both envelopes' serde is now written by hand: always a
  known-length map, never `#[serde(flatten)]`. An envelope without extra members encodes byte
  for byte as before, in JSON and in CBOR (`cratestack-codec-cbor/tests/error_envelope_bytes.rs`).

**Migrating.** Code that builds `CratestackErrorResponse { .. }` or `RpcErrorBody { .. }` with a
struct literal must add `extra: Default::default()` (both now implement `Default`, so
`..Default::default()` works too). In `cratestack-client-rust`, `ClientError::Remote`'s `error`
is now `Option<Box<CratestackErrorResponse>>`: field access through it is unchanged, but code that
builds the variant wraps the envelope in `Box::new`, and a pattern that names the envelope's fields
inside `Some(..)` matches on `Some(boxed)` and then reads `boxed.code`. Inline, the larger envelope
made every `Result<_, ClientError>` trip `clippy::result_large_err`. Code that matches on
`CratestackError` already has a wildcard arm (the enum is `#[non_exhaustive]`). Providers that
return `Unauthorized` / `Forbidden` are unchanged.

Not in this change: `cratestack-sync` and `cratestack-mcp` (the next entry), and the principal
contract (the rest of #1243).

### MCP and sync render an `AuthRefusal`; MCP's credential check is pluggable (#1243)

**What was missing.** Two surfaces outside REST and RPC ignored #1208's refusals. MCP's
Streamable HTTP guard required `Authorization: Bearer` before the provider ran, so a provider
that authenticates another way (a device signature, a COSE envelope, mTLS) could never
authenticate an MCP call, and a refusal reached the client as the guard's fixed 401 or 403. The
sync endpoints turned every provider error into `401 unauthenticated` with the error's `Display`
text, which for an `Internal` or `Database` error is the operator's detail.

**What changed.**

- **`CredentialPresence`** (`cratestack::mcp::CredentialPresence`), set with
  `StreamableHttpServer::with_credential_presence`, decides before the body is read whether a
  request carries a credential at all:
  - `CredentialPresence::bearer()` is the default and today's rule, unchanged.
  - `CredentialPresence::provider_decides()` sends every request to the provider.
  - `CredentialPresence::when(|parts| ...)` takes a predicate over the request head.
  - `.with_credential_headers([...])` names the headers that carry the credential. They are
    removed before `rmcp` sees the request, as `Authorization` always is, and their values are cut
    out of a provider's logged detail. A token is still never passed on to a tool.

  A request the rule finds without a credential still gets the RFC 9728
  `Bearer resource_metadata="..."` challenge. Two `Authorization` headers are still 400 under any
  rule. The challenge's `error` (`invalid_token`, `insufficient_scope`) now appears only when the
  request carried a bearer token, which under the default rule is always.
- **MCP renders an `AuthRefusal`** with its status, REST's full envelope (its message,
  `details` and members), and its challenges as further `WWW-Authenticate` headers after the
  guard's own. A plain provider error reads as before.
- **Sync renders a provider error as REST does.** An `AuthRefusal` keeps its status, its
  `details` and members (top-level in the sync error body, as on REST) and its challenges. A
  plain error now sends its public message, never the operator detail. A `Forbidden` is the new
  `403 forbidden` code, not a 401. A provider that could not decide (a 5xx) is
  `500 internal error`, not a 401 that would send the client to sign in again. The sync client
  treats `forbidden` like `unauthenticated` (`Recovery::Halt`).

**Migrating.** `SyncErrorBody` gains `details`, `extra` and `challenges` (not on the wire; sent as
headers), so a struct literal needs the new fields or `..SyncErrorBody::new(code, message)`. `SyncErrorCode` gains
`Forbidden`, so an exhaustive `match` needs an arm for it.

### Compose `AuthProvider`s with a first-success chain; a provider can say whether a request carries its credential (#1243)

**What was missing.** An application that accepts more than one kind of credential (a bearer token
from an OAuth server and a device signature, say) had to write a wrapper provider by hand, as
`CoseAuthProvider` does, and each wrapper chose its own rules for a refused credential. MCP's
`CredentialPresence` could not ask the provider itself whether a request carries a credential.

**What changed.**

- `AuthProvider` gains a defaulted method, `credential(&RequestContext) -> Credential`, read from
  the request head (the body may be empty when it is asked). `Credential` is `Unknown` (the
  default: the provider is always called, exactly as before), `Absent`, `Present { redact }` or
  `Malformed(reason)`. `Credential::bearer(headers)` reads an `Authorization: Bearer` token the way
  MCP does, and `Credential::header(headers, name)` a credential carried in one header. Existing
  providers need no change.
- `first_success(a).or(b).or(c)` composes providers into one, statically (no `dyn`). Each member,
  in order: skipped without being called when its credential is `Absent`; its authenticated
  context is the answer; its error is the answer, so **a credential one member refuses is never
  rescued by another**; an anonymous answer goes on to the next member. No member authenticating
  is anonymous (the first anonymous context a member returned, so its extensions are kept), and
  policy decides. The chain's own `credential` is present if any member's is.
- MCP Streamable HTTP: `CredentialPresence::ask_provider()` lets the provider's `credential`
  decide before the body is read. `Absent` gets the 401 challenge with `resource_metadata`,
  `Malformed` a 400 `invalid_request`, `Present` reaches the provider with its `redact` value cut
  out of logged detail, and `Unknown` reaches the provider as under `provider_decides()`. The
  default stays `CredentialPresence::bearer()`, so a deployment that does not opt in keeps a
  spec-conformant MCP resource server (ADR 0002).

ADR 0021 (cratestack-docs `internals/auth-seam-adr.md`) proposed `Credential::bearer` as the
trait's default. The default is `Unknown` instead: with a bearer default, a provider that reads a
cookie or a signature and does not override the method would be silently skipped by every chain.

### The canonical request a provider sees is a stated rule, pinned by tests; sync passes its declared route (#1243)

`RequestContext`'s documentation now states what a provider is handed (ADR 0021 §3): the
operation's declared method, its declared route relative to the router's root (a mount prefix
never appears), the raw query only where the operation reads one, and the exact body bytes,
before decoding. Tests pin it on the generated REST and RPC routers (unary and batch) nested under
a prefix, and on the sync endpoints.

**Changed:** the sync endpoints handed the provider the request URI's path. Under axum's `nest`
that already lacked the prefix, but it was whatever the client sent; it is now the declared route
(`/sync/register`, `/sync/push`, `/sync/pull`, `/sync/poke`).

### Every generated client types a refusal's members, `details` and challenges, on REST and RPC (#1243)

**What was missing.** #1208 let an `AuthProvider` refusal add top-level envelope members, a
`details` and `WWW-Authenticate` challenges, but the generated clients did not all surface them.
The Dart RPC `RpcErrorBody.fromWire` dropped every member but `code`, `message` and `details`; the
Dart REST `CratestackRestException` kept them only inside its raw `body`; neither Dart exception
nor the TypeScript `CratestackRpcError` kept the response headers, so no challenge was reachable;
and the Rust client read the members but dropped the `WWW-Authenticate` header on both transports.

**What changed.** Each client and transport now types the same five things: the wire `code`,
`message`, `details`, the other members (`extra`, never dropped, CBOR and JSON) and the
`WWW-Authenticate` challenges (raw, unparsed).

- **Rust** (`cratestack-client-rust`): `ClientError::Remote` and `RpcRemoteError` gain a
  `challenges: Challenges` field (a new exported type that reads as a `[String]`, every
  `WWW-Authenticate` value in order). New accessors: `ClientError::remote_error()` (the decoded
  `CratestackErrorResponse`, whose `extra` already held the members) and `ClientError::challenges()`,
  `RpcClientError::remote()` and `RpcClientError::challenges()`. A batch frame's error has no
  headers, so its `challenges` is empty.
- **Dart**: `RpcErrorBody.extra` keeps every unknown member. `CratestackRpcException` and
  `CratestackRestException` take the answer's `headers` (an optional constructor argument) and
  expose `extra` and `challenges`; `CratestackRestException` also gets typed `code`, `message` and
  `details` getters over its `body`, which is unchanged. The HTTP seam joins a repeated header with
  `, `, so two challenge lines arrive as one entry. Every preset (default, riverpod, fespalier)
  shares the runtime.
- **TypeScript**: `CratestackHttpError` gains `body` (the typed `CratestackErrorResponse`, a new
  exported interface), `code`, `details`, `extra` and `challenges`; `CratestackRpcError` takes the
  response's `headers` (an optional third constructor argument) and exposes `extra`, `headers` and
  `challenges`; `CratestackRpcStreamError` gets `extra`. The `--rtk` REST error
  (`RtkRestQueryError`) carries `code`, `extra` and `challenges` as optional fields. `--swr` hooks
  surface the same error instances.

**Migrating.** Nothing changes for Dart or TypeScript code. In Rust, a pattern that lists every
field of `ClientError::Remote { status, error, message }` or `RpcRemoteError { status, body }`
without `..` must add `..` (or bind `challenges`), and code that builds an `RpcRemoteError` with a
struct literal adds `challenges: Default::default()`. The Flutter FFI error wire
(`RuntimeErrorWire`) still carries the envelope (members included) but not the challenges.

### An `AuthProvider` conformance kit; `CoseAuthProvider` is a first-success chain; a CI guard keeps auth libraries out (#1243)

**What was missing.** Nothing proved that a provider behaves the same on every transport, so an
external authentication library (or CrateStack's own) had no test to pass, and parity between REST,
RPC and MCP was asserted transport by transport. `CoseAuthProvider` wrapped its inner provider by
hand.

**What changed.**

- **New crate `cratestack-auth-conformance`** (ADR 0021 §6), a dev-dependency of a provider's tests:
  `auth_conformance(provider).accepts(subject, sign).refuses(name, sign, expected).run().await`.
  It compiles its own schemas and drives the provider through REST, RPC unary and RPC batch (each at
  the root and under a mount prefix) and MCP Streamable HTTP (with
  `CredentialPresence::ask_provider()`), and asserts the same subject (`CratestackContext::subject()`) or the same refusal (status,
  code, message, members, `details`, challenges), the canonical request exactly, and one provider call
  per request. A signer is handed the `Canonical` request before it is sent and returns headers, or
  `Credentials` with request extensions for an in-process credential such as a verified COSE signer.
  `Expected::refusal(&AuthRefusal)`, `Expected::unauthorized(..)` and `Expected::forbidden(..)`
  describe a refusal. On MCP a plain (non-`AuthRefusal`) error reads with MCP's own fixed message, so
  the kit compares only its status and code there. Not driven yet: SSE model subscriptions and sync,
  which need a database.
- **`CoseAuthProvider` is now `first_success(inner).or(CoseSignerProvider)`**, and
  `CoseSignerProvider`, the verified signer as a provider of its own, is public, so an application can
  put it in a chain of its own. Its credential is present exactly when the envelope layer recorded a
  verified signer. Behaviour is unchanged, and it passes the kit.
- **`SignedRequestAuthProvider` passes the kit too**: a client that signs the canonical request (the
  declared route, no mount prefix, the exact body) is accepted on every transport, and one that signs
  another path is refused on every transport.
- **CI job `auth library independence (ADR 0021)`** (`.ci/auth-independence-check.sh`): the
  workspace's `Cargo.lock` must contain no `authkestra*` package, so no framework crate depends on
  an external authentication library (ADR 0021 §7).

### Examples: one schema, three auth providers (two of them Authkestra); MCP accepts a non-bearer credential (#1245)

**What was missing.** Nothing showed an external authentication library plugged into a CrateStack
server, so "the in-house auth and an external library plug in equally" (ADR 0021) was a claim, not a
test. The MCP example authenticated with `Authorization: Bearer` only.

**What changed.**

- **New example `examples/auth-pluggable`**, a standalone workspace (listed in the root `exclude`):
  one schema (`whoAmI`, and `adminReport` under `@allow(hasRole("admin"))`), one test suite, and
  three binaries that differ only in their provider, each one file on the public seam:
  - `inhouse`: `SignedRequestAuthProvider` then a COSE-verified signer (`CoseAuthProvider`'s chain);
  - `authkestra-devsig`: `authkestra_devsig::verify` (an `X-Signature` per request and an
    `X-Attestation`), with refusals as `401 {"error": "<code>"}`;
  - `authkestra-oidc`: `authkestra-resource`'s `JwtStrategy` with DPoP-bound access tokens, mapped
    onto `sub`, `roles`, `amr`, `acr`, `auth_time` and `cnf.jkt`. Its tests start `authkestra-op`
    in-process and send real DPoP proofs.

  The suite runs each provider through `cratestack-auth-conformance` (REST, RPC unary and batch,
  MCP) and through the example's own policies. Authkestra is pinned to one commit. The README lists
  what the providers work around in Authkestra (no refusal reason from `JwtStrategy`, no DPoP nonce,
  JWKS only over HTTP, no device-signature profile or vectors yet).
- **CI job `auth-pluggable`**: lockfile, `fmt`, `clippy`, the three suites, and
  `.ci/auth-pluggable-check.sh`, which runs `cargo tree` on every CrateStack crate in the example's
  graph and fails if one reaches an `authkestra*` package (and checks the example itself does, so the
  check can fail).
- **`examples/mcp-operator`** runs its Streamable HTTP endpoint with
  `CredentialPresence::ask_provider()`. Its provider (now `src/provider.rs`) also accepts the token in
  an `X-Agent-Token` header, refused exactly like a bearer token; a request with neither still gets
  MCP's own 401. `tests/agent_token.rs` and two MCP Inspector conformance cases cover it, and the
  Postgres-backed tests take `CRATESTACK_TEST_DATABASE_URL` when it is set.
- `examples/README.md` gains a "Phase H — Authentication" table. (#1245 named it "Phase E", which the
  Dart presets already use.)

### `@authn`: a procedure states how fresh and how strong the caller's authentication must be; unmet is RFC 9470's step-up (#1244)

**What was missing.** A policy could say *who* may call a procedure, never *how recently* or *how
strongly* they must have authenticated. Every product hand-wrote that check and invented its own
refusal, and a client could not tell "re-authenticate" from "never allowed".

**What changed** (ADR 0022, cratestack-docs `internals/authn-requirements-adr.md`):

- **New procedure attribute `@authn(maxAge: 300, amr: ["hwk"], acr: ["aal2", "aal3"])`.** Any of
  `maxAge` (seconds since the user last authenticated, 1 to one year), `amr` (methods that must all
  be present, RFC 8176) and `acr` (acceptable classes; the caller's must be one). The parser reads it
  with the one reader the generator uses (`cratestack_core::schema::parse_authn_attribute`) and
  refuses anything else: an unknown key, a repeat, a non-list, an empty list, a value outside
  letters, digits and `._:/~+-`, a second `@authn`. The LSP completes it.
- **Generated enforcement on every path to a procedure.** Each procedure module gains
  `pub const AUTHN: Option<AuthnRequirement>`, and its authorize step calls
  `cratestack::require_authn(AUTHN.as_ref(), ctx)` right after `@allow`/`@deny`: REST, RPC unary,
  each RPC batch frame on its own, MCP tool calls and non-HTTP callers of `authorize`/`invoke`/
  `invoke_with_db`. A caller `@allow` refuses still gets 403, never a step-up. The facts come from the
  principal contract (`auth_time`, `amr`, `acr`); a missing one fails closed.
- **The refusal is RFC 9470's**, through `AuthRefusal`: a 401 (`UNAUTHORIZED` / RPC
  `unauthenticated`) with the envelope member `error: "insufficient_user_authentication"`, a
  `details` of `max_age`, `acr_values` and `amr` (each only when required) and `unmet` (which of
  `max_age`, `acr`, `amr` failed), and on REST
  `WWW-Authenticate: Bearer error="insufficient_user_authentication", error_description="step-up
  authentication required", max_age="300", acr_values="aal2 aal3"`. An MCP tool call returns the same
  envelope as an `isError` result, and the tool never runs. The typed `StepUpRequired` in the
  generated clients is a separate #1244 PR.
- **New in `cratestack-core`:** `AuthnRequirement`, `Unmet`, `require_authn`, `require_authn_at`,
  `STEP_UP_ERROR`, `STEP_UP_MESSAGE`; `schema::{parse_authn_attribute, authn_attribute,
  ParsedAuthn, AUTHN_ATTRIBUTE, AUTHN_KEYS, AUTHN_MAX_AGE_LIMIT}`. `@authn` is on the op contract's
  drop list: it changes no wire shape.
- **CrateStack's own providers fill the facts.** `cratestack-auth`'s id token gains optional
  `auth_time` (set to the mint time by `default_id_token_claims`) and `amr` claims, carried on
  `UserPrincipal`; both mappers emit `auth_time` and `amr`, the token's methods plus `pop` (RFC 8176
  proof of possession), since every request is signed with the bound key. A service caller's `amr` is
  `["pop"]` with no `auth_time`, and so is a COSE-verified signer's (`CoseAuthProvider`).

#### Migrating

- `IdTokenClaims` and `UserPrincipal` gain the fields `auth_time` and `amr`, which breaks a struct
  literal; add `auth_time: None, amr: Vec::new()` (or real values).
- A context from `cratestack-auth` or `cratestack-cose` now carries `amr` (and, for a user, usually
  `auth_time`). A schema whose `auth` block declared either with another type fails to check
  (ADR 0021's reserved names).

## 0.17.0 (2026-10-28)

### Every `@default` works on the embedded runtime, and literal defaults are type-checked — breaking (#1234)

**What was wrong.** On the embedded runtime, every `@default` except `now()`, `uuid()` and
`cuid()` was written as NULL, so the create failed while decoding the row. That covered literals
(`@default(false)`, `@default("draft")`, enums), `auth().field`, `dbgenerated()` and registered
functions. The embedded tables carried no `DEFAULT` clauses, the runtime bound nothing, and the
create input left those fields out. Separately, a double-quoted string literal was written to
migrations verbatim as `DEFAULT "draft"`, which Postgres reads as a column reference, and no
literal was checked against its field's type.

**What changed.**

- **Literal defaults on embedded:** the runtime binds them on create, which also works on tables
  an older version created. `create_table_sql` now writes the same values as `DEFAULT` clauses,
  plus the SQLite expressions for `now()` and `uuid()`, for rows inserted with raw SQL.
- **`@default(auth().field)` on embedded:** the field stays in the embedded `Create…Input` as a
  required field, so the app passes the value. The server input is unchanged.
- **`@default(dbgenerated())` and registered functions on embedded:** the field stays in the
  embedded input as an `Option`. A set value is bound; an unset one is left to an app trigger or
  `DEFAULT`. A required column that comes back NULL is refused with the new
  `RusqliteError::UnfilledDefault` (`VALIDATION_ERROR` for a batch item), and the insert is rolled
  back.
- **Migrations:** a string literal is written single-quoted (`DEFAULT 'draft'`, inner quotes
  doubled), on both trees. An older snapshot holding `"draft"` reads back as `'draft'`, so the
  next diff sees no change.
- **`check` refuses a literal that does not fit its field:**
  - a non-integer on an `Int`;
  - an unquoted word on a `String` (`@default(draft)`);
  - an SQL expression such as `CURRENT_TIMESTAMP` (use `now()`);
  - a malformed `Uuid`, `Cuid` or RFC 3339 `DateTime`;
  - `null`;
  - any literal on `Json`, `Bytes`, a list or a composite type.

**Migrating.**

- Quote string defaults: `@default(draft)` → `@default("draft")`.
- `@default(CURRENT_TIMESTAMP)` → `@default(now())`.
- Embedded code that constructs a `Create…Input` for a model with `auth()`, `dbgenerated()` or
  registered-function defaults now sets those fields.
- Exhaustive matches on `RusqliteError` need an `UnfilledDefault` arm.

Design: `docs/design/default-functions.md`.

### `migrate diff` blocks a migration that removes an enum value rows may still hold

**What was wrong.** Removing a variant from an enum, or retiring an ordinal into `@@reserved`,
rebuilds the column's membership `CHECK` with fewer values, and every row still holding the
removed one makes that `ALTER TABLE` fail. `migrate diff` classified every enum `CHECK` as safe,
because adding a variant only widens it, so the migration was written with no warning and failed
when it ran against data.

**What changed.** A rebuilt enum `CHECK` that loses a value is now **blocking**, like a `NOT
NULL` promotion: `up.sql` opens with the warning, and on Postgres `up.pre.sql` is scaffolded with
the backfill to adapt:

```sql
UPDATE orders SET status = <a value the enum keeps> WHERE status IN ('Shipped');
```

Adding a variant, reordering, renaming an ordinal enum's variant, and switching an enum between
names and numbers are unchanged; the last is already lossy through its type change.

**Upgrading.** A migration that removes an enum variant now comes with an `up.pre.sql`. Fill it
in, or leave it as comments if you know no row holds the value.

### Ordinal enums: an enum can be stored and sent as declared numbers (enum ordinals)

Number every variant of an enum and it is stored and sent as that number instead of its name:

```cstack
enum PaymentStatus {
  Pending = 1
  Approved = 2
  Refunded = 5

  @@reserved(3, 4)   // retired; never reuse
}
```

`Pending` costs 1 byte in a CBOR or JSON body instead of 8 (CBOR) or 9 (JSON), and 2 bytes in a
Postgres row and every index on it instead of 8. The numbers are the stored meaning of every row, so they are
append-only, and `cratestack migrate diff` enforces that. Enums without numbers are unchanged:
the same DDL, wire form, snapshots and digests.

| Surface | Ordinal enum |
|---|---|
| Postgres | `SMALLINT` with `CHECK (status IN (1, 2, 5))`; `@default(Pending)` emits `DEFAULT 1` |
| SQLite | the integer, in the usual `BLOB`-declared column (no `CHECK`, as for a string enum) |
| CBOR and JSON bodies, REST and RPC | the number; a server decodes the number **or** the name, so a client still sending names keeps working |
| Query strings (`?status=Approved`, `__in`) | names only; `?status=2` is a `400` naming the accepted values |
| Policies | names in the source (`status != Refunded`), compared as numbers |
| Rust type | `#[repr(i16)]`; `ordinal()`, `TryFrom<i16>`; `Display`/`FromStr` keep the names |
| TypeScript client | the type is still `'Pending' \| 'Approved' \| 'Refunded'`: responses are revived to names; requests send names |
| Dart client | the same constants, with `int wireValue` beside `wireName`; `fromWire` takes either form |
| JSON Schema / MCP | `{"type": "integer", "oneOf": [{"const": 1, "title": "Pending"}, …]}` |
| WireMock | the first variant's number; a model field is not echoed from the request |
| Studio | shows `Pending (1)`, writes by name or number |
| LSP | hovering an enum or a variant shows the numbers |

**Rules.** Besides the parse-time ones of part 1 below, `check` refuses an `auth` field of an
ordinal enum type (a claim's encoding is the auth provider's choice, so a comparison could fail
open), and `migrate diff` refuses changing a variant's number, removing a variant without
`@@reserved`-ing its number, dropping a number from `@@reserved`, and reusing a reserved number.

**Converting an existing enum.** Adding the numbers to a string enum makes `migrate diff` emit
the conversion: on Postgres the column's type changes with `USING (CASE … END)` (a table rewrite
under an exclusive lock), on SQLite an `UPDATE … SET status = CASE …`. Either way it is classified
lossy, so `migrate diff` writes it only with `--allow-destructive`.
Taking the numbers away converts back the same way. On the wire it is a breaking change for
clients you do not regenerate and deploy with the server. `@api_version` can serve a procedure's
new shape beside the old one, but model routes are not versioned, so an enum that installed apps
read through a model can only become ordinal once they have updated. `docs/design/enum-ordinals.md`
§4 has the rollout.

**Known limits** (§9.1 of the design): introspecting a live Postgres reports drift on an ordinal
column; sorting by an ordinal enum orders by number.

### `cratestack diff` reports enum changes; it ignored enums entirely (enum ordinals, slice 2)

**What was wrong.** `cratestack diff` compared models and procedures and never read the schema's
enums. Removing or renaming a variant breaks every client that receives it, and the command
reported "no structural changes detected" and exited 0, so a CI gate built on it let the change
through.

**What changed.** Enums are matched by name, and their changes are classified:

| Change | Severity | Category |
|---|---|---|
| enum removed | breaking | `enum_removed` |
| enum added | additive | `enum_added` |
| variant removed | breaking | `enum_variant_removed` |
| variant added, enum appears in a response | breaking | `enum_variant_added` |
| variant added, enum appears only in requests | additive | `enum_variant_added` |
| variants reordered (string enum) | internal | `enum_variants_reordered` |

An added variant is breaking in a response because a client generated from the old schema refuses
a value it does not know: the generated Dart decoders throw `ArgumentError`, and the Rust ones
fail to deserialize. "Appears in a response" means the enum is reachable from any model, view,
procedure result or query result, through fields, `type`s and generic arguments. The check is
deliberately conservative: a `@server_only` field still counts.

A rename still shows up as a removal plus an addition, as it does for fields. Ordinal enums
(`Pending = 1`, see the entry above) are matched by number. For them a rename is
`enum_variant_renamed`, breaking only for generated identifiers because the wire is unchanged, and
switching between names and ordinals is `enum_encoding_changed`.

**Upgrading.** A schema PR that adds a variant to an enum your responses carry now fails a
`cratestack diff` gate. That is the intended signal: ship the regenerated clients first.

### `cratestack-cose` signs and opens standalone claim objects, with no freshness or replay check

**What was missing.** The crate could only seal and open a *transport envelope*: a `COSE_Sign1` bound
to one request, whose protected header is exactly `{1: alg, 4: kid, ? 15: {6: iat, 7: cti}}`, and
which the opener refuses outside a ±300 s `iat` window (`DEFAULT_SKEW_SECS`) or on a repeated `cti`.
A consumer that needs an object signed offline by one device and delivered later by another cannot
use that: the envelope is dead by the time it arrives, and its freshness is not the application's to
decide. The pieces to do better were all `pub(crate)` (the header parser, the `Sig_structure`
builder, verification).

**What changed.** Two functions, over a new public `claims` module and re-exported from the crate
root:

```rust
let bytes = sign_claims(&signer, "application/vnd.example.grant+cwt", &claims, payload, aad).await?;
let opened = open_claims(&resolver, &bytes, "application/vnd.example.grant+cwt", aad).await?;
// opened.claims.exp, .aud, .iat, .cti: yours to enforce; opened.payload: the bytes signed
```

- **The object** is a tagged `COSE_Sign1` (tag 18) with protected header
  `{1: alg, 4: kid, ? 15: {3: aud, 4: exp, 6: iat, 7: cti}, 16: typ}`, an empty unprotected header
  and an embedded payload. The CWT claims (RFC 8392, RFC 9597) are written only when present; the
  `typ` (RFC 9596) is mandatory. Encoding is deterministic (RFC 8949 §4.2.1), ESP256 is low-`s`, and
  the opener is exactly as strict as the envelope's: no unknown or out-of-order label, no non-minimal
  or indefinite head, nothing unprotected, no detached payload, no trailing bytes.
- **`open_claims` checks the signature and nothing else.** There is no skew window and no nonce
  store: whether `exp` has passed, whether `aud` is this service and whether a `cti` was already
  accepted are the caller's to enforce on the returned `OpenedClaims`. An object without `exp` never
  expires. This is documented, with a doctest, on the function.
- **A claim object never opens as a transport envelope, and the reverse.** The envelope's parser
  already refuses header label 16; the claim opener requires it. `tests/claims_domain_separation.rs`
  checks both directions, with correctly signed objects and the other format's AAD.
- **Signature algorithms only.** Ed25519 and ESP256, through the existing `CoseSigner` (in-process,
  KMS or HSM) and `CoseVerifierResolver`. An HMAC signer is `ClaimsError::Misuse` and an HMAC `alg`
  in a received object is `ClaimsError::Malformed`.
- **`ClaimsError`** (`thiserror`): `Malformed`, `WrongType`, `Unverified` (an unknown `kid` and a bad
  signature are not told apart), `Resolver` and `Signer` (backend outages) and `Misuse`.
  `into_error()` maps them onto the envelope's coarse `401` / `500`.
- **Interop.** `tests/claims_interop_coset.rs` has `coset` build the same bytes from the same
  inputs, parse and verify what `sign_claims` writes, and sign objects that `open_claims` opens.
  `tests/claims_malformed.rs` is a table of malformed objects plus every truncation and every
  single-byte change of valid ones, none of which may open or panic.

The transport envelope is untouched: same wire format, same `BINDING_VERSION`, same errors. The
crate gains one dependency, `thiserror`, already in the workspace; it still compiles for
`wasm32-unknown-unknown` and still depends on `cratestack-core` alone without its `auth` feature.

**Migrating.** Additive; nothing to do. Do not use a claim object where a transport envelope is
needed: it carries no binding to a request and does no replay protection.

### Enum bodies read explicit ordinals and `@@reserved` (enum ordinals, part 1)

The first slice of `docs/design/enum-ordinals.md`, where an enum is stored and sent as a declared
number (`Pending = 1`) instead of its name: the syntax and its rules. The entry "Ordinal enums"
above covers what is generated from it.

```cstack
enum PaymentStatus {
  Pending = 1
  Approved = 2
  Refunded = 5

  @@reserved(4)   // was Settled; never reuse
}
```

`check` enforces these, refusing a violation at its span:

- every variant is numbered, or none is;
- an ordinal is an integer from 0 to 32767, used by one variant only;
- `@@reserved(n, …)` appears at most once, only on an ordinal enum, and no variant uses a number
  it lists.

**Also changed for every enum:**

- A trailing `//` comment on a variant line is a comment. It used to be refused.
- A line starting with `@` is refused unless it is `@@reserved(..)`. Before, a line with no
  whitespace, such as `@@map("x")`, was read as a variant with that name.

String enums are otherwise untouched: the same IR (the new `EnumVariant::ordinal` and
`EnumDecl::reserved` fields are skipped when serialized while empty), the same schema digest and
the same op contracts. The contract classifier already compares ordinal enums by number, so a
rename keeps the contract compatible and a renumbering does not.

### `now()`, `uuid()` and `cuid()` are built-in defaults; any other function must be registered — breaking (#1209)

**What was wrong.** A `@default(fn())` went into the migration's `DEFAULT` clause verbatim.
`cratestack check` checked nothing, so the database refused the migration when it was applied:

- `uuid()` and `cuid()` do not exist in Postgres;
- SQLite takes a function default only in parentheses, so every function default failed there,
  `now()` included;
- `@default(auth().id)` was emitted as `DEFAULT auth().id`;
- on the embedded runtime, whose tables carry no `DEFAULT` clauses, any `@default` column was
  written as NULL and the create failed while decoding the row.

**What changed.**

- **cratestack defines `now()` (`DateTime`), `uuid()` (`Uuid` or `String`) and `cuid()` (`Cuid` or
  `String`).** The runtime generates them in Rust on create, on the server and embedded runtimes
  alike. Migrations still carry the database's equivalent for writes that bypass cratestack:
  `now()` and `gen_random_uuid()` on Postgres, and matching expressions on SQLite. `cuid()` has no
  database equivalent.
- **A function your database provides is registered on the datasource:**
  `datasource db { functions = ["my_fn"] }`. It is written to the migration verbatim
  (parenthesised on SQLite), and Postgres refuses the migration if it does not exist.
- **`check` refuses everything else:** an unregistered function, a builtin with an argument or in
  the wrong case, a builtin on a field of another type, a bare `now` on a `DateTime`, and `auth()`
  inside a database expression (`lower(auth().email)`).
- **`auth().field` defaults never reach DDL.**
- **Older migration snapshots are read back normalised,** so a stored `uuid()` or `auth().id`
  default never reverses into DDL the database refuses.

**Migrating.**

- `@default(gen_random_uuid())` → `@default(uuid())`.
- Any other database function: add it to the datasource's `functions`.
- `@default(cs_cuid())` and other undefined functions → `@default(cuid())`.

Design: `docs/design/default-functions.md`.

## 0.16.0 (2026-10-23)

### `@default(autoincrement())` is refused, pointing at `@default(dbgenerated())` — breaking (#1128)

`autoincrement()` is not a function in Postgres or SQLite, but the parser accepted it and the
migration emitter passed function-shaped defaults through verbatim, so `migrate diff` wrote
`DEFAULT autoincrement()` into `up.sql` — DDL both databases reject at apply time, after
`cratestack check` had already said `schema OK` and `migrate diff` had labelled the migration
`(safe)`. The failure surfaced one step later than the mistake, against a file nobody edited
(same defect class as #138, fixed by #148, different spelling).

`cratestack check` now refuses the spelling at the field, with a message pointing at
`@default(dbgenerated())` — the existing marker for "the column's value is generated at the
database level (a sequence, `GENERATED ... AS IDENTITY`, a trigger, hand-authored migration
SQL)". Any argument form (`autoincrement(1)`) is refused the same way `dbgenerated(<args>)` is.
`@default(dbgenerated())`, `@default(now())` and literal defaults are unchanged.

Defence in depth, for the paths that skip validation. `cratestack-migrate` is callable as a
library, so `field_default` classifies any marker call as `ColumnDefault::DbGenerated` and never
passes it through as SQL. A snapshot written before this change can still hold
`Function("autoincrement()")`; reading a snapshot now normalises a marker-call `Function` to
`DbGenerated`. Without that, the next `migrate diff` against such a snapshot wrote
`SET DEFAULT autoincrement()` into `down.sql`. A column carrying the spelling past validation
surfaces the same `unverified dbgenerated` warning `dbgenerated()` does.

`dbgenerated()` must now be the whole default expression. `@default(dbgenerated() || 'x')`,
`@default(dbgenerated()::text)` and an unclosed `dbgenerated(` used to pass `check` and were
classified as the marker, so the rest of the expression vanished from the migration without a
word. `cratestack check` refuses them; the matcher (`default_markers::marker_call`) finds the
`)` that balances the call's `(` and reports any argument or trailing text.

Marker names match case-insensitively, because Postgres folds unquoted identifiers:
`@default(AutoIncrement())` used to pass `check` as an ordinary function and fail at apply exactly
like `autoincrement()`. The bare word `@default(autoincrement)`, written raw as
`DEFAULT autoincrement`, is refused the same way. `check` accepts only the exact spelling
`dbgenerated()`, and the `autoincrement()` refusal now says that the sequence or identity must be
created in hand-authored migration SQL, since cratestack emits neither.

Both markers are matched **whitespace-insensitively** through one shared helper
(`cratestack_core::schema::default_markers`). `attribute_text::split_attributes` trims only
the outer edges of each attribute, so a space between the name and its `(` —
`@default(autoincrement ())`, `@default(dbgenerated ())` — is preserved and would have
defeated an exact-string match; the parser now refuses the spaced `autoincrement ()` too, and
the emitter classifies both spaced markers the same way it does the bare ones. The same
change closes the pre-existing sibling hole where `@default(dbgenerated ("x"))` (any spacing)
slipped past the argument check and leaked a broken `DEFAULT dbgenerated (...)` clause.

Breaking because a schema that carried the spelling now fails `check` — which is the point:
today it only carries it into a migration that cannot apply. Emitting real identity DDL
(`GENERATED BY DEFAULT AS IDENTITY`) for the spelling is a possible follow-up with its own
snapshot-format and ALTER-identity decisions; this closes the silent-failure class first.

### Prototype: offline sync between embedded devices and a Postgres server (ADR 0020, proposed)

New crate `cratestack-sync`, `publish = false`, with a runnable demo in `examples/sync-notes`. It is
here to test the design in `docs/design/sync-engine.md` against real code. It is not a supported
surface yet, and the `@@sync` schema attribute it argues for does not exist.

- **Device to server.** A write applies to the device's SQLite immediately and is queued as a named
  mutation. The server replays each mutation through the generated delegates in its own savepoint,
  so `@@allow` policies, validators and `@version` apply. Sequences are strict per client, and a
  retried push is acknowledged without running again.
- **Server to devices.** A Postgres trigger records every write to a synced table, whatever made it:
  generated REST and RPC routes and plain SQL included, not only sync. Pulls read a compacted change
  log with a `(txid, seq)` cursor gated on `pg_snapshot_xmin`, so a transaction that commits late is
  never skipped. Rows are read through the model's read policy when they are pulled. `NOTIFY` pokes
  connected devices.
- **Offline.** The device keeps an undo log (shadow tables filled by triggers). A pull or a server
  rejection rewinds to server state and replays the pending queue exactly, so mutators do not have
  to be idempotent.
- **TTLs.** `SyncPolicy` sets a mutation TTL (stale offline writes are rejected), a client TTL (idle
  devices are evicted, and their unacknowledged writes come back as rejected rather than being sent
  twice), and a tombstone TTL (a cursor older than the purge horizon gets a full resync). `validate()`
  refuses a client TTL that is not longer than the mutation TTL.
- **Protections.** Every endpoint goes through the app's own `AuthProvider`. A client id is bound to
  the principal that registered it. Scopes are derived on the server. Bodies, pushes, mutation sizes,
  pages, registrations, poke streams and the offline queue are all bounded. Optional per-principal
  rate limiting goes through any `RateLimitStore`, and fails closed if the store errors.

Postgres-backed suites: `just test-ci-db-sync`. The demo: `examples/sync-notes/README.md`.

### Generated Dart client sends through a pluggable HTTP transport; the four `*DioAdapter` classes are removed (#1204)

**What was wrong.** The generated Dart client was Dio and nothing else. The four adapter classes in
`runtime.dart` took a `Dio` and each repeated the codec work, both generated pubspecs depended on
`dio`, and an app that sends through another stack (its own client, request signing over the final
bytes, a captive-portal check, HTTP spans) had to put a Dio in front of it. Every failure then came
back as a `DioException` its error readers must unwrap. REST had no typed remote error at all (a raw
`DioException` leaked out of `execute`), no call could be cancelled, REST had no idempotency key, and
`stream()` buffered the whole body.

**What changed (`generate-dart`, `default` and `riverpod` presets, REST and RPC alike).**

- **One seam, pure Dart, no dependency.** Every generated `runtime.dart` declares
  `CratestackHttpTransport` (`send(CratestackHttpRequest) -> CratestackHttpResponse`),
  `CratestackHttpRequest` (method, absolute `uri`, headers, exact body bytes, an `abort` future and an
  off-the-wire `extra` map), `CratestackHttpResponse` (status, lower-cased headers, a body stream,
  `bytes()`) and a sealed `CratestackTransportException` with four kinds, each carrying its `cause`:
  `CratestackTransportAborted`, `CratestackTransportUnsent` (provably never left the device, safe to
  resend), `CratestackTransportTimedOut` and `CratestackTransportBroken`.
- **One adapter per protocol, written once over it.** `CratestackHttpAdapter` (REST) and
  `CratestackRpcHttpAdapter` (RPC) take a transport, a `baseUri` and a `format`
  (`CratestackWireFormat.cbor`, the default, or `.json`). They own the headers, the CBOR/JSON choice (native
  `cratestack_cbor`, or `package:cbor` under `--no-native-cbor`), the dispatch on the answer's
  `Content-Type`, and the error mapping. An HTTP error answer is a `CratestackRpcException` over RPC,
  built exactly as before from the status and the decoded body, and a new typed
  `CratestackRestException{status, body}` over REST (the `api_bridge.md` "no typed remote error"
  limitation is gone). A call that gets no answer is a `CratestackTransportException`, never a
  `DioException`.
- **A canonical query encoder.** `cratestackCanonicalizeQuery` now produces the query string and the
  adapter appends it, so no client's list or null rules apply: pairs in map order, keys and values
  through `Uri.encodeQueryComponent`, a list repeats its key, a nested map nests with literal
  brackets, and a `null` is omitted. For every value the generated query builders emit it is
  byte-identical to what Dio produced; `wire_parity_rest_test.dart` pins that against Dio's own
  `Transformer.urlEncodeQueryMap`, and against golden requests captured from the retired adapters
  (method, URI with query, headers and body bytes for every REST and RPC operation of the `ci_rest` /
  `ci_rpc` fixtures, both formats).
- **Dio is one transport.** `CratestackDioTransport(Dio)` lives in its own generated file,
  `lib/src/dio_transport.dart`, the only file in `lib/src/` that names Dio. It sends with
  `ResponseType.stream` and `validateStatus: (_) => true`, cancels through a `CancelToken` (including
  while the body is streaming), and maps connect timeout, refused connection, DNS and certificate
  failures to `Unsent`, send and receive timeouts to `TimedOut`, a cancel to `Aborted`, and the rest to
  `Broken`. The `default` and `riverpod` presets keep `dio` in their pubspecs.
- **Call options.** `CratestackCallOptions` and `CratestackRpcCallOptions` both gain `abort`
  (`Future<void>?`; completing it cancels the send and the call throws `CratestackTransportAborted`),
  and `CratestackCallOptions` gains `idempotencyKey` (sent as `Idempotency-Key`), as RPC already had.
- **`stream()` no longer buffers.** `CratestackRpcHttpAdapter.stream()` reads an
  `application/cbor-seq` answer as it arrives, through `CborSeqStreamTransformer`, so frames are
  delivered before the body ends. It ships a pure-Dart `CratestackCborSeqScanner` as the default
  boundary scanner (pass a `CborSeqDecoderHandle` as `cborSeqDecoder:` to use another, such as an FFI-backed one), turns a final
  `Tag(48900, RpcErrorBody)` item into a `CratestackRpcException`, and still reads the single-array
  `application/cbor` and JSON answers.

**Kept as they were.** `useRustTransport` (REST): it was a Dio `extra` flag read by a host
interceptor, and it still is. `CratestackHttpAdapter(useRustTransport: true)` puts
`cratestackUseRustTransportExtraKey` in `CratestackHttpRequest.extra`, `CratestackDioTransport` copies
`extra` into `Options.extra`, and it is never sent as a header. The `cratestack_cbor` codec cache
(#563, #798) is now one copy shared by both adapters. The wire output is unchanged.

**Breaking, with no aliases.** `CratestackDioAdapter`, `CratestackCborDioAdapter`,
`CratestackRpcDioAdapter` and `CratestackRpcCborDioAdapter` are removed. Migration, one line each:

| Before | After |
|---|---|
| `CratestackCborDioAdapter(dio: dio)` | `CratestackHttpAdapter(CratestackDioTransport(dio), baseUri: Uri.parse(baseUrl))` |
| `CratestackDioAdapter(dio: dio, useRustTransport: r)` | `CratestackHttpAdapter(CratestackDioTransport(dio), baseUri: Uri.parse(baseUrl), format: CratestackWireFormat.json, useRustTransport: r)` |
| `CratestackRpcCborDioAdapter(dio: dio)` | `CratestackRpcHttpAdapter(CratestackDioTransport(dio), baseUri: Uri.parse(baseUrl))` |
| `CratestackRpcDioAdapter(dio: dio)` | `CratestackRpcHttpAdapter(CratestackDioTransport(dio), baseUri: Uri.parse(baseUrl), format: CratestackWireFormat.json)` |

`baseUri` replaces `dio.options.baseUrl`, which the transport no longer reads (the adapter sends an
absolute URI; a path prefix on `baseUri` is kept). Interceptors, base headers, pinning and retry on the
`Dio` keep working. Code that caught `DioException` around a generated call now catches
`CratestackRestException` / `CratestackRpcException` for an HTTP error answer and
`CratestackTransportException` for the rest; an interceptor that reads `options.path` sees an absolute
URI. A response of an unsupported `Content-Type` is now a `FormatException` on the JSON REST adapter too
(it used to hand back the raw string). The `riverpod` preset's `<prefix>AdapterProvider` docs and the
generated README show the new construction.

### `generate-dart --preset fespalier`: the Riverpod preset over `fespalier_transport`, with no Dio (#1204)

**What it is.** `--preset fespalier` is the `riverpod` preset, sending through fespalier's
`HttpTransport` (`package:fespalier_transport`) instead of Dio. An app passes its transport chain
once (`SessionTransport(… HttpClientTransport(client))`) and the generated client sends through it. It
needs the HTTP-seam change above and follows it directly.

- **`CratestackFespalierTransport`** (`lib/src/fespalier_transport.dart`) implements the seam over an
  `HttpTransport`. The request goes out with the exact body bytes, the headers, and `extra` as
  `TransportRequest.attributes` (never sent). The abort is the call option's `abort` merged with
  the current `TransportZone` trigger (`TransportZone.merge`), so either one aborts and
  `ref.cancellable` in `fespalier_cratestack` aborts a page's loads with no wiring, even for a call
  that carries its own abort. Every status is an answer; a `TransportStatusError` thrown by a decorator is
  treated as the answer it carries, so it becomes `CratestackRestException` / `CratestackRpcException`.
  `TransportAborted`, `TransportUnsent`, `TransportTimedOut` and `TransportBroken` map one to one onto
  the `CratestackTransportException` kinds; `TransportPortal` and `TransportUntrusted` become
  `CratestackTransportBroken` (the seam has no kind for them), with the original failure as `cause`.
  Any other error a decorator throws (such as `AuthRejected`) reaches the caller unchanged.
- **Providers.** `<prefix>TransportProvider` (`Provider<HttpTransport>`) and `<prefix>BaseUriProvider`
  (`Provider<Uri>`) throw an instructive `UnimplementedError` until the app overrides them;
  `<prefix>AdapterProvider` defaults to `CratestackHttpAdapter` / `CratestackRpcHttpAdapter` over
  `CratestackFespalierTransport(ref.watch(<prefix>TransportProvider))`. `<prefix>BasePathProvider` is
  unchanged (REST): it is the path prefix of the request, while the base URI is the server's origin.
- **No Dio.** The preset does not emit `dio_transport.dart` and its pubspec has no `dio`. It depends on
  `fespalier_transport` by git (`url: https://github.com/fespalier/fespalier`,
  `path: packages/fespalier_transport`) at `DEFAULT_FESPALIER_REF`, a generator constant set to the
  fespalier release this targets, `v0.21.0`. `--fespalier-ref <ref>` overrides it (a tag, branch or
  commit; an error with any other preset, or if it is empty or holds whitespace).
- **Everything else is the `riverpod` preset's**, byte for byte, except the README (a fespalier
  section), the `lib/<package>.dart` export, the pubspec, `client.dart` and the doc comments in
  `runtime.dart` that show how to build an adapter.

**CI.** `fespalier_transport` is unreleased, so the pinned ref is not reachable from GitHub yet. The
generated files are checked in CI (`tests/fespalier_preset.rs`, the `fespalier_tiny_{rest,rpc}`
snapshots). `just verify-dart` ends with `just verify-dart-fespalier`, which generates the preset's
`ci_rest` and `ci_rpc` packages and runs `flutter analyze` and `flutter test` on them (golden wire
parity, the exact CBOR bytes a decorator sees, abort through `TransportZone`, every failure mapping,
the providers, with `FakeTransport` from `fespalier_transport/testing.dart`) against a
`pubspec_overrides.yaml` that points `fespalier_transport` at `FESPALIER_TRANSPORT_PATH`. With that
variable unset it **skips** with a message, so CI stays green until fespalier releases; then the skip
and the path override go.

### `migrate diff` no longer calls a CHECK on a table it creates blocking (#1129)

A validator CHECK (`@range`, `@length`, `@iso4217` with `@db_enforce`) on a table the same migration
creates was classified Blocking. The first migration of any `@db_enforce` schema therefore printed
"blocks on existing data", wrote a comment-only `up.pre.sql`, labelled itself `(blocking)`, and put a
WARNING at the top of `up.sql`. A table being created has no rows, so the CHECK cannot reject any. Such
a migration is now `(safe)`, as the enum CHECK on the same table already was. A CHECK added to an
existing table is still blocking, with its per-op reason and `up.pre.sql`. `migrate baseline`'s drift
report applies the same rule. No change to the generated DDL.

### Redis nonce store keeps one managed connection; the known limitation is lifted (#1070)

**What was wrong.** `cratestack-auth`'s Redis nonce store opened a new connection for every claim,
so every signed request that reached the nonce check cost a TCP connection, plus a TLS handshake on
`rediss://`. Fifty claims raised Redis's `total_connections_received` by fifty.

**What changed.** The store opens one managed connection on its first claim and shares it across
claims. It does not trust a connection that has failed: any failure other than a normal server reply
to the `SET` (an I/O error, a response timeout, a dropped connection, a failed re-authentication
after a password change) discards that connection, and the next claim opens a fresh one, so the store
recovers without a restart. Retrying is narrow. A `SET` is retried once, on a fresh connection, only
when the connection had already dropped or broke on the write; if the first attempt did land, the
retry finds the nonce and answers as a replay, never as new. A `SET` that times out is not retried (a
retry would queue behind the slow original and turn a first use into a false `NonceReused`); it
answers `NonceStoreUnavailable` and resets the connection. A failed connect is not retried either.
Concurrent claims against an unreachable Redis share one connect attempt, so they answer
`NonceStoreUnavailable` in about a second together rather than queueing one second each. The timeouts
are the driver defaults the old path already got (1 s to connect, 500 ms per reply). `SET NX EX`,
`NonceReused` on replay, and `NonceStoreUnavailable` on every error are unchanged. The known
limitation recorded under the COSE nonce bridge (#1005) no longer applies.

### A COSE-verified signer authenticates through the service and device registries (#1077)

A signed client no longer needs an `Authorization` header to make a write to an `@allow(auth() != null)`
op. `cratestack_cose::auth::CoseAuthProvider` wraps the header-based `AuthProvider` and, when the
header path yields no identity, takes the `VerifiedSigner` the envelope layer verified and asks the
registries whether they still hold that key, matched by full thumbprint (the 8-byte `kid` is only a
prefix). The service key registry (a `CoseVerifierResolver`, such as `RegistryVerifierResolver`) is
asked first, then the device key registry (a `DeviceKeyResolver`), the order `cratestack-auth`'s
verifier uses, so a device enrolment can never relabel a service key and a device-registry outage
does not fail a service signer. Unlike that verifier, which treats a JWKS/service error as a miss, a
service-registry error here is NOT a miss: it fails the request (`500`), including for device
signers, so it fails closed. A key that is known and active authenticates as `cose:<thumbprint>`
(with the default `ThumbprintPrincipal` prefix), with `kind` `device` or `service`, and the context
fields `thumbprint` (bare lowercase hex) and `alg` (the COSE algorithm id). An unknown or revoked key
is anonymous, so policy refuses it. It is not an error, and a failure of a registry that is asked
stays an error (`500`), so an outage is not mistaken for an unknown key.

**Device keys are opt-in.** A device key proves a device, not a user, like `TransportCallerMode::Never`
for a key-only header. By default only service keys authenticate; an enrolled device signer is
anonymous (the device registry is not asked, but a failing service registry, asked first, still returns
an error, `500`) and is refused by `auth() != null`.
`.authenticate_devices(true)` switches device keys on.

**How to use it.** Depend on `cratestack-cose` directly with `features = ["auth"]` and on
`cratestack-auth` (the `cratestack` facade's `cose` feature re-exports `cratestack-cose`, and
`cratestack::cose::auth` appears when something in the build turns the `auth` feature on, but it does
not re-export `cratestack-auth`, which owns `DeviceKeyResolver`). Pass it to the generated router in
place of the header provider:
`CoseAuthProvider::new(header_provider, device_registry).with_service_keys(service_registry)`, and add
`.authenticate_devices(true)` to authenticate devices.

**Security.** With `authenticate_devices(true)`, wrapping a provider makes any request sealed by an
enrolled device key authenticated, with no user (no `id_jwt`), on every method, whatever the inner
provider's `TransportCallerMode`. `auth() != null` then means "holds an enrolled device or service
key", and revoking the key, not token expiry, is what bounds access. Turn it on only where device
enrolment itself is gated. A service key authenticates even with the gate off, so
**`with_service_keys` must hold service keys only; a device key placed there authenticates as a
service whatever the gate.** The service registry is asked first, regardless of
`authenticate_devices`: passing it a resolver that also holds device keys (for example the same
`RegistryVerifierResolver` the envelope verifies with, where devices enrol) makes every enrolled device
a `kind: service` caller with the gate off. Also:

- A header the inner provider refuses (`Err`) is never replaced by the signer. A header it accepts but
  maps to anonymous (for example `SignedRequestAuthProvider` under `TransportCallerMode::Never`, for a
  key-only header) is not a refusal, and the signer supersedes it.
- The envelope's "Required" mode does not bind a header identity to the signer: when the inner
  provider authenticates, its identity wins and the signer is not consulted.
- An ESP256 or WebCrypto device key can authenticate only through the service registry, because
  `DeviceKeyResolver` is Ed25519-only.

The adapter reads the signer only from the request's in-process extensions, never from a header or
a body, so a client cannot fake one. A forged signer header on an unsigned request stays anonymous.
The `auth` feature of `cratestack-cose` is the only place this lives, and nothing changes for
callers that do not wrap their provider.

Remaining work: window replay (P2) is out of scope here.

### Generated procedure and route spans no longer leak to other tasks across `.await` (#1081)

**What was wrong.** The generated `invoke`, `invoke_with_db` (including its `@isolation` variant),
the axum procedure route, and the axum model list route handlers entered their tracing span with a guard
that lived across every `.await`. While a generated future was suspended, the executor could poll
an unrelated task on the same thread, and that task saw the procedure's span as its current span,
so its events and child spans were parented under an operation they had nothing to do with.

**What changed.** Each of those bodies is now attached to its span with
`::cratestack::tracing::Instrument::instrument`, so the span is entered only while the body is being
polled. Span names, fields, and the completed/failed events are unchanged, and early returns still
return from the instrumented body. Generated code only: no change to any public API, and the
generated dispatch tokens differ only in this one construct.

**Verification.** `crates/cratestack-api/tests/procedure_span_isolation.rs` and
`crates/cratestack-pg/tests/list_route_span_isolation.rs` each fail on the old codegen (the unrelated
task observes the procedure or route span) and pass on the fix. The list-route test needs no
database.

### `cratestack check` keeps the error's line and column after non-ASCII text (#1157)

A schema error is located by a byte offset, but the code frame counts characters. Any multi-byte
character before the error (`é`, `✓`, `𝄞`, an emoji, or a comment in another language) therefore
moved the frame: the error lost its location and snippet, or in a long file pointed at a line up to
dozens of lines away. The renderer now converts the span to characters once, in
`SchemaError::render`, before handing it to the code frame. `SchemaError::span()` is unchanged and
stays in bytes. ASCII-only schemas render exactly as before. No change to the schema language or to
the JSON output.

### CBOR bodies with bytes after the first item are refused, as JSON bodies already were (#1153)

**What was wrong.** `CborCodec::decode` read one CBOR item and never checked that the input ended
there, so `01 ff ff de ad` decoded to `1` and `82 01 02 f6 f6` decoded to `[1, 2]`. `JsonCodec`
refuses trailing characters with `CODEC_ERROR`, so the same request body got a 200 over CBOR and a
400 over JSON. Trailing bytes on a REST or `/rpc/{op_id}` request, and on `/rpc/batch`, were
silently ignored.

**What changed.** `CborCodec::decode` now errors with `CratestackError::Codec` unless the value consumes
all of the input. The error's `detail()` (operator-facing; clients see the public message `invalid
request payload`) reads `failed to decode CBOR body: N bytes left unconsumed after the value`
(`1 byte` when singular). A unit enum variant sent as a one-entry map (`{"A": null}`) is refused
the same way, because minicbor-serde leaves the map value unconsumed; first-party encoders send unit
variants as plain strings. A request with trailing bytes now gets a 400 on CBOR, as it already did on JSON: `CODEC_ERROR` on a
REST route, `invalid_argument` (the RPC binding's code for `CODEC_ERROR`) on `/rpc/{op_id}` and
`/rpc/batch`.
`application/cbor-seq` is not affected: the buffered `cratestack-client-rust` sequence decoder walks
items with its own deserializer, and the streaming decoders cut each item at `Decoder::skip()`
boundaries before decoding the exact item bytes.

**Who is affected.** Any caller that relied on the prefix decoding, which is a silent mis-parse of
the body: a client that sends CBOR with bytes after the item, or a server handler that expected to
read a leading item out of a longer buffer, now gets an error instead. The CBOR bindings that call
`CborCodec::decode` (`cratestack-cbor-napi`, `cratestack-cbor-wasm`, `cratestack-client-flutter`)
inherit the stricter decode.

### Fix: `generate-typescript --swr` imports `<Model>ComputedParams` in the hooks file that uses it (#1154)

The `list` and `get` hooks in `<model>.hooks.ts` named a model's `<Model>ComputedParams` type without
importing it, so `tsc` failed with `TS2304: Cannot find name 'ImageComputedParams'` on a model with a
parameterized `@computed` field. The hooks file now imports it from `./<model>.js`, on REST and RPC,
only when a hook in that file references it. Models without computed params are unchanged.

### Fix: a generated TypeScript client revives each element of a `Decimal[]` field (#1155)

A `Decimal[]` field on a model or a `type` came back from a generated TypeScript client as an array of
strings, while its type said `Decimal[]`, so `.plus()` and the other `Decimal` methods threw. The
decode-side walker converted a string at a `Decimal` key only, and an array is not a string, so the
whole array was copied through unchanged. Both the default layout and `--swr` now map an array element
by element, the way a bare `Decimal[]` procedure return already did. A `null` element, a `null` array
and a scalar `Decimal` or `Decimal?` field decode as before. Generated code only; no wire format
change.

### CI: every example pnpm lockfile root pins `packageManager`, and the check requires it (#1060)

Eight example lockfile roots declared no pnpm pin, so Dependabot inferred pnpm 10 from their
lockfiles while CI installs pnpm 11.24.0. Each now pins the repo root's `pnpm@11.24.0`, including
`examples/embedded-expo/app`: the repo has no `eas.json`, so EAS is not in play, and
`pnpm install --frozen-lockfile --lockfile-only` passes there with the pin. `just verify-pnpm-pins`
now requires a pin in every tracked `pnpm-lock.yaml` root. The `examples/react-nextjs-daisyui`
Dependabot entry gets the same minor/patch group as most other npm entries.

## 0.15.4 (2026-10-11)

### Field attributes are a closed list per declaration kind — breaking (ADR 0019 D5, #679)

Part of ADR 0019, which ships as 0.16.0 with the `BigInt` entry that follows it and the 32-bit `Int`
entry, which has not landed yet.

**Affected:** every release before 0.16.0, on every field of a `model`, `view`, `mixin`, `type` and
the `auth` block. The comparisons below were measured on 0.15.3.

A field attribute is parsed as opaque text and each reader matches the text itself, so a name no
reader knows had no effect, and `cratestack check` still said `schema OK`. #679's fix (#810) refused
only a typo of a known name: `@raedonly` failed, while `@immutable`, `@string` and `@wire(string)`
passed and changed nothing but the schema digest. `amountE8 Int @string` generated the same
`amountE8: number` as the field without it, and an `@immutable` that its author read as a protection
left the field writable. Model and view `@@` attributes, procedure attributes and query attributes
were closed in 0.14.1 (GHSA-69g4-xvcm-vm2j); field attributes were the last open position.

**What changed.**

- **A field accepts only the attributes its declaration kind lists**, each in the one spelling its
  readers take. Any other name, another case or a typo is an error that names the attribute, the
  kind and the whole accepted list, with "did you mean" when a name is close. It is the check
  procedures, queries and `@@` attributes already use, so the rules and the wording match.

  | Declaration | Accepts |
  |---|---|
  | `model` | `@id`, `@unique`, `@default(…)`, `@relation(…)`, `@computed`, `@readonly`, `@server_only`, `@version`, `@pii`, `@sensitive`, `@db_enforce`, `@email`, `@uri`, `@iso4217`, `@length(…)`, `@range(…)`, `@regex(…)`, `@rename(from = "…")` |
  | `view` | `@id`, `@server_only`, `@from(Model.field)` |
  | `mixin` | what a `model` accepts except `@id` and `@computed` (a mixin's fields are copied into each model that `@use`s it) |
  | `type` | `@computed`, `@length(…)`, `@range(…)`, `@regex(…)`, `@email`, `@uri`, `@iso4217` |
  | `auth` | none |

- **Each name is checked in its shape too.** `@readonly()`, `@id(…)`, `@unique(x)` and the other
  no-argument names refuse an argument list; `@default`, `@relation`, `@length`, `@range`, `@regex`
  and `@rename` refuse a missing or empty one; text after an attribute (`@readonly,`) or a second
  attribute run into it (`@readonly@unique`) is refused. Most of these were refused already, in
  other words. Two were not, and both were inert: a bare `@default` or `@default()` (the generators
  left the field out of the create input while the migrator emitted no `DEFAULT`), and a bare
  `@relation` on a scalar field.
- **`@allow`, `@deny`, `@pb` and `@custom` keep their own messages**, which say what replaced them,
  and are checked first.
- **The editor completions read the same lists.** Inside a block `cratestack-lsp` offers exactly
  that block's field attributes (it offered five of them and `@allow`, which a field refuses);
  elsewhere it offers every list's names once. `cratestack_parser::field_attribute_names(FieldHost)`
  returns a list.

**Names that were inert on a kind are refused there.** The lists come from the readers, and a name
no reader reads on a kind is not on that kind's list. These parse on 0.15.3 and fail now:

- on a `view` field: `@unique`, `@default`, `@relation`, `@readonly`, `@version`, `@pii`,
  `@sensitive`, `@db_enforce`, `@email`, `@uri`, `@iso4217`, `@length`, `@range`, `@regex`;
- on a `type` field: `@id`, `@unique`, `@relation`, `@readonly`, `@version`, `@pii`, `@sensitive`,
  `@db_enforce`, `@default`, `@from`, and any validator on a list field (`tags String[]
  @length(max: 3)`). The reasons are under "Validators on a `type` field", below;
- on an `auth` field: every attribute (the macros read an auth field's name and type, nothing else);
- on a `model` or `mixin` field: `@from`.

`@server_only`, `@computed` and `@rename` on the kinds that do not read them, and `@id` on a mixin,
were refused already. One name is on a list although no generator reads it there, because the
documentation and the ADR write it there: `@from` on a view field (a documented source annotation).
Its shape and target are checked, below. It is marked in `field_attribute_tables.rs` as a decision
to revisit.

**Validators on a `type` or `model` field now run on everything a client sends — breaking.** This
release found that `@length` was accepted on a `type` field and validated nothing, because only a
model's create and update inputs ran validators. The skyport-billing and vaam schemas put it on
`type`s used as procedure arguments, believing it checked them. Accepting an attribute that does
nothing is the failure this entry closes, so it is enforced instead of tolerated, at every position
a client can put a value:

- **A new public trait, `cratestack::ValidateFields`** (`validate_at(&self, path: &FieldPath<'_>)`
  and a provided `validate()`), with `cratestack::FieldPath`, the position of a value in the request
  body. The macros generate `validate_at` and `validate()` for every `type` and every `model` that
  holds a validator on a field a client fills, directly or through a nested `type` (optional and
  list fields recurse, to any depth, through cycles), and for the `Args` of every procedure that
  takes one. `ProcedureArgs` gains `validate_fields()`, which returns `Ok(())` unless the generated
  `Args` overrides it. The field validators `validate_length`, `validate_range_i64`,
  `validate_email` and the rest now take any `Display` as the field name instead of a `&'static
  str`; every call that passed a string still compiles. A worker that holds one of these values can
  call `value.validate()` without a request.
- **A `type` field accepts the whole validator family**: `@length`, `@range`, `@regex`, `@email`,
  `@uri` and `@iso4217`, with the same scalar rules as a model field (`@length` on `String` or
  `Bytes`, `@range` on `Int` or `Decimal`, the others on `String`).
- **Procedure arguments.** The check runs on every argument that is, or holds, such a `type` or
  `model`, directly, in a list or optionally, nested to any depth. It is the first statement of all
  four generated helpers, `authorize`, `authorize_with_db`, `invoke` and `invoke_with_db`, so no
  choice of helper skips it: REST, RPC unary, RPC batch, MCP and a worker are validated by the same
  code and cannot disagree. The plain `authorize` and `invoke`, which the repository's own tests
  call, validate too. It runs before `@allow`, as a model input's `validate` runs before its create
  policy. An `@isolation` procedure validates once, before it takes a pooled connection or opens
  its transaction, and not again on a retried attempt.
- **A `model` sent as an argument** (`procedure takeUser(args: User)`, or a `User` held by a
  `type`) runs the validators of its stored fields, as `POST /users` does. Before, `name: "x"`
  against `User.name @length(min: 3)` was accepted by the procedure and refused by the create
  route. A `@server_only` field is never validated (it is `#[serde(skip)]` and always holds its
  default, not a client's value), nor is a relation or a `@computed` field; a `@readonly` field a
  client sent is.
- **`?computedParams=`.** The params `type` of a model's `@computed` field is client input. When it
  holds a validator, its value is decoded and validated before any database read, over REST (get and
  list) and RPC (unary and batch): `width Int? @range(min: 1, max: 4000)` with `computedParams=
  {"proxyUrl":{"width":999999}}` was `200` with the resolver run, and is now `422`
  `field 'computedParams.proxyUrl.width' exceeds maximum 4000`.
- **A request that used to pass with an invalid argument now fails.** The answer is the one a
  failed model validator gives: `422` with `VALIDATION_ERROR` over REST, `invalid_argument` over
  RPC (an error frame inside `/rpc/batch`), and the message names the field by its path in the
  request body and never echoes the value: `field 'args.owner.tags[1].label' length 9 exceeds
  maximum 8`.
- **A validator on a `type` that no client input reaches is refused.** A `type` that a procedure
  only returns is built by the server, so its validators would never run: `@length` on one passed
  `cratestack check` and the invalid value was returned with `200`. `check` now refuses it, naming
  the `type` and saying that validators run only on procedure arguments and `@computed` params. A
  `type` used both as an argument and as a return is reached and keeps them; so is one nested in an
  argument, and the params `type` of a `model`'s `@computed` field. The params `type` of a `type`'s
  own `@computed` field is not: no params travel on a procedure output. Generated clients (Rust,
  TypeScript, Dart) do not validate before sending, as they do not for model inputs; the server
  answers.
- **`@db_enforce` is refused where it emits nothing.** It turns `@range`, `@length` or `@iso4217`
  on the same field into a database `CHECK`. `email String @email @db_enforce` and a bare `x String
  @db_enforce` passed `check` and `migrate diff` emitted no constraint for either. A `model` or
  `mixin` field that carries `@db_enforce` without one of those three validators is now an error
  that names them. `@db_enforce` beside an eligible validator and an application-only one
  (`@email @length(max: 80) @db_enforce`) is accepted, as before.
- **`@from(Model.field)` on a view field is checked.** `@from(!!!not a path)` and `@from(Nope.nothing)`
  passed `check`. It must now be `Model.field`, two identifiers and one dot, and name a model and a
  field the schema declares; the messages list the models, or the fields of the model, to choose
  from. No generator reads it, so this is the whole of what it means. The 11 uses in this
  repository still parse.
- Return values are not validated: the server produced them.
- `@default` on a `type` field is refused. It never did anything there: a `type` is decoded as
  the client sent it, so a missing field fails to decode and no default is applied
  (`cratestack-api/tests/contract_roundtrip.rs`), where a model's create input leaves the field
  out. Make the field optional (`level Int?`) or delete the attribute.
- `@db_enforce` on a `type` field is refused: a `type` has no table, so there is no `CHECK` to
  add. The validator itself still runs on the argument.
- A validator on a list field (`tags String[] @length(max: 3)`) is refused: it would have to mean
  the list or each element and the generated check does neither. Declare a `type` whose field
  carries the validator and take a list of it (`tags Tag[]`), which checks each element.

**Migration for the new enforcement.** For each caller that now gets `422`, fix the caller: the
argument was invalid and the server had been accepting it. If the rule was never meant, delete the
attribute. The `@length` attributes that start enforcing in the downstream schemas found: 2 fields
in skyport-billing (`ProjectRef.project_id`, `UsageWindow.project_id`, `min: 1, max: 64`), 3 in the
vaam p2p schemas (`PublishPairingSlotArgs`: `payload`, `writerPubkey`, `signature`, in three
copies), and 7 in vaam mobile-v3's WhatsApp and assistant arguments. No schema found writes
`@default`, `@db_enforce` or a validator on a list on a `type` field. Among the 65 downstream
schemas that parse, none writes a validator on a `type` that no client input reaches or a
`@db_enforce` with nothing to enforce (`check` accepts them all), and a text scan found no
procedure that takes a `model` with a validator directly as an argument; a `model` held inside a
`type` argument was not scanned.

**Migration.**

- `cratestack check` over every `.cstack` tracked in this repository gives the same result before
  and after for the 287 files that were there before this change: 279 parse, and the 8 fixtures
  that are refused on purpose are refused with the same messages (289, 281 and 8 with the two
  fixtures this change adds). One fixture pair was rewritten earlier in this release: it wrote
  `@default(1)` on a `type` field to prove the contract classifier refuses an added required
  field, and now writes the field without it (`contract_roundtrip_required_{old,new}.cstack`).
  `cratestack-parser`'s `tests/committed_schemas.rs` walks the tree and keeps it that way; it
  holds no file count, so a new fixture needs no edit.
- Of 75 distinct downstream schemas found outside this repository, 68 parse on 0.15.3 and 65 parse
  now. None uses a name outside the 19 above. Three fail that parsed. One is a demo whose `auth`
  block carries `@id`, `@unique` and `@default`, all inert there. Two are the same vaam mobile-v3
  `schemas/vaam.cstack` (the checkout and a worktree of it): the view `VendorSettlement` writes
  `verificationStatus VerificationStatus @from(Vendor.verificationStatus)`, and `Vendor` has no such
  field; the column is `VendorStanding.verificationStatus`, which the view's SQL reads. Change the
  annotation to `@from(VendorStanding.verificationStatus)`. The other seven do not parse on 0.15.3
  either (the blank line a procedure's attributes need; one is not `.cstack` syntax at all). The
  skyport-billing, vpay and tenant-provisioner schemas still pass.
- An attribute that was silently inert now fails `cratestack check`, underlined, and has to be
  deleted: it did nothing. Do not swap it for the nearest accepted name unless you want that
  behaviour (`@immutable` meant `@readonly`; `@string` on an `Int` is the case ADR 0019 answers with
  `BigInt`).

### `BigInt`: an exact 64-bit integer on every codec and client (ADR 0019 D2, D3), additive

Part of ADR 0019, after the closed-attribute entry above. `BigInt` is a built-in scalar beside `Int`,
valid wherever `Int` is: a model, view, mixin or `type` field, a procedure argument or return, a
`query` parameter, `@version`, `@range`, a numeric `@default`, a policy literal, a find-many filter
and an MCP resource key. It exists because a JSON number past 2^53 is rounded to an IEEE double by
every JavaScript and dart2js consumer without an error: `JSON.parse('{"amountE8":9007199254740993}')`
gives `9007199254740992`, typed `number`. A `BigInt` never travels as a number.

**`Int` does not change in this release.** The cutover that makes `Int` a 32-bit integer (PR C of
the ADR: `Int` to `i32` and `INTEGER`, the `cratestack upgrade int-to-bigint` codemod, snapshot
format 3, digest domains `v2`) has not landed. Until it does, `Int` is still an `i64`, still
`BIGINT`, and still a JSON number, and a schema that does not declare a `BigInt` generates what it
generated before, apart from the behaviour changes listed at the end.

**The Rust type.** `cratestack::BigInt`, in `cratestack-core` and re-exported by the facades, is a
`Copy` newtype over `i64`: `new` and `get`, `MIN` and `MAX`, `From<i64>`, `From<BigInt> for i64`,
`Display`, `FromStr`, `Ord`, `Hash`, `Default`, and `checked_add`, `checked_sub` and `checked_mul`
returning `Option<BigInt>`. There are no operator impls and no `Deref`, so a call site that still
expects an `i64` is a compile error rather than a silent precision loss. It is 64-bit, not
arbitrary precision (`num_bigint::BigInt` is a different type). Generated models, inputs, wire
types, procedure arguments and returns, and the Rust client use it, and `<Model>Where` gains the
`BigInt` filters (`eq`, `ne`, `lt`, `lte`, `gt`, `gte`, `in`).

- **Two optional features on `cratestack-core`, `sqlx-postgres` and `rusqlite`,** carry the driver
  impls (`Type`, `Encode`, `Decode` and `PgHasArrayType` for `INT8`; `ToSql` and `FromSql` for an
  SQLite integer), so a `BigInt @id` or foreign key meets the generic `PK: Type<Postgres> +
  Encode<Postgres>` bounds of the generated delegates. The orphan rule puts them in `cratestack-core`.
  `cratestack-sqlx` turns on the first and `cratestack-rusqlite` the second; nothing else does, so the
  four facades stay disjoint (`cratestack-api` and `cratestack-client` have no sqlx in `cargo tree`,
  `cratestack-pg` has no `libsqlite3-sys`).

**The wire form.** A `BigInt` is a canonical decimal string on every codec: `0`, or an optional `-`,
a non-zero digit and at most 18 more digits, inside `i64`. On JSON it is a JSON string; on CBOR it is
a text string (major type 3), the same bytes, never an integer or a bignum tag (tags 2 and 3).
`i64::MAX` is the initial byte `0x73` and its 19 digits, 20 bytes where a CBOR integer takes 9. One
form on both codecs is what lets the value survive `serde_json::Value` (the `/rpc/batch` frames) on
its way to CBOR, the Dart codec's JSON-text boundary, and both JS bridges, which disagree about
large integers.

- **Refused on both codecs:** a JSON number, a CBOR integer (major type 0 or 1), a CBOR bignum,
  `+5`, `007`, `-0`, `" 1"`, and anything outside `i64`, on a request body, a query-string filter
  and `?computedParams=`. A number is refused because a value above 2^53 may already have been
  rounded by the JavaScript that produced it, and the server cannot tell. This is the rule `Decimal`
  already follows.
- **Codec decode errors name the field.** `JsonCodec` and `CborCodec` decode through
  `serde_path_to_error`, so `CratestackError::Codec`'s `detail()` reads `failed to decode JSON body:
  amountE8: ...` (`CBOR` for the other codec), with the whole path for a nested field. The public
  message stays generic; the path reaches operators through `detail()` only. It applies to every
  field type, not only `BigInt`.
- Not changed by this entry: the CBOR codec still ignores bytes after the first item
  (cratestack#1153), as before.

**Storage and tooling.**

- **SQL.** Postgres `BIGINT` (bound as `INT8`); SQLite an integer, as `Int`. `SqlValue` gains
  `BigInt` and `NullBigInt`. `@version` and `@range` accept a `BigInt` (`@range ... @db_enforce`
  emits the `CHECK`; bounds parse as `i64`), the `ETag` of a `BigInt @version` round-trips above
  2^53, and a numeric `@default` on a `BigInt` must fit `i64`.
- **`cratestack-migrate`** emits `BIGINT` for `BigInt` and now fails a test if any built-in scalar
  falls through to the `TEXT` default. Introspection still maps `int8` to `Int`; that flips with PR C.
  Until then, editing a field from `Int` to `BigInt` makes `migrate diff` emit `ALTER COLUMN ... TYPE
  BIGINT` on a column that already is one (classified `Lossy`, so it needs `--allow-destructive`);
  it changes no data.
- **Studio** binds a canonical `BigInt` string as an integer on Postgres and SQLite, enforces
  `@range` on it, and copies Rust keys as `cratestack::BigInt`. **WireMock** stubs quote `BigInt`
  values, ids and versions.
- **JSON Schema** describes a `BigInt` as `{"type":"string","pattern":"^(0|-?[1-9][0-9]{0,18})$"}`
  in every arity, never `integer`; the `i64` bound is enforced by the server only. **MCP** tools take
  and return a `BigInt` through the same string, and a `BigInt` can key an MCP resource
  (`cratestack://ledger/notes/9007199254740993`); every non-canonical spelling answers like a missing
  row.
- The VS Code grammar gains `BigInt`, and the four built-ins it already lacked (`Decimal`, `Vector`,
  `Geography`, `Geometry`). A user `type`, `model` or `enum` named `BigInt` is now a duplicate-name
  error; none exists in this repository or in the downstream schemas we could find.

**TypeScript.** A `BigInt` is a `bigint`, with `BigIntFilter` (`ComparableFilter<bigint>`).

- **Revival is strict.** A response revives only a canonical decimal string inside `i64`, and a
  number, a non-canonical string or a value outside `i64` at a `BigInt` key throws a `TypeError`
  naming the field, because a number there means a server from before `BigInt` whose value may
  already be rounded. It covers model fields, `BigInt[]`, bare procedure returns and `type`s.
- **Every `bigint` is stringified before it reaches a codec,** on every path the generated client
  owns: REST bodies and query values, RPC unary, batch and stream inputs, `computedParams`, the
  native `@cratestack/cbor-node` and `@cratestack/cbor-web` wrapper, and `@cratestack/link-batch`.
  This is required, not cosmetic: `JSON.stringify` throws on a `bigint`, and the CBOR bridges would
  write a raw `bigint` as a CBOR integer, which the server refuses. A custom `options.codec` is not
  wrapped; encode with `encodeWireFields` first.
- **Query keys do not throw.** The generated TanStack `cratestackQueryKeys` and
  `@cratestack/adapter-tanstack-query`'s `rpcQueryKey` store a `bigint` as its string, so
  `2n ** 53n` and `2n ** 53n + 1n` are two keys. RTK Query tags a `BigInt` key by its decimal string
  and serialises a `bigint` argument itself. SWR's `stableHash` already renders a `bigint` as its
  digits. A refine record whose id is a `bigint` works at runtime (see the follow-ups in
  `ROADMAP.md`).
- RTK's development-only serializability check does not know `bigint`; the generated README and the
  doc comment on `createCratestackRtkApi` show the `serializableCheck` option that tells it.

**Dart.** A `BigInt` is `dart:core`'s `BigInt`, exact on the VM, dart2js and dart2wasm, with a
`BigIntFilter`.

- Decode goes through a generated `cratestackDecodeBigInt(value, 'Owner.field')`: the type and the
  canonical grammar are checked first, then `BigInt.parse`, and a `FormatException` names the field.
  There is no `i64` range check in the client; the server refuses a value outside `i64`.
- Encode writes `toString()`. **RPC `get`, `update` and `delete` send a `BigInt` key as a string**
  (`{'id': id.toString()}`), as does the Riverpod preset, because a bare `BigInt` is not JSON.
- Proven through pure `package:cbor` and the native `cratestack_cbor` codec on the Dart VM, and on
  dart2js and dart2wasm; `just verify-dart` generates and analyses the `bigint_scalar` and
  `bigint_scalar_rpc` fixtures.

**Policies fail closed.** Adding a scalar showed that a negated policy could pass for a value the
evaluator could not compare. A `BigInt` procedure argument was a `Null` policy value, a `BigInt`
column compared with an integer claim fell through a `_ => false` arm, and a derived `==` called
`BigInt(7)` and `Int(7)` different, so `!=` and `not in` passed. Comparisons are now three-valued
(equal, different, undecidable):

- `!=` and `not in` pass **only on a decided difference**, and so do `==` and `in` on a decided
  equality. An undecidable pair satisfies neither, which is what SQL does with a `NULL`, and a
  `@deny` on it fires. This is `cratestack-sqlx`'s `query/support/comparison.rs` for the create
  path and `auth().x` literals, and `cratestack-policy` for procedure policies.
- **A string auth claim in a numeric comparison denies** (`==`, `!=`, `in`, `not in`, ordering). A
  predicate carries no column type, so the evaluator cannot tell a `BigInt` string from a `String`
  one, and Postgres has no `bigint = text` operator; reading the string as a number would make the
  same claim pass in a procedure and fail in a model. A `BigInt` claim must be a JSON integer in a
  policy comparison. `@default(auth().x)` also accepts the canonical string. Coercing it in policies
  is left for a follow-up.
- **Create-time policy evaluation is three-valued** (Kleene `and` and `or`). An `@allow` grants only
  on a decided true. A `@deny` fires on anything but a decided false, so it fires on an undecidable
  comparison, such as a `BigInt` column against a string or boolean claim. On read, update and
  delete, a `@deny` on `auth().x <op> <literal>` whose claim is undecidable renders `NULL` instead
  of `FALSE`, so it fires there too.
- The model pairs that existed before `BigInt` keep their old answers (derived equality), so a
  `NULL` `Int?` column against a claim still satisfies a create-path `!=`, where SQL would deny.
  And an absent or unbindable claim (null, float, bytes, list, map) still makes a column comparison
  false on create, read, update and delete, so `@deny(owner != auth().accountId)` stays silent for a
  caller whose claim is null. Neither is unified yet; see `ROADMAP.md`.

**Behaviour changes for a schema that does not use `BigInt`.**

- **The RTK floor rises from `^2.0.0` to `^2.2.7`** for a client generated with `--rtk`. Two facts
  set it. RTK Query's default `serializeQueryArgs` throws on a `bigint` before 2.2.4, which would
  break every hook that takes a `BigInt` id (measured on the published tarballs). And the generated
  `rtk-api.ts` does not build with `declaration: true` before 2.2.7 (`TS2527`, an inaccessible
  `unique symbol`), so the old floor could not build at its own lowest version; `npm install` takes
  the newest 2.x, which hid it. Regenerate the client and raise the dependency. `packages/cratestack-adapter-rtk` still declares `^2.0.0`.
- **`SqlValue` gains `BigInt` and `NullBigInt`, and `CreateDefaultType` gains `BigInt`.** An
  exhaustive `match` on either outside this repository stops compiling; add the arm.
- **`auth().x != <int>` with a wrong-typed claim now denies.** A `"7"` claim used to satisfy
  `auth().tenantId != 7`, because a string is not equal to an integer. It satisfies neither `==` nor
  `!=` now. In a model policy any claim whose type does not match the literal is undecidable; in a
  procedure policy only an integer against a string is (in either order), and a `Bool`, `Float` or
  `Null` operand still passes `!=` (a known gap, see `ROADMAP.md`). Check any `!=` or `not in`
  policy fed by a claim your identity provider may issue as a string.
- **A pushed-down policy renders a string claim as `$N::text`** (`col = $1::text`,
  `col != $1::text`), where it was a bare `$1`. sqlx caches a prepared statement by its SQL text, so
  an integer claim and a later string claim shared one statement and the string's bytes were read as
  a binary `int8`: an 8-byte claim `"12345678"` was read as the integer `0x3132333435363738`, and
  `!=` admitted every row (measured against Postgres). Each claim type has its own statement text now. A
  string claim compared with a non-text column is an `operator does not exist` error, which is the
  intended denial.
- **A generated TypeScript REST request body, and an object-valued query entry such as
  `computedParams`, no longer turns a `Decimal` into an object.** The walk that rewrites `Uint8Array`
  rebuilt a `Decimal` instance field by field; it is now its decimal string, as on RPC.
- An unhandled scalar in the `@range` validator generator is a compile error instead of a silent
  no-op, and the "every built-in scalar" guard tests iterate the parser's list, so the next scalar
  cannot be added to the parser alone.

**What to run.** Nothing, for a schema that does not use `BigInt`, beyond regenerating clients to
pick up the RTK floor. To use it, write `BigInt` where a column needs more than 2^53 and regenerate
every client and rebuild every server together: a client from before this release has no `bigint`.
The `Int` fields of an existing schema are not touched; the codemod that converts them belongs to the
cutover.

Covered by `cratestack-core`'s `BigInt` unit tests and the `bigint_codec` suites of both codec crates;
`cratestack-pg`'s `bigint_end_to_end`, `bigint_end_to_end_rpc`, `bigint_policies` and
`bigint_wire_shapes` (REST and RPC, unary and batch, JSON and CBOR, at `i64::MAX`, `i64::MIN` and
`2^53 + 1`, on a real Postgres); `cratestack-sqlite`'s `bigint_round_trip`; the TypeScript
`bigint_round_trip` and `bigint_query_keys` suites; and the Dart `bigint_round_trip` harness. The
end-to-end suites found two defects that predate `BigInt` and are not fixed here: the migrate emitter
copies `@default(auth().x)` into the column as `DEFAULT auth().x` (invalid SQL, SQLSTATE 42601, for
any scalar), and a foreign-key violation (SQLSTATE 23503) answers `500`, for an `Int` key as much as
a `BigInt` one. Both are listed in `ROADMAP.md`.
### Dart clients can seal and open COSE through cratestack_cbor (#1151, #1026)

A Dart or Flutter app can now call a server behind the COSE envelope layer (ADR 0006). The new
`package:cratestack_cbor/cose.dart` seals a request and opens a response with `cratestack-cose`, the
one Rust implementation, reached through the same backends as the CBOR codec: `flutter_rust_bridge`
on native platforms, the `cratestack-cbor-wasm` build on the web. There is no Dart reimplementation
of COSE, the canonical query or the AAD, and no crypto in the package's `lib/`. A codec-only app
imports nothing new.

```dart
final envelope = await ClientEnvelope.create(
  signer: Ed25519Signer.fromSeed(seed),          // or HmacSigner(CoseAlg.hmac256x64, secret)
  serverKeys: [CoseServerKey.ed25519(serverPublicKey)],
  audience: 'payments',
);
final sealed = await envelope.sealRequest(cborPayload, binding);
final opened = await envelope.openResponse(body, binding: binding, sealedRequest: sealed, status: 200);
```

- `cratestack-cose` gains `CallBinding`, the owned inputs of one call (`audience`, `method`, `route`,
  `path_params`, `query`, `contract_sha`, `Idempotency-Key`, `If-Match`), with `request()` and
  `response(sealed_request, status)` building the `Binding`, and `contract_header_value`. Both glues
  map their bridge types into it, so the canonical query (an empty one binds as `null`) and the AAD
  inputs are not written a third time.
- `cratestack-client-flutter` gets a `cose` feature (`frb-glue` implies it; default builds stay
  crypto-free): the opaque `FlutterClientEnvelope`, built on `CoseEnvelope::client`, with `hmac` and
  `ed25519_seed` constructors, `seal_request`, `open_response` and `mode`, `media_type`, `kid`
  getters. `FlutterCoseError` is a kind and a message, not an enum with fields, because
  `flutter_rust_bridge` would turn the latter into a `freezed` class; every failed verification is the
  same `Rejected`, with no detail.
- `cratestack-cbor-wasm` gets an off-by-default `cose` feature with a `ClientEnvelope` class whose
  `sealRequest` and `openResponse` return Promises and whose errors are `{ code, message }` objects.
  `@cratestack/cbor-web` is built without it and stays codec-only.
- `cratestack-api` gets the `cose_roundtrip_server` example (the same `echo` procedure over REST and
  `transport rpc`, behind the envelope layer), which the Dart package's live test spawns.
- Only `Required` mode, like the Rust client. The signers of this release hold their key in memory
  (an HMAC secret, an Ed25519 seed); a key in the Android Keystore or the Secure Enclave is the
  callback signer of a follow-up. ESP256 is verified (a server may sign with it) but there is no
  in-memory ESP256 signer.
- The vendored artifacts of `cratestack_cbor` now carry `cratestack-cose`: the stripped Linux x86_64
  library grows from 956,096 to 1,417,784 bytes and the web `.wasm` from 130,810 to 403,503 bytes
  (gzipped 48,667 to 168,114). `.ci/affected-components.py` now counts the `cose` feature edge of
  `cratestack-client-flutter` and `cratestack-cbor-wasm` (and no other optional edge), so a change to
  `cratestack-cose` alone now sets the `cbor`, `dart` and `ts` components, the three that list those bridge
  crates as roots. No other crate's result changes.
### Signed transport carries non-CBOR payloads, negotiated and bound in the AAD; CBOR stays the default (#1168)

The COSE envelope's inner payload was fixed to CBOR on both sides, so a service whose public payloads are
not CBOR (a Stripe-shaped API: form-encoded requests, JSON responses) could not move to signed requests
without changing them. The payload type is already bound once in the AAD (element 8, `payload_type`),
never in a COSE header, so only *which string* goes in is now negotiable. **No binding-version change, no
COSE header change, and a request that names no type is bound and opened with 0.15.3's bytes, AAD and body
(a golden-bytes test pins the CBOR AAD)**; a response gains one header, `Cratestack-Payload-Type`, which a
0.15.3 client ignores.

- Two unbound selector headers, the same pattern as `Cratestack-Contract`: `Cratestack-Payload-Type` (the
  type of the sealed request) and `Cratestack-Payload-Accept` (the response types the client reads, in
  order, `", "`-joined). Absent means `application/cbor`. A type is a lowercase `type/subtype` of token
  characters with no parameters or wildcards (`cratestack_core::parse_payload_type`,
  `parse_payload_accept`, `is_sealable_payload_type`).
- A request binding names the request payload's type; a **response binding names the response's own
  type**, and the server echoes it in `Cratestack-Payload-Type`. A header that lies about a request fails
  the signature (the coarse `401`); a lying echo fails the client's verification.
- A layer opts in with `EnvelopeLayerBuilder::payload_media_types(request, response)` (CBOR only by
  default). An op allows that set intersected with the types its route declares: both
  `RestBindingResolver` (the descriptor's `capabilities.request_types` / `response_types`) and
  `RpcBindingResolver` fill `ResolvedRoute::with_payload_types`; a custom resolver that sets none does not
  narrow. `/rpc/batch` stays CBOR. `build()` refuses `application/cose*`, `application/cbor-seq`,
  `text/event-stream`, `multipart/*`, anything outside the grammar, an empty request set, and a response set
  without CBOR or JSON (the layer's own errors are sealed in one of them).
- New refusals, all unsigned and made before any key lookup or nonce: a repeated or malformed selector is a
  `400`, a request type the op does not accept a `415` (`payload_type_unsupported`), and no acceptable
  response type a `406` (`payload_type_not_acceptable`). A handler's success in a type the request did not
  negotiate is a sealed `500` (it was already one for a non-CBOR success); its **error** in such a type is
  re-encoded in the transport's error shape, in the client's first choice of CBOR or JSON, and sealed. The
  layer's own sealed errors use the same choice instead of forcing CBOR.
- `cratestack-client-rust`: `with_envelope` accepts any codec whose types can be sealed (it used to refuse
  everything but CBOR, so a `JsonCodec` client can now take an envelope). A CBOR codec sends neither header;
  any other sends `Cratestack-Payload-Type: <CONTENT_TYPE>` and `Cratestack-Payload-Accept:
  <payload_accept()>`. `HttpClientCodec::payload_accept` is a **provided** method (default: the codec's
  `CONTENT_TYPE`), so an asymmetric codec (form in, JSON out) overrides it. A response sealed under a type the
  call did not ask for is the new `EnvelopeError::UnexpectedPayloadType { got }` and is never opened or decoded
  (`EnvelopeError` is `#[non_exhaustive]`). A sealed `/rpc/batch` over a non-CBOR codec is `BadInput`, never
  sent.

- A request that carries no payload is never refused over its type. The generated model reads and deletes
  (`list_get`, `detail_get`, `detail_delete`) declare `request_types: &[]`, which means "no constraint"
  everywhere else; an empty list is read that way here, and a `GET`, `HEAD` or `DELETE` is checked for its
  payload's type once opened, only if the payload is not empty (a sealed `415`, before the handler). An empty
  payload's type is bound as sent and not checked, so a 0.15.3 client's signed REST reads work, and a form or
  JSON client's bodiless call does not have to be declared on its route.
- A handler's response labelled with a `charset` other than UTF-8 is not sealed as the negotiated type (a
  sealed `500`): the type carries no parameters and clients decode it as UTF-8.
- A retry under the same `Idempotency-Key` must repeat its `Cratestack-Payload-Accept`; a response stored in a
  type the retry did not negotiate is a sealed `500`, never sent.

Additive: 0.15.3 clients and servers interoperate unchanged (a server that does not call
`payload_media_types` answers a request naming a foreign type `415` instead of `401`, and sends one new
response header). REST and RPC change together; Dart and TypeScript have no sealing client, so nothing
changes there.

### Seal a call over your own HTTP client; an Ed25519 external signer (#1168)

`request_sealed` assembled the binding and sealed the request privately, so a caller that does its own HTTP
(a Node SDK over wasm, a stripe-node adapter, a Rust SDK with its own transport) had to copy that into its own
repository. It is public now, and the generated clients run on it, so there is one sealing path:

- `ClientEnvelope::seal_call(SealCall::new(method, route, contract_sha).payload(bytes, type).accept(..)...)`
  returns a `SealedCall { body, headers, pending }`: the COSE body, every header the seal depends on
  (`Content-Type`, `Accept`, `Cratestack-Contract`, the payload-type selectors when not the CBOR default, the
  bound `Idempotency-Key` / `If-Match`) and a `PendingResponse`.
- `PendingResponse::open(status, &headers, body)` verifies the answer against the request and returns an
  `OpenedResponse { payload_type, body }`; an unsealed answer is `EnvelopeError::Unsigned`, a type the call
  did not ask for `UnexpectedPayloadType`, a failed verification `Unverified`.
- `cratestack_cose::ExternalSigner::ed25519(&public_key, sign)` beside `esp256`: an Ed25519 key behind a
  callback (a Node `KeyObject` that cannot be exported, a KMS) signs the to-be-signed bytes and returns the
  64-byte signature. The signature is verified under the declared public key on every call (ESP256 as the
  envelope will send it, low `s`), so a callback signing with another key is a local error instead of a
  coarse `401` at the peer.

Additive. Transport parity does not apply to a client-side sealing helper that takes the route as given.

### `RegistryVerifierResolver`: signed-transport keys that can be registered and revoked at run time (#1149)

`StaticVerifierResolver` is fixed at construction (`with_key` consumes the resolver), and the `auth`
feature's `DeviceKeyResolver` is Ed25519 only, so a server that enrols devices after start-up had to
write its own `CoseVerifierResolver`. `cratestack_cose::RegistryVerifierResolver` is that resolver,
thread-safe and shared as an `Arc`, for every key the verifier accepts (Ed25519, ESP256 and both HMAC
algorithms):

- `register(key)` returns the `kid` (the first 8 bytes of the key's RFC 9679 thumbprint, computed from
  the key). Registering a key that is already present changes nothing and succeeds.
- `revoke(kid)` removes every key filed under that `kid` and returns how many: both algorithms of one
  HMAC secret, and any unrelated key whose 8-byte `kid` collides. To revoke one device, use
  `revoke_key(&key)`, which removes exactly that key.
- `with_max_keys(n)` bounds the number of keys; a new key past it is a `Conflict` and a repeat is not.
- A `register` or `revoke` is atomic with respect to `resolve`; a request whose `resolve` already
  returned a key still finishes with it. An unknown `kid` is `Ok(vec![])`, so a revoked and a never
  registered key give the same unsigned `401`.

Additive: no existing type, trait or wire format changes. The registry is per process; replicas each
need the same registrations. Transport parity does not apply (key lookup is below both transports).

### The facades re-export `CborCodec` and `JsonCodec` at the root (#1147)

`cratestack-api`, `cratestack-pg`, `cratestack-sqlite` and `cratestack-client` now re-export the wire
codecs at the crate root: `cratestack::CborCodec`, and `cratestack::JsonCodec` behind the default
`codec-json` feature. They were already reachable as `cratestack::client_rust::CborCodec`, which is why
nothing was missing in capability, but nothing pointed there, so a `db = None` server that needed a codec
for `envelope_layer`, `rpc_router` or `CratestackClient::new` added `cratestack-codec-cbor` as a direct
dependency (as the fespalier full-stack COSE example did). It no longer has to. They are the same types as
before, so this is purely additive. The client facade stays axum-free: a codec pulls in nothing new.

Not changed here: generated code still derives with a bare `serde::Serialize`, which the derive resolves
in the consumer's own crate, so a schema crate still lists `serde` directly even though the facades
re-export it. Routing that through `::cratestack::serde` (with `#[serde(crate = ...)]` on every derive)
is a larger change, tracked as a follow-up.

### A slow npm registry can no longer skip the `@cratestack/cbor` publish (#1134)

On the v0.15.1 release the npm registry was slow to show the freshly published `@cratestack/cbor-node`
family. The 6-minute "is it visible yet" step inside `publish-npm-cbor-node` timed out, failing that
job, and `publish-npm-cbor` (which `needs:` it) was skipped, so `@cratestack/cbor` 0.15.1 was not
published until someone re-ran the failed jobs. Nothing about the publish itself had failed.

The registry check is now its own job, `verify-npm-cbor-node`, that nothing depends on. It records
which names were published, then polls for up to 45 minutes with backoff, and still goes red if the
packages never appear. A slow registry now costs a red verification job, never a skipped publish.
Publishing was already idempotent (`npm-publish.sh` treats "previously published" as success), so
re-running a release stays safe. CI-only change; no published-package behaviour changes.

## 0.15.3 (2026-09-30)

### Version-only release: 0.15.2's content, republished (#1133)

0.15.3 changes no source. The only commit between `v0.15.2` and `v0.15.3` is the workspace version
bump (#1133), which moves every Rust crate, npm package, Dart package and lockfile to 0.15.3 and adds
the per-package changelog stubs for the Dart packages. Everything described under 0.15.2 below, the
op-contract digest binding and binding version 2 included, is what 0.15.3 ships, unchanged.

## 0.15.2 (2026-09-30)

### BREAKING: signed transport binds the called op's contract digest, binding version 2 (#1123, #1030)

A signed message used to bind `schema_sha`, the digest of the whole schema IR, so
any schema edit (a policy, an `@@index`, a view's SQL, a new procedure) refused
every signed client built before it with an unsigned `401` that looked like a
revoked key. Binding version 2 binds `contract_sha` instead: the digest of the
op being called (`cratestack_core::op_contract_digest`), which moves only when
that op's wire shape does. Server-only edits and edits to other ops leave every
older client working; a wire-shape edit makes that op, and only that op, answer
the **unsigned `426 contract_unsupported`** (`CONTRACT_UNSUPPORTED` on REST),
which the client surfaces as `EnvelopeError::ContractUnsupported { op }`
(`envelope_contract_unsupported`; unsigned, so a hint and never proof). The
client reads the `426` body for its code alone and maps only
`contract_unsupported` / `CONTRACT_UNSUPPORTED` to it; any other unsigned `426`
(a proxy's) stays `EnvelopeError::Unsigned`. The `426` is deliberately sent
without `Upgrade` (connection-specific, forbidden on HTTP/2, stripped by
proxies, and no protocol token names an op contract). On REST `op` is
`"METHOD /template"`.

**Wire.** `BINDING_VERSION` is `2`; AAD element 7 is `contract_sha` in the
position `schema_sha` held, so the array lengths (9 and 12) are unchanged, and
the version number is the domain separation. **A version 2 verifier refuses
version 1**, with no opt-in: clients and servers must be upgraded together
(the flag day). The AAD is still never sent. The client names the digest it
used in a new **unbound** header, `Cratestack-Contract: <first 8 bytes of the
digest, unpadded base64url>` (`ContractSelector`), which only selects among the
digests the server already accepts for the op; the signature covers all 32
bytes, so a lie is a `401`. A selector that names no accepted digest is the
unsigned `426`, answered before any key lookup (an unsigned, nonce-bound request
whose well-formed selector names nothing gets the same `426`). Without the header the layer
tries the op's accepted digests newest first, at most
`EnvelopeLayerBuilder::max_contract_trials` (default 4); a failed trial burns no
nonce. The response is sealed under the digest the request opened under. A
signed `/rpc/batch` binds the whole-contract `client_contract_digest` for now
(the `batch` row), so any client-facing change refuses it; per-frame digests are
a follow-up. The whole-IR `SCHEMA_SHA256(_BYTES)` stays, for the warn-only
`x-cratestack-schema-sha` drift header, and leaves the AAD.

**Breaking API.**

- `cratestack_core::Binding::schema_sha` is now `contract_sha`.
- `EnvelopeLayer::builder(envelope, audience, contracts)` takes
  `AcceptedContracts` (the generated `ACCEPTED_CONTRACTS`) where it took a
  `[u8; 32]`; the generated `envelope_layer(envelope, policy, audience)` is
  unchanged for callers. New: `max_contract_trials`,
  `ResolvedRoute::with_contract_key`, `DEFAULT_MAX_CONTRACT_TRIALS`. A signed
  (or nonce-bound) request to a route with no row in the table is a logged
  `500`: the layer cannot tell which shape it was sealed under.
- `CratestackClient::with_schema_sha_bytes` is replaced by
  `with_contracts(OP_CONTRACTS)` (what the generated `Client::new` calls) and
  `with_contract_sha([u8; 32])` (one digest for every call); a call to an op the
  table lacks fails with `BadInput` and is never sent.
  `RuntimeHandle::with_envelope(config, envelope, contracts)` takes
  `OpContracts` where it took `&'static [u8; 32]`.
- Every `include_*_schema!` module also emits `OP_CONTRACTS` (per op key, plus
  `batch` for `transport rpc`), `CLIENT_CONTRACT_SHA256(_BYTES)`, and, the server
  module, `ACCEPTED_CONTRACTS`: per op, the digests a request may bind (the
  current one, plus the locked compatible ones when the server names a
  `contracts =` lock).
- New in `cratestack_core`: `ContractSelector`, `CONTRACT_HEADER`,
  `CONTRACT_UNSUPPORTED_CODE`, `CONTRACT_UNSUPPORTED_REST_CODE`, `OpContracts`, `AcceptedContracts`,
  `BATCH_CONTRACT_KEY`, `bound_contracts`, `find_contract`.

The shared vectors are regenerated at version 2 (`binding.contract_sha`
replaces `binding.schema_sha`) with the negatives `neg-binding-v1`,
`neg-contract-sha` and `neg-contract-cross-op`; any non-Rust implementation must
update with them. `cratestack-axum` and the clients need no schema change.

### The compatible-contract lock: a server keeps accepting older signed clients (#1123, #1030) — additive

Binding version 2 already keeps a client working across every edit that leaves
its op's wire shape alone. This finishes EXT-14 for the edits that do change a
shape but stay *compatible* with it (an optional field added to a model or an
args type): the server can keep accepting the contract an installed app was
built against.

**The lock** is a committed JSON file next to the schema, made and kept by the
CLI. `contracts` holds each distinct op contract once, under its own digest (the
canonical JSON `cratestack contract print` shows); `generations` (oldest first)
records, per locked moment, the client contract digest, a `locked_at` date, a
free-text `note` and each op's digest then:

```json
{ "format": 1, "domain": "cratestack/op-contract/v1",
  "contracts": { "<op digest hex>": { "...canonical op contract..." } },
  "generations": [ { "client_contract": "<hex>", "locked_at": "2026-10-02",
                     "note": "store 1.4.7", "ops": { "procedure.placeOrder": "<op digest hex>" } } ] }
```

`include_server_schema!("s.cstack", db = Postgres, contracts = "s.contracts.lock")`
(the argument may come before or after `decimal`) reads it at compile time,
tracks it with `include_bytes!`, recomputes every stored contract's digest (a
hand edit is a compile error) and emits `ACCEPTED_CONTRACTS` as
`[current, ...locked, newest first]` per op. Every locked contract of an op the
schema still has is judged by `cratestack_core::classify(old, new)`, a
conservative classifier: anything it does not recognise is `Breaking`, and **an
incompatible locked entry is a compile error naming the op and the reason**.
Shipping a breaking change to one op is then deliberate:
`cratestack contract prune --op <key>`, after which older clients of that op
get the `426` and nothing else is touched. `batch` never takes history.

**What `classify` accepts** (old is the signer's shape): identical transport,
key, kind, verb, model, events, procedure name and kind, return type and kept
attributes; an argument added only as a plain optional one (never a
`FindMany<T>?`, which the generated `Args` struct types as a bare field with no
`serde(default)`; the parser refuses `Page<T>` in any argument position); a
field added only as optional, or with `@default` **on a model op's own model**
(only a model's create input leaves a `@default` field out; a `type`, or a model
reached as a procedure argument, decodes it as required, so an old client's
message would fail to decode); a required argument or input-only field becoming
optional; enum variants appended to an input-only enum; and, in a declaration
only the output reaches, any added field (decoders ignore keys they do not
know). Everything else is `Breaking`: removing an argument or field (the signed
value would be silently ignored), any retype or arity change in a direction that
reads it, a variant added to an enum an old client decodes, inserting, removing
or reordering variants, reordering arguments, adding, removing or changing an
attribute on a kept declaration or field (so `@default` is never added to an
existing field: a `@default` field is not in the create input). Where the plan
left a choice open the classifier refuses: an added `@readonly` field must still
be optional (or defaulted on a model op's own model), variants may only be
appended, and a model op's model counts as both input and output. Each
compatible rule is backed by a fixture-based round trip through the generated
types (`cratestack-api`'s `contract_roundtrip`, and `cratestack-pg`'s lazy-pool
model-op case for `@default`), not by random inputs; the refused `@default` case
is pinned there too, so the classifier and the generated decode agree.

**CLI.** `cratestack contract lock --schema S --lock L [--note T] [--date D]`
records the current contracts as a generation (creating the file, idempotent,
refusing to write while the current contract breaks a locked one);
`contract check --schema S --lock L [--json]` is the CI gate;
`contract prune --lock L (--op K | --before D | --keep N | --generation H)`
drops history and any contract no generation still references. Dates are real
`YYYY-MM-DD` calendar dates, checked where they enter (`lock --date`, a lock
file's `locked_at`) and compared as dates by `prune --before`, never as text
(`10/02/2026` would otherwise have pruned a generation locked yesterday). **Exit
codes:** 0 ok, 1 a failed verdict (`check`: not locked, or breaks a locked
contract; `lock`: the current contract breaks a locked one), 2 a tool error (an
unreadable schema or lock, a bad date or flag value). `check --json` prints one
JSON document on every path: a tool error is `{"ok": false, "error": "...",
"client_contract": ..., "locked": false, "incompatible": []}` with exit 2. No
clock is read at build time. A lock of a format this build does not know says
"format N", not "unknown field".

**Parse once.** `ServerEnvelope::open_request_any(body, binds)` (a provided
method that loops `open_request`; `Arc<T>` forwards it) and
`CoseEnvelope::open_request_any` parse the message and resolve its key once and
repeat only the signature verification per candidate digest, so a forged
request without the `Cratestack-Contract` header costs one parse, one key
resolution and at most `max_contract_trials` verifications (it used to re-run
all three per trial).
The candidates must differ only in `contract_sha`: `CoseEnvelope::open_request_any`
returns the coarse `401` at once for an empty list (no parse, no key lookup) and
refuses candidates that differ in the audience, method, route, path parameters,
query, payload type or bound headers as misuse (a `500`), so a custom caller
cannot widen acceptance by passing "either audience"; the trait documents the
same requirement.

**Vectors.** `cratestack-cose/tests/vectors/contract.json`: a fixture schema
(REST and RPC), the canonical contract of every op, its digest, the `batch` row
and the client contract digest, for a future non-Rust sealer to check its
derivation against. `cratestack-parser`'s `contract_vectors` writes and checks
it and recomputes the digests from the canonical strings with plain SHA-256;
the generated TypeScript and Dart constants are compared to it too, which is
parity (both generators call the same Rust function), not an independent check.

New in `cratestack_core`: `ContractLock`, `Generation`, `LockError`,
`Incompatible`, `Pruned`, `LOCK_FORMAT`, `Verdict`, `classify`.

## 0.15.1 (2026-09-30)

### One op list for every surface (#1123) — additive, no behaviour change

`cratestack_core::op_list` (`ModelVerb`, `model_verbs`, `model_op_key`,
`procedure_op_key`, `model_list_route`, `model_detail_route`,
`detail_route_of`, `ModelOpIds`) is now the one place a model's verbs, an op's
key and its REST routes are derived. The contract digests' op list, the RPC
`OPS` and REST `ROUTE_TRANSPORTS` descriptors, RPC dispatch (model,
procedure and subscribe arms), axum route registration, the generated Rust
clients, the TypeScript and Dart generators (their RPC templates print op ids
handed in from `op_list` instead of spelling `model.<Name>.<verb>`), the
WireMock stubs and the MCP resource gate all ask it, where each used to
combine `model_internal_actions` with its own list of verb names. Emitted
code, routes, op ids and generated clients are byte-identical for every
existing schema. Pinned as literals by `op_list_golden`, the TypeScript and
Dart `op_ids_golden` tests and `cratestack-pg`'s `op_contract_parity`. The
studio's direct-SQL write guard stays off the list on purpose
(docs/design/route-suppression.md §8b).

### Six more wire-neutral attributes leave the op contract (#1123) — digests change

`@pii`, `@sensitive`, `@db_enforce`, field `@unique`, a view field's `@from`
and a procedure's `@deprecated` join `DROPPED_ATTRIBUTES`: the audit writer,
the migration emitter, the `Deprecation` response headers and view parsing
are their only readers, and none shapes a wire type, route or client (a
test pins every reader of `pii_columns`, `sensitive_columns` and
`redact_snapshot`, so redaction reaching a response body forces this
review again). Adding,
removing or editing one no longer moves any op digest. **The digests of a
schema that uses any of them change once** relative to the previous
Unreleased build; nothing binds a per-op digest yet (binding v1 still carries
the whole-IR `schema_sha`, unchanged), so no signed client is affected.

### Per-op contract digests and `cratestack contract digest|print` (#1123) — additive

`cratestack_core::client_contract` computes, for every op a schema exposes, a
digest that moves only when the wire shape of *that op* changes: its transport,
key and kind, its input and output roots, and every model, type, enum and view
reachable from them, each with its `@server_only` fields removed. A policy, an
`@@index`, a view's SQL, a validator, the `auth` block or a new model or
procedure leaves every existing op's digest where it was; a retype, an arity
change, an enum edit or a `@@paged` toggle moves exactly the ops that reach it.
An attribute the reviewed `DROPPED_ATTRIBUTES` list does not name stays in the
contract, so an attribute added later moves digests until it is reviewed onto
the list. `ops`, `op_contract_digest`, `op_contract_digests`,
`op_contract_json` and `client_contract_digest` are exported, and
`cratestack contract digest --schema <file> [--json]` and
`cratestack contract print --schema <file> --op <key>` print them.

A signed request binds the called op's digest since binding version 2 (see
above).

## 0.15.0 (2026-09-29)

### Policy reads run on the caller's transaction, not a second pooled connection (#1117) — behaviour change

**Before:** a write inside a caller's transaction (`db.transaction(..)`,
`run_in_tx`, `run_in_isolated_tx`, `batch_*`, or the transaction an audited or
emitting `.run()` opens for itself) evaluated its policies on the pool. That
covers create policies and their relation `EXISTS` lookups, the update/delete
`@version` probe that tells a 412 from a 403, the upsert update-policy gate and
the `cratestack_audit` bootstrap. Only a procedure with `@isolation` read them
on its own transaction (docs/design/procedure-isolation.md §4.1).

**Now** every write reads its policies on the connection it runs on. Four
things a caller can see change, and a fifth is subtler:

1. No second connection. `N` concurrent writers on an `N`-connection pool, each
   holding a row lock, no longer wait for a connection none of them can
   release until `acquire_timeout`.
2. The probe sees the caller's own uncommitted writes: a parent created earlier
   in the transaction authorises its child, a parent handed to another owner
   earlier refuses it, and a later `batch_create` item is authorised by an
   earlier one. Before, the opposite in each case.
3. Under `REPEATABLE READ` and `SERIALIZABLE` the probe reads the caller's
   snapshot, so a revocation committed by another session after the snapshot
   no longer refuses the write (the same as `@isolation`); `READ COMMITTED` is
   unchanged.
4. A stale `If-Match` after the caller's own version bump inside one
   transaction is `412 PRECONDITION_FAILED`, not `403 FORBIDDEN`, and an upsert
   of a row the caller handed away earlier in the transaction is refused.
5. A probe that errors, for example a `40001` under `SERIALIZABLE`, aborts the
   caller's transaction as the write itself would, instead of failing on a side
   connection and leaving the transaction usable.

The public `create_record_with_executor` and `update_record_with_executor` are
unchanged: they evaluate on the pool their caller passes. Passing a pool there
while `executor` is a transaction takes a second connection; prefer the
builder's `run_in_tx`. No public signature changes.

### The schema digest identifies the schema, not its text (#1065)

**Before:** `SCHEMA_SHA256` and `SCHEMA_SHA256_BYTES`, the digest a signed
request binds into its AAD as `schema_sha`, were the SHA-256 of the raw
`.cstack` bytes, computed twice (in `cratestack-macros` and in the CLI). A
comment, a `///` doc or a re-indent changed it, so two builds of one contract
disagreed, and with signing on that is a 401 on every request.

**Now** both come from `cratestack_core::schema_digest`: SHA-256 of
`b"cratestack/schema-identity/v1\0"` followed by a canonical JSON form of the
parsed schema. Source spans, `///` docs and the whitespace of attribute text
(outside string literals) are dropped; top-level declarations and
model/type/mixin/view fields are sorted by name; enum variants, attributes and
procedure arguments keep declared order (the first variant is the `Default`,
and Postgres orders an enum by declaration). The whole IR is hashed, so a
server-only edit (a policy, an `@@index`, a view's SQL) still changes it.
`cratestack generate-dart` and `generate-typescript` bake the same value.
`cratestack-macros` and `cratestack-cli` no longer depend on `sha2`.

**Breaking, binding v1 (not yet frozen):** every existing `SCHEMA_SHA256`
changes once. Regenerate clients and rebuild servers together; the committed
example clients are regenerated. `Required` no longer waits on this issue.

### The Rust client seals requests and opens responses: REST and RPC, COSE_Sign1 and COSE_Mac0 (#1007)

**Before:** the server layer of 0.14.0 could open signed requests and seal its
answers, but no client could send one: `RuntimeEnvelopeConfig::CoseSign1` was
rejected with "COSE envelope support is not implemented yet" and the generated
Rust client sent plain CBOR.

**Now**, behind the new `cose` feature of `cratestack-client-rust` (forwarded
by the `cratestack-client`, `cratestack-pg` and `cratestack-api` facades; off
by default, no `axum` in the graph),
`CratestackClient::with_envelope(ClientEnvelope::new(envelope, audience)?)`
turns the client into a `Required` one, on both transports:

- every request is sealed, and every response must be a COSE message that
  verifies against the request it answers: its digest, its status, its route
  and its `Idempotency-Key` / `If-Match`. A response sealed for another
  request, or with its status rewritten, is `EnvelopeError::Unverified`;
- an answer that is not sealed at all is `EnvelopeError::Unsigned { status }`
  and its body is never read, so a proxy that strips the seal, or a server
  that would not sign, cannot downgrade the client (the layer's own
  refusals, an unsigned `401` for a wrong audience, arrive the same way);
- a sealed error body is the usual `ClientError::Remote`;
- generated REST code names each call's route template through the new
  `CratestackClient::at(RouteRef)`, from the same derivation as the server's
  `ROUTE_TRANSPORTS` (so the two cannot disagree); the RPC client binds the op
  id, and `batch` for `/rpc/batch`;
- the streamed entry points (`*_streamed`, `RpcClient::call_streaming`) and
  subscriptions fail locally with `EnvelopeError::StreamsUnsupported` (sealed
  streams are ADR 0006 P1); a `@stream` procedure called through `post_list`
  is sealed and works, as one buffered array;
- redirects are never followed: `CratestackClient::new` builds its client with
  `redirect::Policy::none()` under `cose`, and a sealed call whose answer came
  from a URL other than the one it was sealed for (a caller-supplied client that
  follows redirects) is `EnvelopeError::Unverified`. On `wasm32` the browser's
  `fetch` follows the redirect first (reqwest 0.13 cannot set `redirect:
  "error"`), so the check detects it only after the redirected request was sent;
- a duplicated `Idempotency-Key` / `If-Match`, or one with leading or trailing
  whitespace, is `BadInput` locally; detail-route ids are percent-encoded on the
  path (`encode_path_segment`) while the seal binds the decoded value;
- a `JsonCodec` client refuses an envelope (`BadInput`);
- `RequestAuthorizer` still runs, over the inner payload with
  `Content-Type: application/cbor`, which is what the server's `AuthProvider`
  sees once it has opened the seal;
- a sealed request carries a fresh `cti`, so it is marked
  `RequestIdempotency::new(false)` for `reqwest-middleware`; a retry layer must
  send the call again through the client, not replay the bytes.

`ExternalSigner::esp256(public_key_sec1, callback)` signs with a key that
lives outside the process, the Android Keystore or an iOS `SecKey`: the
callback is async, receives the full to-be-signed bytes (the keystore hashes
them itself), and may answer in DER, which is converted to the 64-byte form
the envelope needs (a raw `r || s` is accepted too). The `kid` is computed from
the public key.

`RuntimeHandle::with_envelope(config, envelope, schema_sha)` seals over the
FFI, with `RuntimeEnvelopeConfig::CoseMac0` added next to `CoseSign1`;
`RuntimeHandle::new` refuses a config that names an envelope it was not given,
and a mismatched pair. Raw requests must be RPC ones. An envelope failure
reaches the host as an existing error code with an `envelope_*`
`remote_code`. The Flutter mirror in `cratestack-client-flutter` stays guarded
until P1.

**Breaking:** `CoseSigner` and `CoseVerifierResolver` are target-split like
`RequestAuthorizer`: unchanged natively, and on `wasm32` they carry no
`Send + Sync` and their futures need not be `Send`. An implementation that
builds for both targets uses `#[cfg_attr(not(target_arch = "wasm32"),
async_trait::async_trait)]` and `#[cfg_attr(target_arch = "wasm32",
async_trait::async_trait(?Send))]`; a plain `#[async_trait]` keeps compiling
natively and fails with `E0053` on wasm32. `impl CratestackEnvelope for
CoseEnvelope` is native only, and `CoseEnvelope`'s typed methods are the wasm32
surface. `ClientError` and `RpcClientError` (both `#[non_exhaustive]`) gain an
`Envelope` variant, and `RuntimeEnvelopeConfig` a `CoseMac0` variant.

**The Dart and TypeScript clients do not sign,** by ADR 0006 §11's decision:
they use the Rust runtime (FRB, wasm and napi) instead of a second
implementation, so their generated code is unchanged.

**Binding version 1 freezes with this release** (#1082): it is the first in
which generated routers and a client both put the envelope on the wire, so
the AAD (including how the schema identity is derived, #1065, already landed)
no longer changes without a `BINDING_VERSION` bump. The
`cratestack-cose` README, crate docs and `BINDING_VERSION` docs say so.

## 0.14.2 (2026-09-27)

### `RequestAuthorizer` can make a request of its own on wasm32 (#1104 follow-up)

**Before:** 0.14.1 built the client runtime for `wasm32-unknown-unknown`
(#1104), but `RequestAuthorizer` stayed `Send + Sync` with a `Send` future on
every target. A browser `fetch` future is never `Send`, so an authorizer that
refreshes its token through the client, the case the trait was made async for
(#453), did not compile there (``future cannot be sent between threads
safely``).

**Now** the trait is target-split. Natively it is exactly what it was. On
wasm32 it is declared with `#[async_trait(?Send)]` and without the
`Send + Sync` supertraits, and `CratestackClient` stores it as
`Arc<dyn RequestAuthorizer>` as before. An implementation that builds for
both targets uses the same split:
`#[cfg_attr(not(target_arch = "wasm32"), async_trait::async_trait)]` and
`#[cfg_attr(target_arch = "wasm32", async_trait::async_trait(?Send))]`; one
written with a plain `#[async_trait]` keeps compiling natively, and on
wasm32 now fails with `E0053` (incompatible type for trait) instead of
being unimplementable. `examples/client-only-verification` gains a
wasm32-only authorizer that holds a non-`Send` value across an `await`,
which CI's `facade-disjointness` job compiles for that target.

## 0.14.1 (2026-09-27)

### Security: policy attributes the generator skipped are refused (GHSA-69g4-xvcm-vm2j) — breaking

**Affected:** procedure `@allow` / `@deny` / `@authorize` in every release
0.2.0–0.14.0; model `@@allow` / `@@deny` in every release 0.2.0–0.14.0, and
view `@@allow` / `@@deny` from 0.4.2; `query` `@allow` / `@deny` in
0.11.0–0.14.0.

The comparisons below were measured on 0.13.0. 0.14.0 behaves the same,
apart from #1074's `@id` and second-`@relation` changes, which this entry
covers where they meet it.

The generator applied a policy attribute only when its text was exactly
`@deny(…)` (or `@@deny("action", …)`) and silently skipped anything else,
while `cratestack check` reported `schema OK`. A skipped `@deny` or
`@@deny` makes the declaration more permissive than written: measured on
0.12.0, a procedure with `@deny(hasRole("banned")) // note` answered
`200 OK` to a `banned` caller where the plain spelling answers `403`; a
`query` returned rows to that caller on a live database; a model's
`@@deny("read", …) // note` generated no deny rule. A skipped `@authorize`
let `authorize_with_db` return `Ok` without consulting the database. The
spellings that were skipped:

- a space or tab before `(` (`@deny (…)`), a space after `@` (`@ deny(…)`),
  another case (`@Deny(…)`, `@@DENY(…)`) or a typo (`@deyn(…)`,
  `@authorise(…)`, `@@deyn(…)`);
- an invisible character in the name (`@de` + a zero-width space + `ny`,
  which displays as `@deny`);
- anything after the closing `)`: a `// comment`, `;`, `,`, a word;
- the attribute after another one on the same line
  (`@no_idempotency @deny(…)`, `@deny(…) @deny(…)`);
- `@deny` with no argument list;
- a model rule naming an action no slot generates (`@@deny("raed", …)`,
  `@@deny("read,update", …)`), or a view `@@deny` naming anything but
  `read` or `all`;
- a `@deny(…)` written above a procedure's or query's signature after a
  blank line: it attached to the declaration *before* it.

A rule could also be applied but never match: an invisible character
inside its string (`@deny(hasRole("ban` + a zero-width space + `ned"))`,
which displays as `"banned"`) compares against a role no caller has, and
also answered `200 OK` to a `banned` caller on 0.12.0.

A `// comment` on a field line had the opposite problem: an attribute named
inside it was applied (`name String @unique // not @readonly` made the field
read-only).

**What changed.**

- **A trailing `//` comment is a comment on every attribute line** — field,
  `@@` block attribute, procedure and query — and is dropped before anything
  reads the attribute. `//` inside a string literal (`"http://…"`, SQL in
  `"…"` or `"""…"""`) is not a comment. `@@deny("read", …) // note` is now
  applied, and `@@audit // …` now works.
- **Procedure and query attributes are a closed list, in one spelling.** A
  procedure accepts `@allow`, `@deny`, `@authorize`, `@api_version`,
  `@status`, `@deprecated`, `@stream`, `@no_idempotency`, `@no_rate_limit`,
  `@isolation` and `@mcp`; a query `@@sql`, `@allow` and `@deny`. Any other
  name, another case or a typo is an error (with a suggestion); so are
  whitespace before `(`, anything after the closing `)`, an empty or missing
  argument list where one is required, and one on `@stream`,
  `@no_idempotency` or `@no_rate_limit`. `@authorize` must have three
  arguments and one of the actions `detail`, `read`, `update`, `delete`.
- **So are a model's and a view's `@@` attributes.** A model accepts
  `@@allow`, `@@deny`, `@@emit`, `@@paged`, `@@audit`, `@@soft_delete`,
  `@@retain`, `@@subscribe`, `@@id`, `@@unique`, `@@index`, `@@internal` and
  `@@rename` (and `@@mcp`, read while parsing); a view `@@allow`, `@@deny`,
  `@@server_sql`, `@@embedded_sql`, `@@sql`, `@@materialized` and
  `@@no_unique`. Any other `@@` name — `@@map(…)`, `@@check(…)`, a view-only
  attribute on a model or the other way round, a typo of any length — is an
  error (with a suggestion when one is close), where it used to check as
  `schema OK` and do nothing; so are whitespace before `(`, anything after
  the closing `)` and an empty argument list, as for procedures.
- **`@@rename` takes exactly `@@rename(from = "<old_table>")`.** `cratestack
  migrate` reads no other form and treated anything else as no marker, so
  `@@rename(from: "documents")` or `@@rename("documents")` checked as `schema
  OK` and the next migration dropped the old table and created the new one,
  losing its rows, instead of renaming it. Any other argument text is now an
  error that shows the accepted form; the name must be a non-empty
  double-quoted string with no `"` or `\` in it.
- **A field's `@rename` takes exactly `@rename(from = "<old_column>")`**,
  checked with the same reader `cratestack migrate` uses
  (`cratestack_core::schema::rename_marker_from`), so the check accepts
  exactly what the migrator reads. Only `@@rename` was checked before:
  `title String @rename(from: "name")` checked as `schema OK` and the next
  migration dropped `name` and added `title`, losing the column's data. Any
  other form — another argument spelling, `@rename()`, a bare `@rename`,
  anything after its `)` — is an error that shows the accepted form. The
  migrator reads `@rename` only on a model's stored columns (a mixin's
  included), so on a field of a `view`, a `type` or the `auth` block, or
  on a relation field, it renamed nothing and checked as `schema OK` on
  0.13.0; it is now refused there in any form. `rename` also joins the names a typo is checked
  against, so `@renam(…)` or `@Rename(…)`, which did nothing, is refused
  with "did you mean `@rename`?".
- **A second `@rename` on a field, or a second `@@rename` on a model, is
  refused**, pointing at the second: the migrator reads only the first, so
  the second was silently ignored, whichever name it carried.
- **Several attributes on one procedure or query line are each read**
  (`@no_idempotency @deny(…)`, `@@sql("…") @allow(…)`), where they used to be
  one unread attribute (or, after `@@sql`, refused). Attributes run together
  with no space (`@deny(x)@allow(y)`) are refused. This covers `@mcp` too:
  `@mcp(tool) @allow(…)` on one procedure line, which 0.13.0 refused (its
  MCP phase 1 entry lists an MCP attribute sharing a line among the
  refusals), is now read as two attributes. An `@@mcp` sharing a model line
  with another attribute is still refused.
- **Model and view `@@allow` / `@@deny`** must be written
  `@@allow("action", expression)` (either quote) with the line ending at its
  `)`, and the action must be `all`, `read`, `list`, `detail`, `create`,
  `update` or `delete` (a view's `@@allow`: `read`; its `@@deny`: `read` or
  `all`). A case variant, a space, or a name one typo from `allow`/`deny` is
  refused. A view's `@@allow('read', …)` with single quotes, which 0.13.0
  and earlier refused while accepting them everywhere else, is now accepted.
- **Attributes belong to the signature above them, up to the first blank
  line.** A blank line ends a procedure's or query's attributes, so an
  attribute after one is refused, with the declarations on either side
  named. A `//` or `///` comment line does not end them: it may stand
  between the signature and its first attribute or between two attributes
  (0.13.0 and earlier refused the attribute after such a comment line as
  an "unsupported top-level declaration"). An attribute run, comment lines
  included, followed by another declaration with no blank line between them is refused, since its
  last lines would read as that declaration's attributes.
- **A character shown as a line break but not parsed as one is refused**
  when text follows it on the line: a lone carriage return, a vertical tab,
  a form feed, NEL, U+2028 or U+2029. After a `//`, such a character made
  the next line an editor displays part of the comment, dropping a policy
  written there. Bidirectional text controls (U+202A–U+202E,
  U+2066–U+2069) are refused anywhere, and so are ESC (U+001B) and the
  control sequence introducer U+009B, comments included: each starts a
  terminal escape sequence, which can draw a comment over with what looks
  like an applied attribute when the schema is shown in a terminal. `\r\n`
  line endings are unaffected.
- **An invisible character is refused anywhere in attribute text**,
  strings and SQL bodies included, on field, `@@`, procedure and query
  attributes: every Unicode 16.0 `Default_Ignorable_Code_Point` — the
  characters a renderer shows as nothing, among them the zero-width space,
  non-joiner and joiner (U+200B–U+200D), the word joiner (U+2060), the
  byte-order mark (U+FEFF), the soft hyphen (U+00AD), the combining grapheme
  joiner (U+034F), the Hangul fillers (U+115F, U+1160, U+3164, U+FFA0), the
  Mongolian free variation selectors, the Khmer inherent vowels
  (U+17B4/U+17B5), the direction marks and the tag characters — the
  Braille pattern blank (U+2800) and the musical symbol null notehead
  (U+1D159), each of which draws as a blank without being whitespace, and
  the format controls the property leaves out by name: the
  interlinear annotation controls (U+FFF9–U+FFFB) and the Egyptian
  hieroglyph format controls (U+13430–U+1343F). Those nineteen have no
  glyph of their own; `Default_Ignorable_Code_Point` excludes them so that
  a renderer without support for them is not told to hide them, which
  leaves whether they are seen up to the viewer, so they are refused too.
  So are the control characters that are not whitespace (U+0000–U+001F
  and U+007F–U+009F, except tab, line feed, vertical tab, form feed,
  carriage return and NEL), which the property leaves out entirely: NUL,
  BEL or a C1 control has no glyph either, and ESC can conceal the text
  after it in a terminal. `@deny(hasRole("ban` + U+0080 + `ned"))` checked
  as `schema OK` on 0.13.0.
  A variation selector (U+FE00–U+FE0F, U+E0100–U+E01EF) is refused
  anywhere in a policy attribute (`@allow`, `@deny`, `@authorize`,
  `@@allow`, `@@deny`, a query's `@allow` / `@deny`), whatever comes
  before it: `@deny(hasRole("banné` + U+FE0F + `"))` or the same after a
  CJK role displays exactly like the plain role, yet a caller whose role
  is `banné` is not denied, and a role or an action has no use for a
  presentation choice. Outside a policy attribute (an emoji in a
  `@default`, a SQL body) one is allowed right after a visible non-ASCII
  character, where it picks a presentation (an emoji, a CJK variant);
  after an ASCII character, after whitespace, after another selector or at
  the start it changes nothing on screen and is refused. The error names
  the code point, the line and the column. Visible non-ASCII text (`é`, CJK, Hangul, Hebrew, Arabic, emoji)
  is unaffected, and so is a trailing `//` comment. The zero-width joiner and
  non-joiner stay refused even where text uses them, so some ordinary text is
  refused, even inside a string: an emoji written with a zero-width joiner
  (a family, a profession) or with tag characters (the flags of England,
  Scotland and Wales), a keycap emoji (`1️⃣`, a digit then U+FE0F), and a
  word spelled with a zero-width non-joiner (common in Persian) or joiner
  (some Indic scripts). The set is `Default_Ignorable_Code_Point` rather
  than Unicode category `Cf` (format characters) because `Cf` is wrong both
  ways: it leaves out the invisible characters above that are not `Cf` —
  each measured letting a `banned` caller past
  `@deny(hasRole("ban…ned"))` with `200 OK` when it is not refused — and it
  takes in visible characters such as the Arabic number signs
  (U+0600–U+0605, U+06DD, U+08E2), which are accepted. With the additions
  above, the only `Cf` characters accepted are those number signs and the
  other prepended concatenation marks (U+070F, U+0890, U+0891, U+110BD,
  U+110CD).
  A visible punctuation
  character inside a policy name (`@@de-ny`) is read through, so the
  attribute is refused as a misspelled `@@deny` rather than kept as an
  unknown attribute that nothing reads.
- **A diagnostic never writes a control or invisible character raw.** An
  error that quotes the attribute or the line it refuses shows each such
  character as an escape (`\u{7}` for BEL, `\u{200B}` for a zero-width
  space, every variation selector too), where it used to write it as it
  stood: a NUL, a BEL, an ESC that starts a terminal escape sequence able
  to recolour or hide the rest of the output, or a character that makes
  the quote look exactly like the accepted spelling. Line feeds and tabs
  are kept. The code frame under a rendered `cratestack check` error
  shows such a character as one visible stand-in (`␀`, `␇`, `␛`, or
  U+FFFD), so the underline still points at it. This holds for
  `cratestack check`, the language server and the generator's
  `compile_error!` re-check alike.
- **The generator re-checks** every attribute whose name reads as `allow`,
  `deny` or `authorize` in any case or spacing; if the exact reader did not
  turn it into a rule, or the count of such names differs from the rules
  generated, or a policy-bearing attribute carries an invisible character,
  the `include_*_schema!` call fails with a `compile_error!`
  instead of generating it. The generator decides for itself which
  attributes are policies, so a variation selector in one is refused
  there too.

**Breaking changes.** A schema with any spelling listed above no longer
checks or compiles, nor does one with a `@@` attribute outside its block's
list, a `@@rename` or field `@rename` in any form but `from = "…"`, a second
`@@rename` on a model or `@rename` on a field, a `@rename` on a field of a
`view`, `type` or `auth` block or on a relation field, or an invisible
character in any attribute — a variation selector anywhere in a policy
attribute included, even after an emoji. A procedure or
query with a blank line between its signature and its attributes, or among
them, no longer checks: remove the blank line. Nor does a procedure or query
whose attributes (and any comment lines after them) are followed directly
by the next declaration: add a blank line. Another attribute's argument
list or trailing text that used to be ignored on a procedure (`@stream()`,
`@no_idempotency ()`) is refused. `@@sql ("…")` with a space in a `query` is
refused. An attribute with a trailing comment, which 0.13.0 and earlier
skipped unvalidated, is now validated like any other, so it can be refused for its
own reason (`@no_rate_limit // …` without `extension rate_limit`,
`@@subscribe // …` without `transport rpc`). Every committed schema, example
and doc in this repository uses the accepted spellings. A `cratestack diff`
gate whose baseline is a schema this release refuses fails on the baseline:
fix the baseline in the same change.

**Behaviour that changes with no error.** Some schemas that still check
now *do* something else, in both directions, so review these before
deploying:

- **An attribute with a trailing `// comment` now takes effect**, where
  0.13.0 and earlier read the comment as part of its text and skipped it
  without an error. On a procedure: `@allow(…)` now grants what it says, `@no_rate_limit`
  turns rate limiting off, `@no_idempotency` stops taking an idempotency-key
  reservation, `@stream` makes the procedure stream (a wire change),
  `@deprecated` adds the deprecation headers. On a model or view:
  `@@allow(…)` now grants access 0.13.0 and earlier withheld, `@@soft_delete` makes
  deletes soft and hides soft-deleted rows from reads, `@@audit` starts
  writing audit rows, `@@subscribe` adds the subscription operation.
  (0.13.0 and earlier already refused `@status`, `@api_version`,
  `@isolation`, `@@paged`, `@@index`, `@@unique`, `@@emit` and `@@internal`
  with a trailing comment, in the releases that had them, so no deployed
  schema carries those.)
- **An attribute sharing a procedure or query line with another one now
  takes effect** the same way (`@no_idempotency @allow(…)`).
- Of these, **an `@allow(…)` or `@@allow(…)` is the one change that widens
  access with no error at all**: on an affected release it was skipped,
  which left that declaration or action closed by default; this release
  applies it. Confirm each such rule grants what it says.
- **An attribute named inside a field's `// comment` no longer applies.**
  On 0.13.0 and earlier, `secret String // was @server_only` kept
  `secret` off the wire; from this release it is an ordinary field and is returned to
  clients. The same holds for `@readonly` (the field becomes writable),
  `@pii` / `@sensitive` (no longer redacted in the audit log) and every
  other field attribute. Write the attribute outside the comment before
  upgrading if the field relied on it. `id Int // @id` no longer makes `id`
  the primary key (a model with no other key is refused as missing an
  `@id`), and a `@relation(…)` inside a field's comment is not a second
  `@relation` for the refusal in the `@id` / `@relation` entry below
  (cratestack#1074), which counts only attributes outside the comment.

**Operator guidance.** Run `cratestack check` from this release over every
schema, including ones consumed only through `include_client_schema!`. Each
refusal names the declaration and the attribute; on an affected release that
attribute was not enforced, or (an invisible character inside its string)
never matched, so treat the declaration as having run without it and review
its access history for the callers the rule names. A schema this release
checks cleanly used none of the refused spellings, but can still be affected
by the previous paragraph. To find candidates before upgrading, list every
policy attribute with
`grep -rnEi --include='*.cstack' '@+\s*(allow|deny|authori[sz]e)' .` and
review each hit that is not alone on its line in exactly the documented
form, plus every procedure or query whose attributes contain a blank line
or sit above its signature; a misspelled name (`@deyn`) or one hiding an
invisible character does not match that pattern, so only `cratestack check`
finds it. For the behaviour changes, list every attribute line with a
trailing comment,
`grep -rnE --include='*.cstack' '^\s*@.*//|@\w+(\([^)]*\))?\s+//' .`, every
allow rule with a comment or sharing a line,
`grep -rnE --include='*.cstack' '@@?allow\(.*\)\s*//|@[a-z_]+(\(.*\))?\s+@allow' .`,
and every field line whose comment contains an `@`,
`grep -rnE --include='*.cstack' '//.*@' .`, and check each against the
list above. For the rename markers, list them with
`grep -rnEi --include='*.cstack' 'rename' .` (a misspelled one, again, only
`cratestack check` finds): a marker this release refuses was read as no
marker, so any migration generated from it dropped and re-created the
table or column instead of renaming it — check those migrations for a
`DROP TABLE` or `DROP COLUMN` of the old name.

### `@server_only` is refused where it has no effect, and attributes in spellings no generator reads — breaking

`@server_only` keeps a stored scalar column of a model out of every generated
input and output. The parser used to accept it in five other positions where it
changed nothing; each is now a schema error naming the field and the fix:

- **A field of a `type` block.** `type` structs carry no `@server_only`
  handling, so the attribute did nothing. Leave the value out of the type
  instead.
- **A relation field** (a field whose type is another model, to-one or
  to-many). A relation field is not a column. Mark the individual fields of
  the related model with `@server_only` instead.
- **A relation key**: a scalar named in any `@relation`'s `fields: [...]` on
  its own model, or in the `references: [...]` of a relation on another model
  that targets its model. The key's value travels with the relation (it is
  the foreign-key column on one side and the referenced column on the other),
  so it cannot be kept server-side. Both ends of every relation are checked,
  so a key is found whichever side declares the relation, including
  self-relations and fields a model takes from a `mixin`. The attribute did
  keep the key out of the generated create and update inputs: to keep that,
  replace it with `@readonly` rather than removing it, or the key becomes
  settable by clients.
- **A `@version` field.** Clients need the version for conditional writes.
- **A field of the `auth` block.** The auth block describes the caller's
  context for policies; no generator reads the attributes of its fields.

Separately, a known attribute is now accepted only in a spelling the
generators read. Most of them compare an attribute's text whole, so these
parsed with `schema OK` and did nothing, in every block kind (`model`,
`mixin`, `type`, `view`, `auth`):

- **An attribute that takes no arguments, written with an argument list or
  followed by stray punctuation**: `@server_only()`, `@server_only(true)`,
  `@readonly()`, `@version()`, `@readonly,`. `@readonly()` left the field
  settable through the generated create input, and `@version()` left the
  model without a version field (both checked by compiling a schema). The
  attributes covered are `@server_only`, `@readonly`, `@version`, `@pii`,
  `@sensitive`, `@db_enforce`, `@email`, `@uri`, `@iso4217`, `@unique` and
  `@id` on fields, and `@@audit`, `@@soft_delete`, `@@subscribe`,
  `@@materialized` and `@@no_unique` on blocks. For `@unique(...)`,
  `@@materialized(...)` and `@@no_unique(...)` the argument list used to be
  accepted and ignored; it is refused too. `@id(...)` is refused on every
  field by the `@id` entry below (cratestack#1074), through this same check
  and with that entry's message; `@id` followed by punctuation (`@id;`),
  which that entry refuses as an unknown attribute, is refused here with
  this entry's message instead. Write the bare attribute. A longer name
  (`@unique_per_tenant`) is a different attribute and is not affected.
- **Two attributes with no space between them** (`@server_only@unique`), or
  **two block attributes on one line** (`@@audit @@soft_delete`, or
  `@@audit@@soft_delete`): the text was read as one attribute, so what came
  after the first was not recognised. The error shows the separated form. An
  `@` inside a string argument (`@default("a@b.c")`, a policy or SQL
  literal) is not affected. A trailing `// comment` is not part of any
  attribute: the parser drops it first (see the GHSA-69g4-xvcm-vm2j entry
  above), so `@@audit // …`, which used to be not recognised, now works.

Breaking only for a schema that carries one of these. Attributes written
exactly are unchanged. Each error underlines the attribute itself (for a
block attribute, its line), which is also the range the LSP shows.

### Security: @isolation is enforced (GHSA-r67q-4qqq-g9gm)

**Affected: 0.2.0 through 0.14.0.** `@isolation("serializable" |
"repeatable_read" | "read_committed")` on a procedure was validated and then
ignored. No generated code read it: every procedure ran on the pool at the
server default, normally `READ COMMITTED`, on REST, RPC (including
`/rpc/batch`) and MCP. A procedure that relied on the declared level for a
read-check-write was not protected by it. Measured: two concurrent
declared-serializable withdrawals of 100 from a balance of 100 both
succeeded, paying out 200. `run_in_isolated_tx`, `db.transaction(..)` and
the rest of the runtime were not affected. The docs that said a macro
recorded the level for dispatch were wrong.

A procedure that declares `@isolation(level)` now runs, on every path that
can execute it, inside one transaction begun with `BEGIN ISOLATION LEVEL
<level>`: REST, RPC, `/rpc/batch`, MCP `tools/call` and
`<procedure>::invoke_with_db`. Its authorization (`@allow`/`@deny`, and any
`@authorize` check), its body, the policy checks of every write it makes,
and the `@computed` fields of its output all run in that transaction. On
SQLSTATE `40001` or `40P01`, from a statement or from `COMMIT`, the attempt
is rolled back and run again: 3 retries by default, with a short jittered
backoff, configurable with `CratestackBuilder::with_isolation_max_retries(n)`.
An attempt that saw a retriable error is retried even if the body caught
that error. An attempt in which a `db.transaction(..)` could not close its
savepoint, because raw SQL in it failed without the error being returned or
ended the transaction, is rolled back and fails with `INTERNAL_ERROR` even
if the body returns `Ok`: Postgres would otherwise answer the `COMMIT` of
the aborted transaction with a silent `ROLLBACK` behind a success response.
So is an attempt in which a `db.transaction(..)` was cancelled (a timeout,
`select!`) or panicked before it finished, rather than committing the part
of its closure that had run.
Only database errors count as retriable: an application or validation
error whose text contains `40001` is returned as is, here and now also in
the hand-rolled `run_in_isolated_tx` (see the last breaking change). A
database error that carries a SQLSTATE is retried by that SQLSTATE alone
(`40001` or `40P01`), never by its text: request data echoed into another
error's message, such as a body's `RAISE EXCEPTION 'insufficient funds:
requested %'` (`P0001`) or a failed cast of `"40001x"` (`22P02`), is
returned once as the real error, not retried into a `409` that released the
idempotency key. Text matching remains only for the untyped
`CratestackError::Database(String)`, which has no SQLSTATE. The framework's
own reads (`find_unique`, `find_many`, projections, aggregates), its
`@authorize` probe, create-policy lookups and `@@audit` writes now report a
Postgres error as the typed `DatabaseTyped` (same `DATABASE_ERROR` code and
500 status, now with `db_sqlstate()`) instead of the untyped variant, so the
rule reaches them too. An exhausted
`TRANSACTION_ABORTED` is final: an outer `@isolation` body that propagates
one does not run again because of it.
`AuditSink` fan-out and the `@@emit` outbox drain happen once, after the
attempt that commits. An `@isolation` procedure invoked from inside
another's attempt, which a `@computed` resolver can do with the
attempt-bound `&Cratestack` it receives, joins that transaction as a
savepoint: it commits nothing on its own, it is not retried separately (the
outermost attempt owns the retries), and it is refused if it declares a
stricter level than the attempt it would join. Joined calls run one at a
time: a second one started while another is still running on the same
attempt (`tokio::join!` in a resolver), or a joined call cancelled or
panicking half-way, fails the whole attempt with `INTERNAL_ERROR` instead
of committing part of it.
Design: [`docs/design/procedure-isolation.md`](docs/design/procedure-isolation.md).

- **Retries exhausted: `409 TRANSACTION_ABORTED`** (RPC code `aborted`), a
  new `CratestackError::TransactionAborted` variant with the SQLSTATE kept
  and the fixed message `transaction could not be completed because of
  concurrent updates; retry the request`. It is not `CONFLICT`: nothing was
  committed and sending the same request again is expected to succeed.
  Every generated client knows the code: the TypeScript and Dart RPC
  runtimes list it, the Rust client maps a batch frame's `aborted` to 409,
  and `@cratestack/link-batch` does the same.
- **Not recorded under an `Idempotency-Key`, when it is the procedure's
  own.** `IdempotencyLayer` (REST and RPC) and MCP's idempotency admission
  release the reservation for the `TRANSACTION_ABORTED` of the dispatched
  `@isolation` procedure whose own retries ran out, instead of recording
  it, so the same key runs the call again. Every other response, errors
  included, is recorded as before.
- **Only that procedure answers `TRANSACTION_ABORTED`.** An abort that
  reaches a response any other way is answered as `500 INTERNAL_ERROR`
  (RPC `internal`), with the original SQLSTATE and detail in the operator's
  log, and is recorded under the key. That covers a procedure, with or
  without `@isolation`, that propagates the abort of another procedure it
  called, a `@computed` resolver's, and one a hand-written handler returns.
  `TRANSACTION_ABORTED` tells the client that nothing was committed and to
  send the request again; a caller that propagated someone else's abort may
  have committed work of its own first, and a client that believed it and
  retried under a new key would apply that work twice. The mapping happens
  in the REST/RPC response encoders (unary, sequence, `/rpc/batch` frames,
  dispatcher errors) and in MCP's tool-call and resource-read error paths.
- **Hand-written callers of an `@isolation` procedure's `invoke_with_db`**
  receive its exhausted abort unclaimed: only the generated REST, RPC and
  MCP dispatch claims it as the owner. If such a caller returns that error
  through the framework's encoders, and so through `IdempotencyLayer`, the
  response is `500 INTERNAL_ERROR` and is recorded under the key, not a
  `409` whose key is released. Serve the procedure through the generated
  router, or map the error yourself, to answer it as retryable.
- **`@computed` output fields resolve inside the transaction.** For an
  `@isolation` procedure, output composition runs after the body and
  before `COMMIT`. Resolvers get the same `&Cratestack` argument as before
  (the `ComputedFieldResolver` trait is unchanged), but it is bound to the
  attempt: their model reads see the body's writes and snapshot, a resolver
  error rolls the attempt back, and resolvers re-run with a retried
  attempt, so they must be re-runnable (the generated trait's doc now says
  so in every schema that declares an `@isolation` procedure). Their
  `pool()`, `views()`, `queries()` and `events()` still run on the pool.
- **Policy checks inside the transaction.** Create policies (with their
  relation lookups), the `@version` probe and upsert update-policy checks
  made by a write inside an `@isolation` procedure read through the
  procedure's transaction, so an in-flight procedure never needs a second
  pooled connection. Nothing changes for code that does not use
  `@isolation`: `db.transaction(..)`, `run_in_tx`, `run_in_isolated_tx`,
  the `batch_*` builders and audited or emitting `.run()` calls read
  policies on the pool exactly as before.

**Breaking changes.** Procedures without `@isolation` generate the same code
and behave as before, except that one which calls an `@isolation` procedure
and propagates its exhausted abort answers `500 INTERNAL_ERROR` (see above),
and that the read builders report Postgres errors typed (below);
the only addition to a schema without `@isolation` is the
`CratestackBuilder::with_isolation_max_retries` method.

- The `ProcedureRegistry` method of an `@isolation` procedure takes
  `db: &IsolatedCratestack` instead of `db: &Cratestack`. It offers the
  model accessors, `bind_context`/`bind_auth`, `transaction(..)` (a
  savepoint inside the procedure's transaction) and `dispatch_audit_sink`
  (queued until commit). It has no `pool()`, `events()`, `views()` or
  `queries()`: nothing reachable from it runs outside the transaction. Raw
  SQL goes through `db.transaction(async |tx| .. &mut ***tx ..)`. Operations
  on it run one at a time; a concurrent or re-entrant call (`.run(ctx)`
  inside `db.transaction`) returns an `INTERNAL_ERROR` instead of
  deadlocking. Inside `db.transaction`, use `run_in_tx(tx, ctx)`.
- `<procedure>::invoke_with_db` of an `@isolation` procedure takes
  `FnOnce(IsolatedCratestack, Authorized) -> Fut + Clone` instead of
  `FnOnce(Authorized) -> Fut`. It is called once per attempt.
- `@isolation` is refused on a `@stream` procedure, in a
  `datasource { provider = "none" }` schema, and with
  `include_server_schema!(.., db = None)`.
- `CratestackError::TransactionAborted(TransactionAbort)` is a new variant
  of the `#[non_exhaustive]` error enum, with the new code
  `TRANSACTION_ABORTED`. `TransactionAbort` carries the SQLSTATE and fixed
  detail (`info`) and an `AbortOwnership` that decides what a response
  says and whether an idempotency layer releases the key: only the
  `Claimed` state, which the generated dispatch of the `@isolation`
  procedure that ran out of retries sets, is answered as
  `TRANSACTION_ABORTED` and released; `Exhausted` and `Propagated` are
  answered as `INTERNAL_ERROR` and recorded. Application code cannot build
  a `Claimed` abort, because it would release a key after committed work:
  the `ownership` field is private (read it with `ownership()`), and the
  only public constructors are `TransactionAbort::exhausted(info)` and
  `TransactionAbort::propagated(info)`. `Claimed` is set only by the
  `#[doc(hidden)]` `CratestackError::__generated_claim_transaction_abort`,
  which generated dispatch calls. Hand-written code that calls it anyway can
  release only its own request's key; the design doc (§6) records that as
  a contract, not a boundary.
- An `@isolation` procedure invoked from inside another's attempt joins it
  instead of committing in its own transaction, and is refused when it
  declares a stricter level than that attempt, or when another joined call
  is still running on that attempt.
- A Postgres error from a read builder (`find_unique`, `find_many`, the
  projected reads, the aggregates), the `@authorize` probe, a create-policy
  relation lookup or an `@@audit` write is now
  `CratestackError::DatabaseTyped` rather than `CratestackError::Database`,
  with or without `@isolation`. Code, status and public message are
  unchanged; code that matched the `Database(_)` variant itself for these
  errors must also match `DatabaseTyped(_)`, or use `code()` /
  `db_sqlstate()`.
- **`run_in_isolated_tx` and `run_in_isolated_tx_with_retries` retry only
  database errors**, with the same classifier as `@isolation` dispatch.
  This changes code that never uses `@isolation`. Before, an error the body
  built itself (`Validation`, `Internal`, `BadRequest`, ...) whose text
  contained `40001`, `40P01`, `could not serialize access` or `deadlock
  detected`, for example by echoing request data, was treated as a
  serialization failure: the body ran again, with anything it did outside
  the transaction, up to the retry budget, and the caller got the last
  attempt's error. Now it is returned on the first attempt. The same holds
  for a typed database error whose SQLSTATE is neither `40001` nor `40P01`
  (a `RAISE EXCEPTION` or a failed cast echoing `40001`): its text is no
  longer consulted. A typed `40001`/`40P01`, and an untyped `Database`
  error whose text says so, are retried as before. This is a correctness
  fix, not a preference: retrying a body because of what its own error
  message says is never right.

**What operators should do.**

1. Find the procedures that declare the attribute: `grep -rn '@isolation'`
   over your `.cstack` files.
2. Review each body, and the `@computed` resolvers of its output, to make
   sure they can run more than once. Everything done through the handle is
   rolled back with a failed attempt. Anything else is repeated: HTTP
   calls, e-mail, counters kept in `self`. Make those idempotent or move
   them behind `@@emit`.
3. Change `db: &Cratestack` to `db: &IsolatedCratestack` in those methods.
   Replace `db.pool()` with `db.transaction(..)`. Remove any hand-written
   `run_in_isolated_tx(db.pool(), ..)` wrapper; dispatch provides it now.
4. Treat `409 TRANSACTION_ABORTED` (RPC `aborted`) from an `@isolation`
   procedure as retryable: nothing the procedure wrote was committed, and
   the same `Idempotency-Key` may be reused. A procedure that propagates
   another procedure's abort does not answer with that code: it answers
   `500 INTERNAL_ERROR`, recorded under the key and replayed, because it
   may have committed work of its own; do not retry it blindly under a new
   key. `409 CONFLICT` keeps its meaning.
5. Size the pool for the procedures you declare. Each in-flight call holds
   one connection for its whole transaction.

### `include_client_schema!` builds for `wasm32-unknown-unknown` (#1104)

**Before:** `cratestack-sqlite` re-exported `client_rust` only off wasm32, so
`include_client_schema!` in a browser build failed with ``cannot find `client_rust` in
`cratestack` ``, and `cratestack-client-rust` itself did not compile there: its `tokio` edge
inherited the workspace entry's `rt-multi-thread` (``Only features sync,macros,io-util,rt,time
are supported on wasm``). The gate's stated reason, that reqwest does not build for wasm32, had
not been true for a long time: reqwest builds there on top of the browser's `fetch`.

**Now** the runtime, the `cratestack-sqlite` facade's `client_rust` re-export and the
`cratestack-client` facade all build for `wasm32-unknown-unknown`, with and without
`middleware`. On that target:

- the streamed-response pump (`post_list_streamed`, `RpcClient::call_streaming`) runs through
  `wasm_bindgen_futures::spawn_local`, and `BatchableCall`'s `IntoFuture` is a non-`Send` boxed
  future, because `fetch` futures are not `Send`;
- `rustls` is not in the graph, since the browser does TLS, and `ensure_crypto_provider()` is a
  no-op kept so shared code compiles for both targets;
- `RuntimeHandle` is not available. It `block_on`s each request, and a `fetch` future cannot
  resolve while the thread is blocked; use the async client.

**Native builds are unchanged:** the same API, `tokio::spawn` for the pump, the same `Send`
future, the `ring` fallback provider, and the same dependency graph. Natively the client still
inherits the workspace `tokio` entry; only the wasm32 table declares its own (`sync` alone).

CI checks the runtime (default features and `middleware`) and `cratestack-client` for
wasm32, and runs `cargo check --target wasm32-unknown-unknown` on
`examples/client-only-verification`, so the macro's expansion is compiled for that target from
a consumer's own manifest.

## 0.14.0 (2026-09-26)

0.14.0 supersedes 0.13.1. 0.13.1 was published with the changes below, which
include breaking ones (the entries marked "breaking"), but Cargo treats 0.13.1
as compatible with 0.13.0, so any `cratestack = "0.13"` dependent would pick
them up on its next `cargo update`. The 0.13.1 crates are yanked for that
reason: move to 0.14.0, which carries these changes under a version that
says it breaks.

### Fixed: `cratestack-rusqlite` 0.13.0 does not build for `wasm32-unknown-unknown` (#1048)

**Affected: 0.13.0 on `wasm32-unknown-unknown` only** (browser and OPFS embedded builds). Native
builds are unaffected. 0.13.0 moved to `sqlite-wasm-vfs` 0.3, which puts the SAH-pool VFS behind a
`sahpool` Cargo feature and makes its config builder-only. `cratestack-rusqlite` enabled neither, so
`install_opfs_vfs` failed to compile: `unresolved import sqlite_wasm_vfs::sahpool`.

**Fix: stay on 0.3 and bridge it to the SQLite that rusqlite links.** `sqlite-wasm-vfs` 0.3 is
generic over `rsqlite-vfs` 0.2's `OsCallback`. rusqlite 0.40 links `sqlite-wasm-rs` 0.5, whose
`WasmOsCallback` implements 0.1's. A small adapter (`opfs/os_callback.rs`) delegates to 0.5's own
sleep, randomness and clock, so nothing changes behaviour. 0.3 depends on no `sqlite-wasm-rs`, and
every SQLite function it calls is exported by 0.5's build, so the VFS registers into the same
SQLite rusqlite opens. The built example `.wasm` has no unresolved imports.

**Existing OPFS databases:** the SAH-pool file layout is unchanged between `sqlite-wasm-vfs` 0.2
and 0.3: the filename is NUL-terminated in 512 bytes, flags are a big-endian `u32` at 512, and data
starts at 4096. 0.3 validates headers more strictly and caps *new* database filenames at 499 bytes.

**Also:** the wasm-bindgen family moves to 0.2.129 (`js-sys`/`web-sys` 0.3.106), which 0.3's
`sahpool` feature requires.

### MCP: the admission namespace hashes the principal id; REST and MCP budgets stay separate (#1033)

**Maintainer decision on #1071's first question.** MCP's idempotency namespace
and rate-limit bucket were `mcp:<id>` / `mcp-system:<id>`, with the `id` claim
written into the store key verbatim. They are now
`mcp:<sha256 hex of id>` / `mcp-system:<sha256 hex of id>`, so a principal id
never lands in a store key, as REST already guarantees for `VerifiedPrincipal`.
The prefix stays outside the hash, so the #1039 user/system split is unchanged.

A caller's REST and MCP calls keep **separate budgets**, by decision: ADR 0002's
requirement 13 asks for the same L3 rate-limit *admission*, not the same bucket,
and REST's default key (`auth:<sha256>` of the unverified `Authorization`
header, or `princ:<sha256>` only when your app inserts a `VerifiedPrincipal`)
could not be matched by MCP in general anyway. A unit test now pins that no MCP
key is a REST key.

**Upgrading from 0.13.0**, the first release with MCP, where the key held the id
verbatim: with a shared store, MCP idempotency records written by 0.13.0 no
longer replay (a retry within the TTL runs again), and MCP rate-limit buckets
start fresh.

### `@id` is matched exactly, and a second `@relation` on a field is refused — breaking (#1074)

**`@id` is recognised only as the bare spelling `@id`.** Most of the toolchain
(the parser, the macros, the Dart, TypeScript and WireMock generators, studio)
used to test `raw.starts_with("@id")`, so `@identity`, `@idx` and `@id_foo` all
made their field the primary key, while `cratestack-migrate` matched only
`@id` and `@id(...)`, so migrate and codegen could disagree on which column is
the key. Every site now
calls one helper, `cratestack_core::is_primary_key_attribute` /
`Field::is_primary_key` (new, in `cratestack_core::schema::attribute_text`).
What happens to a schema that relied on the prefix:

- `code String @identity` (or `@id_foo`) is an unknown, inert attribute, the
  same as any other unrecognised name (cratestack#679). A model whose only
  "key" was spelled that way now fails with `model ... is missing an @id field`.
  Beside a real `@id` it is no longer counted as a second one, so a model that
  was refused as "more than one field-level `@id`" now parses, with the extra
  attribute inert. Likewise a mixin field carrying `@identity` was refused as
  `cannot declare @id` and now parses with the attribute inert.
- `@idx` is a near-miss of `@id` and fails with ``did you mean `@id`?``.
- **`@id` takes no arguments.** `@id(...)` and `@id()` are refused with
  `` `@id` takes no arguments — write `@id` ``, underlining the attribute. Before,
  every consumer (migrate included) read `@id(...)` as the primary key and
  ignored the arguments.

**A field may declare `@relation` at most once.** A second `@relation` (with or
without arguments) used to report `schema OK` while the parser, macros,
migrate, LSP and studio all read the first and ignored the second. It is now a
schema error underlining the second declaration.

**Breaking (pre-1.0):** a schema whose primary key is spelled `@idx`/`@identity`/
`@id…` or `@id(...)`, or whose field carries two `@relation`s, no longer
parses. Rename the key attribute to `@id` and delete the extra `@relation`.
`cratestack check` over every `.cstack` tracked in this repository gives the
same result before and after this change.

### MCP: a stdio server refuses an anonymous caller — breaking for `cratestack-mcp`'s constructors (#1033)

**Maintainer decision on #1071's second question.** ADR 0002 Q1 says stdio has
no implicit identity, but the constructors only enforced that in their
signature: `StdioServer::new(tools, CratestackContext::default())` compiled
and served every call as nobody. Now `StdioServer::new` and `McpServer::new`
return `Err(StdioConfigError::AnonymousContext)` for a context that is not
authenticated, the same rule the Streamable HTTP guard applies to what your
`AuthProvider` returns. A `SystemContext::for_service(..).into_context()` or a
`CratestackContext::authenticated(..)` built from a credential you verified is
accepted, as before.

- **API.** Both constructors now return `Result<_, StdioConfigError>` (was
  `ToolTableError`). `StdioConfigError` is `#[non_exhaustive]`, with
  `AnonymousContext` and `Tools(ToolTableError)`, and implements
  `From<ToolTableError>`. Code that uses `?` into a boxed error, or
  `.to_string()`, compiles unchanged.
- MCP first shipped in 0.13.0, so this changes that release's constructors:
  an application that built a stdio server from an anonymous context no
  longer starts, and the refusal names what to pass instead.

### MCP: a legacy `initialize` checks the caller before it is refused (#1033)

**Maintainer decision on #1068's question.** No version this server speaks has
an `initialize` handshake, so `rmcp`'s negotiation refuses every legacy
`initialize` with `-32022` and the supported-version list. It did so before any
of this crate's code ran, so over Streamable HTTP a request that reached the
handler without the guard's caller got that answer too, and widening the
supported versions later would have answered `serverInfo` below the guard.
`McpServer` now overrides `initialize` to resolve the caller first:

- **Below the guard**, a legacy `initialize` fails closed with `-32603`, like
  every other method.
- **Over stdio**, and **over HTTP with a token your `AuthProvider` accepts**,
  the answer is unchanged: `-32022`, with the supported-version list. The
  conformance run's legacy-client case still passes.

The resource-read charging rule is **kept as built**, and a test now pins it.
An id the URI parser refuses (an unknown segment, a raw non-`pchar` character,
a NUL) is refused before admission and costs nothing. An id that is a
well-formed segment but no key of the model's type (`abc` for an `Int` key) is
charged like a missing row. Every one answers the same "resource not found", so
the cost reveals the id's type, never whether a row exists.

MCP first shipped in 0.13.0. Against it, only a request below the guard sees a
different answer (`-32603` instead of `-32022`); every client that passes the
guard, and every stdio client, sees what 0.13.0 answers.

### The envelope layer for REST and RPC, with pluggable decisions; the AAD binds `Idempotency-Key`/`If-Match`; the idempotency default honours `VerifiedPrincipal` — breaking (#1006)

**New, `cratestack-axum` features `envelope` and `cose` (both forwarded by
`cratestack-pg` and `cratestack-api`):** `cratestack::envelope_layer::EnvelopeLayer`
opens signed requests and seals responses in front of the generated routers
(ADR 0006). `envelope` is the layer and its traits with no crypto crate at all,
for a custom `ServerEnvelope`; `cose = ["envelope", ..]` adds
`cratestack_cose::CoseEnvelope` and re-exports `cratestack-cose` as
`cratestack::cose`. With neither, nothing changes; without `cose`, `envelope`
on or off, no `cratestack-cose`, `p256` or `ed25519-dalek` is in any facade's
graph (CI's `facade-disjointness` job asserts both, and covers
`cratestack-axum`'s own graphs and `examples/mcp-operator`). docs.rs builds
both facades with `cose`. Each schema compiled through a facade with `envelope`
gets a generated `cratestack_schema::axum::envelope_layer(envelope, policy,
audience)` that picks its transport, route descriptors and
`SCHEMA_SHA256_BYTES`, and returns the builder. Whether a schema gets it
follows the feature of the facade it is compiled through, not the rest of the
build: one crate enabling `envelope` changes nothing for another crate's
schemas.

```rust,ignore
let envelope = cratestack::cose::CoseEnvelope::server(mode, signer, keys, nonces).build()?;
let layer = cratestack_schema::axum::envelope_layer(envelope, EnvelopeMode::Required, "payments")
    .mount_prefix("/api")                  // the router is nested under /api
    .build()?;
let router = generated_router.layer(idempotency).layer(rate_limit).layer(layer);
let app = axum::Router::new().nest("/api", router);
```

- **Placement.** The envelope must be the **last** `.layer(..)` on the
  generated router, applied before `nest`/`merge`, so it runs before rate
  limiting and idempotency. It inserts `VerifiedPrincipal("cose:<hex
  thumbprint>")`, which both key on, so a COSE-only client (no
  `Authorization`, no `ConnectInfo`) is charged to its own `princ:` bucket
  instead of being refused with `412` (ADR 0006 §12). Verification, with its
  key and nonce lookups, and under `Optional` the signing of every response
  to a signed or nonce-bound request, now run before rate limiting: put an
  IP-level limiter outside the envelope.
- **Modes, per op.** `Required`: every request is signed, `GET`/`HEAD`/`DELETE`
  included (an empty payload; a signed `HEAD` still sends its COSE message as
  a body, which an intermediary may drop, so prefer `GET`), and every response
  is sealed, errors included (a handler's `404`, the rate limiter's `429`,
  the idempotency layer's `412`/`422`). `Optional`: a signed request is
  opened and **always** answered
  sealed, exactly as under `Required`, with its `Accept` forced to CBOR; an
  unsigned one runs, and its response is sealed only when it carries a valid
  `Cratestack-Nonce` and asks for `application/cose` (that seal binds the
  nonce and payload, not the caller). `Off`: plain traffic is untouched. In
  every mode a request with an `application/cose` body is opened or refused
  (`415`), never forwarded unverified. The layer's own refusals (`401`,
  `415`, `400`, `413`, and the `500`/`405` below) are unsigned, so a replay
  cannot earn a signed answer (the one exception is decided after
  verification: a signed batch whose frames cannot be read is a sealed
  `400`); a key-store or signer outage is a `500` whose
  detail is only logged. A bodiless `OPTIONS` (CORS preflight) passes on both
  transports.
- **Fails closed.** Under a `Required` policy, a route the router matched but
  the layer cannot bind (a wrong or missing mount prefix, `nest_service`,
  descriptor drift) is an unsigned `500` ("envelope misconfigured", logged,
  throttled) instead of passing unsigned; hand-written routes on the same
  router are listed with `allow_unresolved([..])`, and a method the schema
  does not generate on a generated path is the layer's own `405` (body code
  `METHOD_NOT_ALLOWED` on REST, `invalid_argument` on RPC). A closure policy
  fails closed like this by default; `.unresolved_mode(mode)` on the builder
  is the explicit opt-out. A `HEAD` to a subscription (which axum routes to
  its `GET` handler) is bound as that op on RPC, as it is on REST. A
  `/rpc/batch` call runs under the strictest mode of `batch` and of every
  frame's op, read from the (opened or plain) payload by its base
  `Content-Type` (parameters and case ignored, so
  `application/cbor; charset=binary` cannot hide the frames). A plain batch
  whose frames the layer cannot read is refused unless the strictest of
  `batch` and `unresolved_mode` is `Off`: the unsigned `401` when it is
  `Required`, an unsigned `400` otherwise. A signed batch is opened unless
  that same pair is `Off`/`Off` (then it is the unsigned `415`); once
  opened, frames it cannot read are a **sealed** `400`, and a batch whose
  every answer is `Off` is the unsigned `415`, as a signed unary call to an
  `Off` op is. `/rpc/{op_id}`
  never binds an op id that is `batch`, contains `/` or has no `.` (on the
  decoded value, so `/rpc/%62atch` is caught): a COSE body there is the
  `415`. A signed subscription is a sealed `406` before its handler runs.
- **What the router sees.** The opened payload, as `application/cbor` (no
  `Content-Type` for an empty payload), with `Accept: application/cbor`; the
  `AuthProvider` authenticates that payload. Generated handlers record the
  `VerifiedSigner` on the context through the new
  `enrich_context_from_envelope`: a fact, not an authentication.
- **Binding.** RPC binds the op id (`batch` for `/rpc/batch`, one unary
  message; `subscribe/<op id>` for a subscription); REST binds the schema's
  route template and every matched path parameter, a parameterised mount's
  (`nest("/t/{tenant}", ..)`) included. Both bind the query in
  `canonical_query` form (distinct keys in any order bind alike, a repeated
  key's values keep their order) and the `Idempotency-Key` and `If-Match`
  headers exactly as sent (see below); a request sending either twice is a
  `400`.
- **Extension points**, each a trait with the decided default: the envelope
  (`ServerEnvelope`: `open_request` returns an opaque per-request
  `SealContext` that comes back to `seal_response`, which returns
  `Sealed { body, media_type }`, so the composite of #1078 can answer Mac0 with
  Mac0; implemented by `CoseEnvelope` and by `Arc<T>`), the per-op policy
  (`EnvelopePolicy`: any `Fn(&PolicyRequest<'_>) -> EnvelopeMode`, which sees
  the op and a subscription/batch-frame flag but no header; its
  `unresolved_mode` defaults to `Required`; `EnvelopeMode` is
  `#[non_exhaustive]`), the route binding (`BindingResolver`, returning a
  `Resolution`: `RestBindingResolver`, `RpcBindingResolver`), the principal
  (`PrincipalMapper`, async and fallible: `Unauthorized` is the unsigned `401`,
  any other error a sealed `500`; default `ThumbprintPrincipal`, whose
  `cose:` prefix `ThumbprintPrincipal::with_prefix(..)` replaces) and the
  `Optional` sealing rule (`ResponseSealPolicy`, default
  `AcceptNamesEnvelope`). `RouteRequest`, `UnsignedRequest` and
  `PolicyRequest` have public constructors for testing a plug-in;
  `VerifiedRequest` does not. `envelope_layer::async_trait` is re-exported.
  The builder's calls commute: `.mount_prefix(..)` wins over the prefix
  given to `rest(..)`/`rpc(..)` in either order. A wrapper around
  `CoseEnvelope` must call `ServerEnvelope::open_request(&inner, ..)` by its
  full path (the method-call form reaches `CoseEnvelope`'s typed inherent
  method).
  The invariants above are the layer's, not the plug-ins': a sealed body whose
  media type is not `application/cose` or one the envelope claims is never
  sent, and `build()` refuses an envelope whose own media type is neither, an
  empty `rest(..)` route table, an empty audience, or no policy.
- **Known limits.** Streams cannot be sealed until ADR 0006 P1. Response
  headers (`ETag`, `Retry-After`, ...) are not authenticated. A response is
  re-buffered up to `MAX_RESPONSE_REBUFFER_BYTES` to be sealed (a longer one
  is a sealed `500`). A `Router::fallback` handler sets no `MatchedPath` and
  is not protected. The schema digest still hashes the raw `.cstack` text
  (#1065), so `Required` stays opt-in. The Rust client side is #1007.

**Breaking, binding v1 (not yet frozen, cratestack#1082):** the AAD gains
`bound_headers: [idempotency_key: tstr / null, if_match: tstr / null]` right
after `payload_type` (9 elements for a request, 12 for a response), so an
on-path party can no longer strip `Idempotency-Key` from a re-sealed retry (it
would run twice) or `If-Match` from an update. `cratestack_core::Binding` gains
the public field `bound_headers: BoundHeaders` (`BoundHeaders::NONE` for
neither), and `cratestack-cose`'s shared vectors are regenerated (the message
sizes are unchanged: the AAD is never sent); each vector's `binding` now names
`bound_headers`. Every other implementation of the binding must add the
element.

**Breaking, `cratestack-axum`:** `IdempotencyLayer`'s default principal
fingerprint now checks a `VerifiedPrincipal` extension first and keys it as
`princ:<sha256 hex>`, as the rate limiter already did. An application that
already inserts `VerifiedPrincipal` in front of the idempotency layer moves to
that namespace: an `Idempotency-Key` whose first attempt landed before the
deploy and whose retry lands after it runs again. Keep the old namespace for
the deploy, and drop the call once the idempotency TTL has passed:

```rust,ignore
let idempotency = IdempotencyLayer::new(store, ttl).with_legacy_principal_fingerprint();
// or compose it: cratestack::idempotency::legacy_principal_fingerprint(&request)
```

Custom fingerprints are unaffected.

**Also:**

- `request_digest`, `request_digest_unsigned`, `RequestNonce` (with
  `NONCE_HEADER` and its length constants) and `UNAUTHENTICATED` moved to
  `cratestack-core`, so the `envelope` feature needs no COSE crate;
  `cratestack-cose` re-exports every one under its old path.
- **Breaking, `cratestack-cose`:** `RequestNonce::random()` is gone. Draw a
  nonce with `cratestack_cose::random_request_nonce()` (or, as before,
  `CoseEnvelope::request_nonce()`). `cratestack-core` parses and formats the
  nonce but has no randomness source: the `getrandom` it would need broke
  `cratestack-cbor-wasm` and `cratestack-sqlite` on `wasm32-unknown-unknown`,
  and CI's `check` job now builds `cratestack-cbor-wasm` for that target.
- `cratestack-cose` no longer implements `From` for `CratestackError` on its
  internal rejection type. That impl, public though the type is not, made
  `CratestackError: From<_>` ambiguous in generated Postgres server code, so
  `cratestack-pg`'s `cose` feature broke the build of some schemas.
- `canonical_query` moved to `cratestack-core` (`cratestack_core::canonical_query`),
  so the envelope binds the same bytes as `Authorization: Signature` without
  depending on `cratestack-auth`. `cratestack_auth::canonical_query` still
  works (a re-export); `cratestack-auth` no longer depends on `url`.
- Every `include_*_schema!` module now also emits `SCHEMA_SHA256_BYTES:
  [u8; 32]`, the same digest as `SCHEMA_SHA256`, as the bytes a binding
  carries.

## 0.13.0 (2026-09-26)

### Security: relation filters and sorting ignored the related model's read policy (GHSA-p55v-6xv5-93p3)

**Affected: 0.2.0 through 0.12.0, Postgres server role
(`include_server_schema!(db = Postgres)`; `include_schema!` before 0.3.0).** Not
every surface below existed in 0.2.0; each was affected from the release that
introduced it.
A relation filter or relation sort reads the related table in a correlated
subquery, and that subquery applied neither the related model's
`@@allow`/`@@deny` read policy nor its `@@soft_delete` filter. Any caller who
could list a model could therefore test, and order by, column values of related
rows they are not allowed to read: rows that `?include=` correctly returns as
`null`, and tombstoned rows. With `startsWith`, a hidden string column could be
recovered one character at a time. Every surface that builds such a subquery was
affected: REST list query parameters, `where=`, `or=` and `sort=`; RPC
`model.<M>.list` (`filters`, `where`, `or`, `sort`); `@@paged` `total_count`; the
typed Rust builder (`post::author().email().eq(..)`, `.asc()`/`.desc()`); to-one
paths, to-many `some`/`every`/`none`, multi-hop paths, and every operator.

**Fixed:** every relation subquery now applies the related model's list-slot
read policy and soft-delete filter, the same scope `find_many` and `?include=`
apply to that model. **A related row the caller cannot read behaves as if it did
not exist**, matching `?include=`: a to-one filter never matches it (`ne` and
`isNull` included), `none` and `every` over only hidden children are vacuously
true, and a relation sort key through it reads as `NULL` (sorted last). Each hop
of a multi-hop path applies its own model's scope. `preview_scoped_sql` renders
the same scope it executes. `update_many` and `delete_many` accept relation
filters too (in process only, not on the wire), and they now apply the related
model's **read** scope in those subqueries as well.

**Also fixed: self-relations.** A relation whose related table is its own table
(`manager User? @relation(fields:[managerId], references:[id])`) rendered as
`FROM users WHERE users.id = users.manager_id`, which compares the inner row
with itself instead of with the row being filtered. Relation filters and sorts
over a self-relation, **and read policies that traverse one** (`@@allow("read",
manager.name == ...)`), were evaluated uncorrelated: they matched every row or
none, depending on whether some row referenced itself. On the server role they
now correlate through the outer row. Audit any policy that traverses a
self-relation: it may have admitted rows it should not have.

**Breaking changes** (pre-1.0):

- **A relation filter or sort through a model with no read `@@allow` now matches
  nothing.** Such a model is default-deny for direct reads, and now for relation
  paths too. If you filter or sort through a model that has no read rule, add
  the `@@allow("read", ...)` that describes who may see it.
- **Every public constructor of a relation hop takes the related model's
  scope**, a new `RelatedReadScope`. There is no default:
  `FilterExpr::relation`, `relation_some`, `relation_every`, `relation_none`,
  `RelationFilter::new` and `RelationHop::new` take it as a new last argument,
  `OrderClause::relation_scalar` just before `direction`. The new `scope` field
  on `RelationFilter` and `RelationHop` is public, so struct literals must set
  it too. Pass `<RELATED>_MODEL.related_read_scope()` (a new `const fn` on
  `ModelDescriptor`). `RelatedReadScope::Unscoped` is the named escape hatch for
  trusted server code that deliberately reads the raw related table. Never use
  it for a filter or sort whose values a caller controls.
- `OrderClause::relation_scalar(parent_table, parent_column, related_table,
  related_column, column, scope, direction)` takes the terminal **column** instead
  of a pre-rendered `value_sql` string. Multi-hop sorts use the new
  `OrderClause::relation_path(&hops, column, direction)`.
  `OrderTarget::RelationScalar` is now `{ hops, column }`. `order_value_sql` is
  unchanged but no longer used by generated server code: it renders no scope and
  mis-correlates self-relations, so do not build a server-side sort from it.
- `preview_scoped_sql` now numbers binds like the executed query when a policy
  has both deny and allow rules (deny first), and renders a deny-only policy as
  `(NOT (...) AND (FALSE))` as it executes. `preview_sql` (without a context)
  still renders no authorization scope, neither the root model's nor a related
  model's.

**Unchanged:** `@@internal("read")` only removes a model's own routes. Relation
paths and `?include=` through an internal model are still governed by its read
policy. The embedded role (`include_embedded_schema!`) enforces no policy by
design; its relation subqueries ignore the scope, as before. That includes the
soft-delete filter: an embedded relation filter or sort still sees tombstoned
related rows, although embedded `find_*` hides them. The self-relation fix is
not applied there either: embedded relation filters and sorts over a
self-relation are still uncorrelated. The client role passes
`RelatedReadScope::Unscoped`, since it renders no SQL.

**Operator guidance:** upgrade. No schema change is needed unless you filter or
sort through a model with no read `@@allow` (first breaking change). Afterwards,
list endpoints that filter or sort through a related model return only what the
caller could see through `?include=`. Clients that relied on filtering through
rows they cannot read will see fewer results. That is the fix, not a
regression. Before upgrading, you can check exposure by searching logs for
list requests with dotted filter or sort keys (`?author.email=`, `where=`,
`sort=author.`) against models whose related models have row-level read
policies or `@@soft_delete`. RPC `model.<M>.list` carries the same keys in its
POST body, which access logs usually do not record.

### Fix: generated clients call an `@api_version` procedure at its versioned path — behaviour change for REST clients

**The bug.** A procedure declared `@api_version("v2")` is mounted by the
generated server at `/v2/$procs/<name>`. The generated TypeScript, Rust and
Dart clients all called `/$procs/<name>`, which the server never registers,
so every call to a versioned procedure from a generated client got a `404`.
The WireMock stub generator (`cratestack generate-wiremock`) had the same
hardcoded path.

The server's own `RouteTransportDescriptor` (`axum::ROUTE_TRANSPORTS`) was
also wrong. It named `/$procs/<name>` while the router mounted
`/v2/$procs/<name>`. The REST idempotency and rate-limit resolvers match
`MatchedPath` against that descriptor. For a versioned procedure every
lookup missed and resolved as *unresolved*, which fails closed. So
`@no_idempotency` had no effect on a versioned REST procedure: it was always
reserved (`cratestack-api`'s `api_version_op_resolver.rs` proves this through
the real generated router). `@no_rate_limit` went through the same lookup
(`build_rest_ops_filter` is a projection of the resolver) and was always
rate-limited. That follows from the shared lookup; it is not separately
tested, because `cratestack-api` does not forward the `rate_limit` feature.

**The fix.** There is now one derivation,
`cratestack_core::procedure_route::procedure_rest_route_path`, alongside
`procedure_api_version`. The server router, the route descriptor, the Rust,
TypeScript (fetch client, TanStack, SWR, RTK) and Dart (default and
riverpod) clients, and the WireMock generator all call it, so the path the
server mounts and the path a client calls can no longer drift apart. This
follows the approach cratestack#345 took for model routes
(`cratestack_core::route_naming`).

**`transport rpc` is unchanged, on purpose.** An RPC procedure is addressed
by its op id `procedure.<name>`. The server's dispatch arm and every RPC
client already built that same op id with no version in it, and procedure
names are unique per schema, so the op id is unambiguous. The RPC side was
consistent before this fix, and a new end-to-end test now pins that.

**Behaviour change.** Regenerate your TypeScript and Dart clients and
WireMock stubs, and rebuild crates that use `include_client_schema!`. After
that, calls to `@api_version` procedures go to `/<version>/$procs/<name>`.
If you worked around the 404 by serving the unversioned path yourself (a
proxy rewrite, a hand-mounted alias route, or a stub at `/$procs/<name>`),
the regenerated client no longer calls that path. Also, on a versioned
REST procedure, `@no_idempotency` and `@no_rate_limit` now take effect.
Before this fix they were silently ignored and the protection always
applied. Unversioned procedures and every RPC path are byte-for-byte
unchanged, and so are the committed example clients (no example declares
`@api_version`).

### Security: `@server_only` fields were sent by `@computed` procedure outputs, and any request could filter or sort by them (GHSA-ch54-jqw2-vpp5)

One advisory, two issues.

**1. A procedure returning a model with a `@computed` field sent that model's
`@server_only` fields.** A procedure whose output is, or contains, a model
that has a `@computed` field put every `@server_only` field of that model in
its response. A probe returned
`{"id":1,"label":"L","name":"n","secret":"HUNTER2"}` for a `secret String
@server_only`. The output is built field by field by the generated
`compose_<owner>_value` helper, not by serde, so the struct's `#[serde(skip)]`
never ran, and the helper's field list kept `@server_only` fields. That
affected every shape that composes: the model itself, `T?`, `T[]`, `Page<T>`,
and a `type` that embeds the model, directly or in a list. The transports
affected are `POST /$procs/<name>` and `POST /rpc/procedure.<name>`, including
`/rpc/batch`, under every codec. It shipped with `@computed` in #719, so
**v0.8.11 through v0.12.0 are affected**. MCP `tools/call` shared the path
(ADR 0002 Q7) but has not been released.

Not affected by this issue: model get and list responses, `?fields=`,
`?include=` (both directions), MCP resources, and `@@subscribe` events. All of
these go through serde or already left the field out. `@stream` cannot return
a model with a `@computed` field. A model without a `@computed` field was
never affected. `tests/server_only_outbound.rs` and
`tests/server_only_outbound_mcp.rs` in `cratestack-pg` now pin every path in
both lists.

**2. Any request could filter and sort by a `@server_only` field, on any
model.** The value was never sent, but it could be tested. `GET
/<plural>?secret=HUNTER2` answered the row where `?secret=WRONG` answered `[]`.
`?secret__startsWith=H`, then `HU`, rebuilt the value one character at a time,
and `?sort=secret` ordered the rows by it. Every operator the field's type
offers was open (`__eq`, `__ne`, `__in`, `__lt`, `__lte`, `__gt`, `__gte`,
`__contains`, `__startsWith`, `__isNull`), and so were the `where=` and `or=`
grammars, relation paths such as `?owner.secret=` and `?pets.some.token=`, and
`?sort=owner.secret`. RPC's `model.<Model>.list` re-enters the same parser
through its `filters`, `where`, `or` and `sort` slots. A `FindMany<Model>`
procedure argument accepted the field in `where` and `orderBy`. The keys were
taken from every stored field, `@server_only` included, since `@server_only`
shipped, so **v0.2.0 through v0.12.0 are affected**: REST lists since v0.2.0,
RPC lists since v0.3.3, and `FindMany` since v0.7.0. MCP resources pass only
`limit` and `offset` and were not affected.

Such a key is now refused exactly as a field the model does not declare, so
the refusal does not reveal that the field exists either: `400 unsupported
query filter`, `422 unsupported sort field`, a `FindMany` `where` key that is
ignored, and a `FindMany` sort field that does not decode.
`tests/server_only_query.rs` in `cratestack-pg` pins 152 cases over REST and
RPC.

**Behaviour changes:**

- `includeFields[<relation>]` naming a `@server_only` field is now refused, as
  `?fields=` already was. It never sent the value (it answered `{}`), but it
  was accepted.
- The generated `<Model>Where` and `<Model>SortField` no longer have a member
  for a `@server_only` field. That holds in Rust (`include_server_schema!` and
  `include_client_schema!`) and in the Dart client; the TypeScript client
  never had one. Code that set such a member no longer compiles. Server code
  that needs to filter or sort by the field, such as a lookup by a hashed
  token, keeps the typed builders: `<model>::<field>().eq(..)` and
  `.order_by(<model>::<field>().asc())` are unchanged, and read no request.

**Action:** upgrade. Then treat as disclosed every `@server_only` value of a
model with a `@computed` field, to any caller that could reach a procedure
returning that model (issue 1). Treat as disclosed every `@server_only` value
of every model to any caller that could list the model or call a
`FindMany<Model>` procedure (issue 2). If such a field holds a credential,
token or hash, rotate it: a rebuilt hash can be attacked offline. The
generated Dart model class declares and decodes `@server_only` fields too, so a
value an affected server sent may also be in client-side state or logs. If the
server runs `IdempotencyLayer`, a response it stored for replay before the
upgrade still carries the value and is replayed as stored until the record
expires: clear the idempotency store (SQL table or Redis keys), or wait out its
TTL, before relying on issue 1 being closed.

### `cratestack-cose`'s `auth` feature; COSE enrolment leaves `cratestack-auth`, and `DeviceKeyResolver` gains a required method — breaking (#1005)

**The second half of #1005.** `cratestack-cose` gains an off-by-default `auth`
feature, `cratestack_cose::auth`, which is its only edge to `cratestack-auth`
(L2 -> L1; the edge points cose -> auth, never back). Without the feature the
crate still depends on `cratestack-core` alone, so clients and the wasm/napi
builds do not inherit auth's Redis, reqwest and rustls graph. A CI step asserts
it with `cargo tree`.

**Breaking, `cratestack-auth`:**

- **`build_cose_enroll_response` and `parse_cose_enroll_response` moved** to
  `cratestack_cose::auth` (enable `cratestack-cose`'s `auth` feature). The code
  moved unchanged: a golden byte vector, pinned in `cratestack-auth` before the
  move, passes unchanged after it. Signatures, errors (`AuthError`) and the
  `CRATESTACK_AUTH_CHALLENGE_SIGNING_KEY` fail-closed rule are the same;
  `ENROLL_CHALLENGE_COSE_KID`, `CHALLENGE_SIGNING_KEY_ENV` and `EnrollResponse`
  stay in `cratestack-auth`. Migration: add the dependency with the feature,

  ```toml
  cratestack-cose = { version = "…", features = ["auth"] } # this release's version
  ```

  and change the import from `cratestack_auth::{build,parse}_cose_enroll_response`
  to `cratestack_cose::auth::{build,parse}_cose_enroll_response`. The enrolment
  challenge keeps its legacy shape (alg `-8`, the 35-byte `kid`, empty AAD) on
  its own `coset` code path; the envelope's strict opener is not loosened for
  it. `cratestack-auth` no longer depends on `coset` or `minicbor-serde`.
- **`DeviceKeyResolver` has a new required method,
  `lookup_device_verifying_keys_by_thumbprint(&self, kid_prefix: &[u8]) ->
  Result<Vec<VerifyingKey>, AuthError>`**: every active device key whose RFC
  9679 thumbprint (`cratestack_cose::thumbprint::okp_ed25519_thumbprint`)
  starts with the 8-byte COSE `kid`, `Ok(vec![])` for none, `Err` only for a
  backend failure. It has no default on purpose: a provided "no keys" would
  compile and then refuse every COSE device request without a word.
  Implementations that serve no COSE traffic return `Ok(Vec::new())`.
  Migration for implementors that do: at enrolment, store the key's 8-byte
  prefix next to it,
  `cratestack_cose::thumbprint::kid_from_thumbprint(&cratestack_cose::thumbprint::okp_ed25519_thumbprint(vk.as_bytes()))`
  (`vk` the device's `ed25519_dalek::VerifyingKey`), and index it. That needs
  `cratestack-cose` **without** any feature (`cratestack-auth` does not depend
  on it). `kid_prefix` is always exactly 8 bytes. Return only *active* keys:
  extra active keys are harmless (the opener re-checks each candidate's `kid`),
  but a revoked or disabled key returned here has the right thumbprint, so the
  device it belonged to keeps signing. Status filtering is the implementor's
  job alone.

**New, `cratestack_cose::auth`:**

- **`ServiceKeySigner`**: a `ServiceSigningKey` as an Ed25519 (`-19`)
  `CoseSigner`, streaming like `Ed25519Signer` and byte-identical to it. Its
  COSE `kid` is the thumbprint prefix of the key, not the human JWKS label
  `ServiceSigningKey::kid()`.
- **`DeviceKeyCoseResolver`**: a `DeviceKeyResolver` as a
  `CoseVerifierResolver`. Only Ed25519 is resolved (any other `alg` gets no
  candidate and no registry lookup); an unknown or revoked device is the coarse
  `401`; a registry error is a `500` whose detail stays server-side. The
  opener's per-candidate `kid` check still applies, so a registry that returns
  extra keys cannot let one device sign as another. A `kid` of any length but
  8 bytes gets no candidate and no registry lookup.
- **`AuthNonceStore`**: `cratestack-auth`'s nonce store, in-memory or Redis, as
  core's `NonceStore`, so replicas share `(kid, cti)` replay state through one
  atomic `SET NX EX`. The key is
  `cratestack:signature-nonce:cose-envelope:cose:<hex kid>:<hex cti>`. It lives
  until at least `iat + 2·skew + 1` and at most one second longer (auth's store
  rounds its TTL down, so the bridge adds a second). A reuse is "seen"; any
  other store error is a `500`, never "new". `AuthNonceStore::redis("")` is an
  error rather than a silent in-memory fallback. An `expires_at` whose
  deadline (`+ 1 s`) is out of `DateTime` range is a `500`, not a panic in
  auth's store. Tested against a real Redis (testcontainers, in the
  `tests (redis)` job): a replay is refused within the window and across two
  replicas, a distinct `cti` is accepted, and the key is gone after its TTL.

  **Deploying it.** Run the nonce Redis with `maxmemory-policy noeviction`; an
  evicting policy can drop a live nonce and let its message be replayed. Redis
  replicates asynchronously, so a failover can lose a recent `SET` and reopen
  the replay window for that nonce. Signed requests claim their nonces in the
  same `{key_id}:{nonce}` keyspace when they share the store, so do not issue
  signed-request key ids that are `cose-envelope` or start with
  `cose-envelope:` (a collision only ever refuses a request, never accepts
  one). Known limitation: auth's Redis store opens a new connection for every
  claim (#1070).

`just lint` and `test-ci-host` / `test-ci-redis` now build and run the feature,
which no workspace member turns on.

### MCP phase 6: an example service, and a conformance run with the official MCP Inspector (#1041)

- **`examples/mcp-operator`** is a Postgres-backed schema served to agents. It has
  a query tool (`recent_posts`), a mutation tool whose `@allow` admits editors
  only (`publish_post`), and a read-only `@@mcp(resource: "posts")` model under
  an `mcp` block with `name = "blog"` and `expose = [tools, resources]`. It
  runs over **stdio**, where the caller is a token verified from the
  environment and there is no default identity, and over **Streamable HTTP**,
  behind an example
  audience-checking `AuthProvider` with RFC 9728 metadata. The provider
  (`src/token.rs`) is example code, not a published API: CrateStack v1 ships
  no generic OAuth provider (ADR 0002 Q5). The example is its own
  `[workspace]` root. As a member, its `mcp` feature would be unified into
  every `--workspace` build.
- **`just mcp-conformance`** drives the example with a real third-party client:
  `@modelcontextprotocol/inspector` 2.8.0, the official Inspector CLI, built on
  `@modelcontextprotocol/client` 2.0.0. The client and its whole dependency
  tree are pinned by a committed `package-lock.json`, with an integrity hash
  for every package, and installed with `npm ci --ignore-scripts` into a
  throwaway directory. Over both transports, the client negotiates protocol
  **2026-07-28** through `server/discover`. The run covers:
  - `tools/list`;
  - a successful `tools/call`;
  - a policy-denied `tools/call` (an `isError` result carrying REST's
    `FORBIDDEN` envelope), then proof that it never ran;
  - `resources/list`;
  - `resources/read` for a record, for a collection, and for a hidden row,
    which answers exactly like a missing one;
  - the refusals: no token (a stdio server does not even start), a token for
    another audience, and a legacy `initialize` client.

  It fails unless all 26 expected cases ran and passed. It starts a throwaway
  `postgres:18-alpine` container unless `MCP_CONFORMANCE_DATABASE_URL` is set.
  CI runs it in the new `mcp-example` job, with the example's rustfmt, clippy,
  and Postgres-backed tests (`CRATESTACK_REQUIRE_DB=1`).
- **`docs/design/mcp-security-test-plan.md`** maps each of ADR 0002's 13
  security requirements, and the ones phases 3 to 5 added, to the tests that
  prove them. It names what no test proves, and the release blockers still
  open.

### `cratestack-cose`: unary COSE_Sign1 / COSE_Mac0 envelope, first half (#1005)

**A new L2 crate implements ADR 0006's unary envelope.** `CoseEnvelope`
implements `cratestack_core::CratestackEnvelope` (#1004). A signed body is the
codec's output wrapped as a COSE_Sign1 (tag 18) or COSE_Mac0 (tag 17) and bound
to its request through external AAD. The AAD is rebuilt on both sides and never
sent. Nothing calls the envelope yet: the router and client wiring is #1006 and
#1007, so no service changes behaviour. Its only workspace dependency is
`cratestack-core`, and it compiles for `wasm32-unknown-unknown` (a CI step
checks it).

```rust
let server = CoseEnvelope::server(CoseMode::Sign1, signer, resolver, nonce_store).build()?;
let opened = server.open_request(body, &binding).await?; // no CratestackContext needed
let sealed = server.seal_response_value(&CborCodec, &row, &response_binding).await?;
```

- **Algorithms.** Sign1 uses Ed25519 (`-19`, the default) or ESP256 (`-9`).
  Mac0 uses HMAC 256/64 (`4`) or 256/256 (`5`), with random secrets of at
  least 32 bytes. Everything else is refused, including the deprecated
  `-8`/`-7`. **Each key verifies exactly one algorithm**: an HMAC key carries
  the algorithm it was configured for, so a secret deployed for 256/256 never
  accepts a 64-bit tag. **ESP256 signatures are low-`s` only**: the sealer
  normalises whatever the signer returns (in process, KMS or WebCrypto), and
  the opener refuses a high `s`, so no third party can re-spell a signed
  message. **Ed25519 verification is exactly `verify_strict`'s**: canonical
  `S`, and no small-order `R` or key (mixed-order ones are accepted, as
  `verify_strict` accepts them). `S < L` is checked by the crate itself, so
  a build that enables `ed25519-dalek/legacy_compatibility` (which weakens
  `verify_strict` to accept the `S + L` twin) does not weaken it.
- **Wire format.** The protected header is `{1: alg, 4: kid, ? 15: {6: iat,
  7: cti}}`, with claims on requests only. The unprotected header is always
  empty. The `kid` is the first 8 bytes of the key's RFC 9679 thumbprint, and
  a key verifies only a message carrying its own `kid`. The parser accepts
  only the one deterministic encoding it emits. The emitted bytes are
  compared byte for byte with what `coset` builds for the same inputs, and
  `coset` parses and verifies them; the strict parser itself is not compared
  with anything, it is tested directly.
- **AAD.** `[1, audience, method, route, path_params, query / null,
  schema_sha, payload_type, ? request_kind, ? request_digest, ? status]`.
  `audience` is the receiving service's configured id (not the `Host`
  header): a request sealed for one service is refused by another sharing
  its schema and route, and a Mac0 request cannot be reflected back to the
  service that sent it, **provided the service's inbound audience differs
  from the audience it seals its outbound requests for** (one name for both
  directions, such as `internal`, gives that up). An empty audience is local
  misuse (a `500`) when sealing and when opening. An empty query binds as
  `null`. A response carries `request_kind`, `request_digest` and `status`
  together; a request carries none of them.
- **`request_kind` (maintainer decision, 2026-09-25).** The two request
  digests were not domain-separated: a signed request `C` re-presented as an
  unsigned request with nonce `C[..16]` and body `C[16..]` has the same
  digest, and the server's answer to that twin verified at the client as the
  answer to `C`. The response AAD now binds `0` (unsigned: the digest is
  `SHA-256(nonce ‖ payload)`) or `1` (signed: `SHA-256(COSE bytes)`), and
  `request_digest` / `request_digest_unsigned` return the digest together
  with its kind (core's `RequestDigest`).
- **Responses to unsigned requests.** A client sends `Cratestack-Nonce` (16
  random bytes, unpadded base64url, 22 characters) on requests whose response
  it verifies. For an unsigned request the response is bound to
  `SHA-256(nonce ‖ payload)`, so a signed answer to one `GET` is not the
  answer to the next `GET` of that URL. `RequestNonce` parses the header
  strictly; `request_digest_unsigned` computes the digest. The nonce costs a
  request header of about 40 bytes and no bytes in the COSE message.
  Sending and reading the header is #1006/#1007.
- **Principal.** `open` records a `VerifiedSigner` naming the key that
  verified: its full thumbprint, its `kid` (a copy, so the context does not
  keep the body alive) and its algorithm. The typed `open_request` /
  `open_response` return an `Opened` with the same facts (`thumbprint`,
  `kid: [u8; 8]`, `alg`, and `iat`/`cti` for a request); its `Debug` prints
  the payload's length, not its bytes. A resolver that returns more keys
  than the `kid` names cannot make one key sign as another.
- **Encoding in place.** `seal_value` (the new provided
  `CratestackEnvelope` method) and `seal_request_value` /
  `seal_response_value` encode the payload straight into the message buffer
  through `CratestackCodec::encode_into`, as ADR 0006 §1 describes. A codec
  that replaces or rewrites the buffer instead of appending is refused as
  misuse (a `500`), not a panic. For in-process signers (HMAC, ESP256 and
  Ed25519) the signature is computed over the to-be-signed structure in
  pieces, with no copy of the payload; Ed25519 runs both PureEdDSA passes
  over the pieces through `ed25519-dalek`'s `MultipartSigner` (maintainer
  decision, 2026-09-25; the same two-pass computation as its `hazmat`
  streaming, with no `hazmat` feature enabled), and its signatures are byte
  for byte those of contiguous signing. A KMS or HSM signer keeps the
  default `sign_chunks` and is handed the structure in one buffer.
  Verification never builds it contiguously. `seal` with already-encoded
  bytes copies them in once.
- **Replay.** `nonce` mode: `iat` within a 300 s skew (configurable), and
  `(kid, cti)` recorded in core's `NonceStore` only after the signature
  verifies. Entries are kept for twice the skew plus a second, so a replica
  whose clock disagrees with the store's cannot reopen a replay window. A
  skew too large for that expiry to be a valid time is refused by `build()`.
- **Keys.** `CoseVerifyKey` is opaque (built from and read back as bytes, no
  `ed25519-dalek`/`p256` types in the API). `KeyProviderMacKeys` loads Mac0
  keys from core's `KeyProvider` by string key id and precomputes their
  thumbprints. `HmacSecret` is wiped on drop.
- **Errors.** Every failed check is the same `401`. A failing key resolver,
  nonce store or signer is a `500`, and so is local misuse (a binding of the
  wrong shape, an empty audience, a clock or `cti` source returning
  nonsense, a codec that breaks `encode_into`'s contract).
- **Vectors.** `crates/cratestack-cose/tests/vectors/` holds the fixed test
  keys (one entry per verification key, each with its algorithm), a
  reconstructed 112-byte payment fixture, 33 unary cases in hex (requests,
  responses linked to their request, error responses, responses to unsigned
  `GET`s with their nonce, the empty-query case), each with its protected
  header, to-be-signed bytes, the key that verifies it and, for requests, the
  verifier's clock and skew, and 20 must-reject cases (each with its
  verifier's mode, keys, clock and skew) for the wasm, napi, TypeScript and
  Dart bindings. ESP256 senders must emit low-`s`. The measured sizes match
  ADR 0006: 153 / 178 / 210 B for Mac0 64, Mac0 256 and a Sign1 request with
  a 2-byte `cti`, 167 / 192 / 224 B with the 16-byte `cti` P0 sends, and
  197 B for a Sign1 response. `audience` and `request_kind` live in the AAD
  and add no bytes to the message.

Two departures from the ADR's sketch. The outer structure is emitted and
parsed by hand, because `coset` can neither encode in place nor parse
strictly. Algorithms are a closed `CoseAlg` rather than
`coset::iana::Algorithm`.

Not in this entry: the `auth` feature (the `cratestack-auth` adapters, the
Redis nonce bridge and the move of the enrolment code), which is the second
half of #1005.

### `Binding` gains `audience` and a `ResponseBinding`, `VerifiedSigner` names the verifying key — breaking; `encode_into` / `seal_value` hooks (#1005)

**Three breaking changes to types #1004 introduced, and two provided trait
methods**, all from the maintainer's decisions on the #1005 security reviews
(2026-09-24 and 2026-09-25). They amend the #1004 entry below. Nothing
outside core and `cratestack-cose` uses these types yet.

- **`Binding` has a new public field, `audience: Cow<'a, str>`**, the
  configured logical id of the receiving service. Every struct literal needs
  it. `into_owned()` carries it, and `NoEnvelope` still allocates nothing
  (its counting-allocator test now borrows an audience too). The
  `request_digest` of a response to an unsigned request is now documented as
  SHA-256 of the client's `Cratestack-Nonce` followed by the payload.
- **`Binding::request_digest` and `Binding::status` are replaced by
  `response: Option<ResponseBinding>`**, where `ResponseBinding { request:
  RequestDigest { kind: RequestKind, digest }, status }`. `RequestKind`
  (`Unsigned` = 0, `Signed` = 1) records how the digest was computed, which
  the response AAD now binds (see the `cratestack-cose` entry). One `Option`
  instead of one per field makes a half-built response binding
  unrepresentable, so the run-time check for it is gone. `NoEnvelope` still
  allocates nothing, and `Binding` stays covariant.
- **`VerifiedSigner::new(kid, thumbprint, alg)`** replaces
  `VerifiedSigner::new(kid)`: a signer is recorded with the full RFC 9679
  thumbprint of the key that verified and its IANA COSE algorithm value (a
  raw `i64`, so core does not depend on `cratestack-cose`). New accessors are
  `thumbprint()` and `alg()`. A principal should key on the thumbprint,
  because 8-byte `kid`s can collide. The `kid` should be passed as a copy,
  not a slice of the received body, which would keep the body alive as long
  as the context.
- **`CratestackCodec::encode_into(&self, value, out: &mut Vec<u8>)`**, a
  provided method, appends the encoding to `out`. The default encodes and
  copies. `CborCodec` and `JsonCodec` override it to write directly.
- **`CratestackEnvelope::seal_value(&self, codec, value, bind)`**, a provided
  method, encodes and seals in one call. The default is `codec.encode` then
  `seal`. `cratestack-cose` overrides it to encode in place.

### MCP phase 5: `@@mcp(resource: ...)` models are read-only resources, with REST's visibility (#1040)

**With the `mcp` feature of `cratestack-pg` on, `include_server_schema!` now
serves `@@mcp(resource: "<segment>")` models instead of refusing them** (the
phase-1 release gate is lifted for resources; without the feature, the Q4
message is unchanged). The same generated table serves them:
`cratestack_schema::mcp::tools(db, registry, resolvers)`.

- **URIs, named by a new `name` key.** `resources/templates/list` offers
  `cratestack://<name>/<segment>/{id}` and
  `cratestack://<name>/<segment>{?limit,cursor}`; `resources/list` offers
  `cratestack://<name>/<segment>`. `<segment>` is the author's `@@mcp(resource:
  ...)`; `<name>` is the block's own `name` (maintainer decision on #1040), so a
  URI stays the same when the `.cstack` file is renamed or moved, and two
  servers whose files share a name no longer collide:

  ```cstack
  mcp {
    name = "blog"
    expose = [tools, resources]
  }
  ```

  `name` is required when `expose` lists `resources`.

  `name` is the URI's host, so it is a DNS label: a quoted string of
  lowercase ASCII letters, digits and `-`, 1 to 63 characters, not starting
  or ending with `-` (`a-b` is fine; `-blog`, `blog-` and a 64-character name
  are not). Two rules go further (maintainer decisions on #1040): no `--` as
  the 3rd and 4th characters, the form IDNA reserves (RFC 5891 § 4.2.3.1),
  so `xn--blog` and `ab--c` are refused while `a--b` and `abc--d` are not;
  and at least one letter, so `127` and `2026` are refused while `v2` and
  `3d-shop` are not. The parser refuses it missing when resources are exposed,
  malformed (one error per broken rule, naming it), set twice, or present
  when they are not (only resource URIs read it, so there it would be
  inert). The LSP completes `name = "..."` with the rule in its detail, and
  its hover shows the URIs it produces. No table or model name appears in any URI. The scheme is matched
  case-insensitively, per RFC 3986 § 3.1 (`CRATESTACK://blog/posts/1` reads the
  same record); the name, segment and id are matched exactly.
- **Same read path as REST.** A record is `find_unique(id).run(ctx)`, a page is
  REST's own list builder (primary-key order), and both render through REST's
  serializer, so the JSON is exactly REST's `GET` body: `@server_only` fields
  omitted, `@computed` fields resolved. `@@allow("read", ...)` is in the SQL,
  in the `WHERE` before `ORDER BY ... LIMIT ... OFFSET`.
- **No existence oracle.** An unknown resource, a missing id, an id that is not
  a valid key and a row the caller may not read all answer the same JSON-RPC
  error, byte for byte: `-32602` `"resource not found"`.
- **An id is one URI path segment** (RFC 3986 `pchar`: letters, digits,
  `-._~!$&'()*+,;=:@`, and `%XX`). An id with any other raw character (a
  space, a control, `"`, `<`, `>`, non-ASCII, ...) is that same "resource not
  found" and never reaches the database; percent-encode it instead
  (`cratestack://blog/notes/a%20b` reads id `a b`).
- **Pages** are `{"items": [...], "nextCursor": "..."}` (no `nextCursor` on the
  last page). `limit` defaults to 50 and is clamped, not refused, at 200 or the
  model's `max_page_size:`. The cursor is opaque and bound to its resource; one
  this server did not issue for it is `-32602`.
- **Whose rows, whose bucket.** A read runs as the call's own caller: the
  context passed to `StdioServer::new`, or, over Streamable HTTP (phase 4),
  the one your `AuthProvider` built for that request, so two tokens reading
  the same collection each see only their own visible rows. `resources/list`
  and `resources/templates/list` sit behind the same HTTP guard, and so do
  `tools/list` and `prompts/list` (always empty) now: every list method
  resolves the guard's caller and fails closed (`-32603`) on a request that
  reached the handler without one. So do `server/discover` and
  `completion/complete` (always empty), although neither answer depends on
  who asks: `rmcp`'s defaults answered both below the guard, and they are
  now overridden to resolve the caller first. Nothing changes over stdio.
- **Caching and admission.** Every result is `cacheScope: private`, `ttlMs: 0`.
  Reads pass the same rate-limit admission as tool calls, charged to the same
  per-caller bucket (`mcp:<id>` for a user, `mcp-system:<id>` for a system
  caller) under the same `StoreErrorPolicy`; a throttled read is `-32603` with
  `data.code = "TOO_MANY_REQUESTS"`.
- **New compile errors**, in both feature states: `@@mcp` on a model whose
  `@@internal(...)` hides `get` or `list`; and `@@mcp` on a model whose `@id` is
  not `String`, `Cuid`, `Int` or `Uuid`. The schema file's name no longer
  matters to MCP at all.
- **IR.** `McpConfig` gains `name: Option<McpName>` (the value and the span of
  its entry); `serde(default)`, so an older IR snapshot still deserializes.
- **`cratestack-mcp` API.** `McpTools` gains `resources()`, `read_record` and
  `read_page`, all defaulted, so hand-written tool tables compile unchanged.
  New: `ResourceDescriptor` (`name`, the URI's host; `segment`;
  `max_page_size`; the two admission descriptors), `DEFAULT_PAGE_SIZE`,
  `RESOURCE_SCHEME`.
- **Not in this release:** schema-metadata resources (ADR 0002 § Resources),
  relation traversal in URIs, `subscriptions/listen`.

### MCP phase 4: Streamable HTTP, authenticated by your `AuthProvider`, with RFC 9728 metadata and an enforced Origin allowlist (#1039)

**The MCP server can now be mounted on your axum router.** The same generated
tool table phase 3 served over stdio, behind the `AuthProvider` your REST and
RPC routers already use:

```rust
use cratestack::mcp::{ProtectedResource, StreamableHttpServer};

let resource = ProtectedResource::new("https://api.example.com/mcp", ["https://auth.example.com"])
    .with_scopes(["mcp:tools"]); // optional
let mcp = StreamableHttpServer::builder(
    cratestack_schema::mcp::tools(db, registry, resolvers),
    auth_provider,                // required: your AuthProvider
    ["https://app.example.com"],  // required: browser origins; empty is refused
    resource,
)
.with_executor(executor)          // optional: L3 admission, as over stdio
.build()?;
let app = Router::new()
    .nest_service("/mcp", mcp.service())
    .merge(mcp.metadata_router()); // at the root, even when the endpoint is nested
```

- **Order of checks, each before the next.** A foreign `Origin` gets 403, before
  any MCP handling. A method other than `POST` gets 405 (`Allow: POST`). An
  access token in the query string (`?access_token=`, which MCP forbids) gets
  400 with `error="invalid_request"`, whether or not your provider would read
  it there. So does an ambiguous or malformed `Authorization` (two headers,
  or `Bearer` with no token). A request without `Authorization: Bearer` gets
  401 with `WWW-Authenticate: Bearer resource_metadata="<url>"`, plus
  `scope="..."` when scopes are configured. A body over 4 MiB gets 413. Your provider then runs. A
  refusal, or a context that is not authenticated (a REST provider may return
  `anonymous()` for a token it does not know), gets 401 with
  `error="invalid_token"`; a provider `Forbidden` gets 403 with
  `insufficient_scope`; a provider 5xx passes through with REST's envelope and no
  challenge. A second value of `MCP-Protocol-Version`, `Mcp-Method`, `Mcp-Name`
  or an `Mcp-Param-*` header gets 400 / `-32020`: `rmcp` compares only the
  first value with the body, and a proxy may act on another. Only then does
  `rmcp` see the request: its `Host` check, its own Origin check, and
  `MCP-Protocol-Version`/`Mcp-Method`/`Mcp-Name` against the body (400 /
  `-32020`).
- **Origin, twice.** `rmcp` turns its Origin check off when the list is empty,
  so the list is a required argument, `build()` refuses an empty or malformed
  one, the guard checks it first (RFC 6454 tuple: scheme, host, port, with the
  default port filled in), and `rmcp`'s `validate_empty_origin_allowlist` is on
  as well, fed the list without default ports (browsers never send one, and
  `rmcp` compares ports literally). A request with no `Origin` passes:
  non-browser clients send none.
- **`Host`** defaults to the resource identifier's `host[:port]`, not `rmcp`'s
  loopback-only default, which would refuse every request to a deployed
  service. `with_allowed_hosts` overrides it, for a proxy that rewrites `Host`.
- **RFC 9728 metadata** (`resource`, `authorization_servers`,
  `bearer_methods_supported`, `scopes_supported`) is served at
  `/.well-known/oauth-protected-resource<resource path>` and at the root form.
  Every URL is derived from the resource identifier, never from the request,
  so a mount under `Router::nest` is described correctly. The identifier's path
  is also the `path` your provider sees, as REST passes the declared route.
- **Audience is your provider's job.** MCP requires a resource server to refuse
  a token minted for another resource, and only your provider knows your token
  format. CrateStack ships no generic OAuth access-token provider in v1 (ADR 0002
  Q5); `cratestack-mcp`'s `tests/support/token.rs` is an example that checks
  `aud`.
- **The token goes nowhere.** The guard removes `Authorization` before `rmcp`
  sees the request, so neither `rmcp`, nor a handler, nor anything downstream
  holds it; the call runs under the `CratestackContext` your provider built.
  Nothing logs a header. A provider's error detail is logged with the token cut
  out, in case the provider quoted it.
- **Same admission as stdio.** Rate limiting, idempotency (`_meta` key, Q6) and
  `StoreErrorPolicy` apply exactly as over stdio, keyed by the token's `id`
  claim.
- **2026-07-28 only**, stateless: no sessions, `GET`/`DELETE` are 405, and the
  per-request protocol metadata is required.
- **Changed (maintainer decision on #1039): a `SystemContext`'s admission
  namespace is now `mcp-system:<id>`** (was `mcp:system:<svc>`); a user's stays
  `mcp:<id>`. A token's `id` claim is whatever the token says, so under one
  prefix a token claiming `id = "system:<svc>"` could have replayed that
  service's recorded results. Phase 3 is unreleased, so no released version
  changes. If you run a build of `main` with a shared store, system-context
  idempotency records written before this change no longer replay (a retry
  within the TTL runs again) and their rate-limit buckets start fresh; user
  namespaces are unchanged.

New API, all in `cratestack-mcp` and re-exported as `cratestack::mcp::*`:
`StreamableHttpServer`, `StreamableHttp`, `StreamableHttpService`,
`ProtectedResource`, `HttpConfigError`. `rmcp`'s `transport-streamable-http-server`
feature adds `sse-stream` to an `mcp` build of `cratestack-pg`; an `mcp` build of
`cratestack-api` also gains `tokio-stream` and `rand` 0.10 (with `rand_core` and
`chacha20`), which `cratestack-pg` already had through `sqlx`. `cratestack-mcp` now
also depends directly on `axum`, `bytes`, `http`, `http-body`, `http-body-util`,
`serde_urlencoded` and `tower`, all already in both `mcp` facades' graphs. Without
the `mcp` feature nothing changes.

### `CratestackEnvelope` is async and takes a `Binding` — breaking (#1004)

**The sync `open_request`/`seal_response` envelope trait is gone.**
`cratestack_core::CratestackEnvelope` now has the shape ADR 0006 §1 accepted
(2026-09-24, #1003). It is the seam the COSE envelope (#1005) and its router
wiring (#1006) plug into:

```rust
pub trait CratestackEnvelope: Clone + Send + Sync + 'static {
    fn media_type(&self, shape: BodyShape) -> Option<&'static str>;
    fn seal<'a>(&'a self, payload: Bytes, bind: &'a Binding<'a>)
        -> impl Future<Output = Result<Bytes, CratestackError>> + Send + 'a;
    fn open<'a>(&'a self, body: Bytes, bind: &'a Binding<'a>, ctx: &'a mut CratestackContext)
        -> impl Future<Output = Result<Bytes, CratestackError>> + Send + 'a;
    fn stream_sealer(&self, bind: Binding<'static>) -> Option<Box<dyn StreamSealer>>;
    fn stream_opener(&self, bind: Binding<'static>) -> Option<Box<dyn StreamOpener>>;
}
```

- **`Binding`** holds the COSE external-AAD inputs: method, route (the
  `op_id` for RPC, the route template for REST), `path_params`, query,
  `schema_sha`, payload media type, and for responses the request digest and
  status. It is never sent. Its string fields are `Cow`, so the unary path
  borrows everything, and `into_owned()` produces the `Binding<'static>` a
  stream sealer needs.
- **`path_params`** (a `PathParams`) carries the REST path parameter values
  the router matched, in route-template order, as it decoded them, and is
  empty for RPC. It binds a signed REST response to its resource: with the
  template alone, a signed answer to `GET /accounts/1` would verify as the
  answer to `GET /accounts/2` (ADR 0006 §4, amended while scoping P0).
  `PathParams` is a small `Cow`-like enum rather than
  `Cow<'a, [Cow<'a, str>]>`, which would make `Binding` invariant over its
  lifetime; its borrowed form is `&'a [&'a str]`, so an empty or
  stack-array list allocates nothing.
- **Error contract.** Every failed verification check is the same coarse
  `401` (`unauthenticated`), so the response never says which check failed. A
  backend outage (the key resolver or the nonce store is unreachable) is a
  `500`, logged server-side, so operators can tell an outage from an attack.
- **`open` records the verified key** with the new
  `CratestackContext::record_verified_signer(VerifiedSigner)`. The slot is
  private and `#[serde(skip)]`, so a deserialized context never carries one.
  Recording a signer does not make a context authenticated; #1006 decides
  what it feeds.
- **`StreamSealer`/`StreamOpener`** are provisional. P1 (#1008, #1009)
  finalises them.
- **`NoEnvelope`** returns the same `Bytes` without allocating (a
  counting-allocator test asserts it) and returns `None` from `media_type`.
  It used to answer `application/octet-stream`, which was wrong for CBOR, but
  nothing ever called it.

Three deviations from the ADR's sketch. `seal`/`open` return `impl Future`
rather than `BoxFuture`, because a boxed future is an 80-byte allocation per
call on the unsigned path, and the `Clone` bound already made the trait
non-object-safe. `media_type` returns `Option`, so "no envelope framing" is
`None` instead of a sentinel string. `Binding`'s fields are `Cow`/`PathParams`
with a by-value `schema_sha`, instead of plain borrows, so a stream sealer can
hold a `Binding<'static>`.

**Who breaks:** only code that implemented or called the old trait. No router
or client in this workspace did, so no service changes behaviour. An
implementation ports method by method: `request_content_type` and
`response_content_type` become `media_type`, `open_request` becomes `open`,
and `seal_response` becomes `seal`. Each now takes a `Binding`.
`CratestackContext` gains a private field, which breaks no one, because its
existing private `system` field already ruled out struct literals outside
core.

### MCP phase 3: `@mcp(tool)` procedures are served over stdio, through the same policy check as REST and RPC (#1038)

**A schema's `@mcp(tool)` procedures can now be served to agents.** Turn on the
new `mcp` feature of `cratestack-pg` or `cratestack-api` (ADR 0002 D3;
`cratestack-sqlite` and `cratestack-client` have none), and
`include_server_schema!` generates `cratestack_schema::mcp` instead of
refusing the schema. Serve it over stdio with the caller's identity, which is a
required argument with no default (Q1):

```rust
let ctx = cratestack::SystemContext::for_service("support-agent").into_context();
// or: cratestack::CratestackContext::authenticated(claims_from_a_verified_token)
let tools = cratestack_schema::mcp::tools(db, registry, resolvers);
cratestack::mcp::StdioServer::new(tools, ctx)?.serve().await?;
```

- **Policy.** Every tool call goes through the procedure's generated
  `invoke_with_db`, so `@allow`/`@deny` and delegated `@authorize(...)` run
  before the implementation, and the implementation's ORM calls carry
  `@@allow` in their SQL. The generated dispatch cannot skip the check: the
  registry method needs the `Authorized` witness (#512).
- **Protocol.** MCP `2026-07-28` only, pinned (`rmcp` 3.4's `LATEST` is still
  `2025-11-25`): `server/discover` and `tools/list` answer, a legacy
  `initialize` is refused. `tools/list` is the annotated tools in declaration
  order with their JSON Schemas, `readOnlyHint` (`procedure` vs `mutation
  procedure`) and, on a mutation, `idempotentHint: false`; it is not filtered
  by the caller's authorization. A `@no_idempotency` mutation never claims
  `idempotentHint: true` although its `OpDescriptor` is
  `idempotent_by_default`: it opted out of reservations, so a retry repeats
  its effects (this amends ADR 0002 § Tools, which read the hint from that
  flag).
- **Errors.** An unknown tool is JSON-RPC `-32602`. Everything after that is an
  `isError: true` result whose text is REST's error envelope (`code`,
  `message`), so a 5xx detail stays in the log. The one addition over REST: the
  message names an argument that fails to decode (for example `args.amount`),
  so an agent can correct itself.
- **Admission (L3).** Opt-in, application-built, as for `cratestack-axum`'s
  layers: `StdioServer::with_executor(OpExecutor::new(store, ttl)
  .with_rate_limit(...))`. A call may carry
  `_meta["dev.cratestack/idempotencyKey"]` (Q6); with a store configured, a
  repeat replays the recorded result (marked
  `_meta["dev.cratestack/idempotencyReplayed"]`) instead of running again.
  Without a key nothing is reserved. Both the idempotency namespace and the
  rate-limit bucket are `mcp:<principal id>` (`mcp-system:<principal id>` for a
  `SystemContext` since #1039, below), from the context's `id` claim (a
  string or an integer); a context with no such claim is refused
  (`PRECONDITION_FAILED`) for a keyed or rate-limited call. One rate-limit
  store lookup is bounded at 500ms (`DEFAULT_STORE_TIMEOUT`, as on HTTP; not
  yet tunable over MCP), and what a failing store does is the
  `StoreErrorPolicy` you pass to `StdioServer::with_store_error_policy`. The
  default is HTTP's: serve through an unreachable store (`Unavailable`,
  including an elapsed lookup), refuse any other failure. **If you chose
  `StoreErrorPolicy::Deny` on HTTP, pass it here too** — the two transports
  are configured separately.
- **`StoreErrorPolicy` moved to `cratestack-exec` (L3),** with
  `DEFAULT_STORE_TIMEOUT`, so HTTP and MCP take one type.
  `cratestack_axum::ratelimit::{StoreErrorPolicy, DEFAULT_STORE_TIMEOUT}`
  re-export them, so existing code compiles unchanged; both are also
  re-exported as `cratestack::mcp::{StoreErrorPolicy, DEFAULT_STORE_TIMEOUT}`.
  `StoreErrorPolicy::permits` — the rule both transports apply — is now public.
- **stdio.** Only MCP messages go to stdout; point your `tracing` subscriber at
  stderr. The server exits when stdin closes.
- **`@computed` outputs (Q7)** are resolved by the same generated composition
  as REST/RPC, and their `outputSchema` advertises the computed fields. The
  phase 2 generator's refusal of those outputs is lifted.

New compile errors: `@mcp(tool)` on a `@stream` procedure (Q8, a parser rule
the LSP reports too), and a tool whose arguments or object output have no
faithful JSON Schema (`Json`, `FindMany`, `Vector`, `Geography`, `Geometry`).
Phase 1's gate now fires only when the `mcp` feature is off, and says to turn
it on. `@@mcp(resource: ...)` and `resources` in `expose` stay a compile error
even with the feature, until resources ship (phase 5); Streamable HTTP is
phase 4.

Also: `cratestack-exec` gains `OpExecutor::idempotency_applies`, the pure
twin of `rate_limit_applies`. The `#[doc(hidden)]`
`cratestack_macros::__procedure_json_schemas!` test probe from phase 2 is
removed; the generated `cratestack_schema::mcp::TOOLS` carries the same
schemas. The transport-parity rule (CLAUDE.md, CONTRIBUTING.md, AGENTS.md)
now states that MCP is exempt (ADR 0002 D5): it serves an opt-in subset to
agents, not the application API.

### Security: a client could set a `@server_only` field through a procedure argument (#1051)

A procedure whose argument names a model, directly (`procedure p(account: Account)`)
or through a `type` that embeds one, decoded the full model struct. The struct's
`@server_only` fields carried `#[serde(skip_serializing, default)]`, and `default`
only fills a key that is *absent*: a client that sent `"secret": "..."` had the
value deserialized and handed to the implementation as if the server had set it.
This affected both transports, `POST /$procs/<name>` and
`POST /rpc/procedure.<name>`, and every field type, `Bytes` included. The fix
is on the struct itself, so any other request body that decodes a model is
covered too. The only other candidate found in review is a
`@computed(params: T?)` whose `type` embeds a model. It was read, not
exercised by a test.

The field is now `#[serde(skip)]`. It is still never written to a response, and
it is now never read from a request: the implementation sees `Default::default()`
whatever the client sent, and a wrong-typed value is ignored, not a decode
error. Values loaded from the database are unaffected, since `FromRow` does
not go through serde.

**Not affected:** model create and update, on both transports. The generated
`Create*Input`/`Update*Input` never had the field. **Behaviour change:** code that
deserializes a generated model from its own JSON now gets the default for a
`@server_only` key it supplies. The derived `Serialize` never wrote that key, so
a serde round trip is unchanged. **Action:** if a procedure took a
`@server_only` value from its argument, the value was client-controlled. Audit
any such procedure and derive the value server-side.

### MCP phase 1: `mcp { }`, `@mcp(tool)` and `@@mcp(resource: ...)` are parsed and strictly validated — breaking (#1036)

**An `mcp { }` block that used to parse and do nothing now fails to compile
under `include_server_schema!` and `include_embedded_schema!`.** Until
cratestack#1036 the block's body was kept as raw text in
`Schema.config_blocks` and read by nothing, so `mcp { anything }` parsed. Now:

- the server macro rejects any schema that declares an MCP surface with a
  `compile_error!` naming cratestack#1033, until the MCP runtime lands (ADR 0002
  Q4 — no release may carry an `@mcp` that parses and serves nothing). Phase 3
  (#1038, above) narrowed this: tools compile with the `mcp` feature on, and the
  error now asks for that feature;
- the embedded macro rejects it permanently, citing ADR 0002 D3 (the embedded
  role enforces no policy);
- `include_client_schema!` accepts and ignores it. A client consumes another
  service's schema as a contract.

The syntax (ADR 0002, decided 2026-09-24):

`name` is only allowed, and then required, when resources are exposed (phase
5, #1040); `expose` takes `[tools]`, `[resources]` or both:

```cstack
mcp {
  name = "blog"
  expose = [tools, resources]
}

model Post {
  id Int @id
  @@allow("read", true)
  @@mcp(resource: "posts", max_page_size: 50)
}

procedure getFeed(args: FeedArgs): Post[]
  @allow(auth() != null)
  @mcp(tool)

mutation procedure publishPost(args: PublishArgs): Post
  @allow(auth().role == "admin")
  @mcp(tool: "publish_post", description: "Publish a draft post.")
```

A bare `@mcp(tool)` names the tool after its procedure (`getFeed`).

It parses into typed IR: `Schema.mcp: Option<McpConfig>`,
`Procedure.mcp: Option<ProcedureMcpExposure>`,
`Model.mcp: Option<ModelMcpExposure>`, plus `MCP_MAX_PAGE_SIZE` (200). The
`@mcp`/`@@mcp` attributes are taken out of the raw `attributes` lists, and the
`mcp` block no longer appears in `config_blocks`; its span is now
`McpConfig::span` (#993 reads it from there). All three fields are
`#[serde(default, skip_serializing_if = "Option::is_none")]`, so existing IR
snapshots deserialize unchanged and a schema without MCP serializes exactly as
before. Rust code that builds `Schema`, `Model` or `Procedure` with a struct
literal needs `mcp: None` added.

Every ADR 0002 § Validation rule is a hard error with a span:

- an MCP attribute with no `mcp { }` block;
- an exposed kind that nothing uses (`tools` with no `@mcp(tool)`, `resources` with
  no `@@mcp`);
- a malformed tool name, given or defaulted (`[A-Za-z0-9_.-]{1,128}`), resource
  segment (`[a-z0-9-]+`) or `max_page_size:` (1 to 200; a larger value is an
  error, not a clamp);
- a duplicate tool name or resource segment;
- `@@mcp` on a model with no read allow (`@@allow` with `"read"` or `"all"`, or
  both a `"list"` and a `"detail"` allow);
- `@mcp(tool)` on a procedure with no `@allow` (`@deny` alone never allows);
- `@@mcp`, or `resources` in `expose`, in a `datasource { provider = "none" }`
  schema.

The block is `key = value` like every other config block, so
tree-sitter-cstack parses it with no grammar change. `expose` is its only key,
and these are errors too: a block with no `expose`, an unknown key, `expose` set
twice, a value that is not a one-line list, an empty list, an unknown or repeated
element, and `procedures` (renamed to `tools`). The one-word-per-line form an
earlier ADR 0002 draft used is rejected with a message giving the `expose = [...]`
spelling.

Also rejected, because any of them would otherwise be silently inert: an
attribute whose kind is missing from `expose`, `@mcp`/`@@mcp` anywhere except a
procedure or a model (on a field, on a view, `@@mcp` on a procedure, on a
`query`), an MCP attribute that shares a line with another attribute, and the
dotted `@mcp.tool` form (ADR 0002 D1). So is anything else that names MCP but
is not one of the two spellings the parser reads, wherever it sits: another
case (`@MCP(tool)`, `@@Mcp(...)`), whitespace after the `@` (`@ mcp(tool)`),
an MCP attribute after another one on a view or `query` line, or a bare
`@@mcp` line inside an `enum`, which used to be read as a variant.
`max_page_size:` takes a plain decimal integer (`+5` is rejected). The LSP
completes and hovers the new syntax, colours `@@mcp` like every other model
attribute, and reports these errors as diagnostics.

### Rate-limit admission moves to the L3 `OpExecutor`, and `@no_rate_limit` works under `Router::nest` (#877)

ADR 0015 slice 2. The decision `RateLimitLayer` made — is this op rate limited at
all, what does an op nobody could identify get, and the store call itself — now
lives in `cratestack-exec`, next to slice 1's idempotency admission:
`OpExecutor::with_rate_limit`, `OpExecutor::rate_limit_applies` and
`OpExecutor::admit_rate_limit`, which answers a new `RateLimitAdmission`, over
an input built with the new `OpInput::for_rate_limit` from a `RateLimitBucket`
(the new `OpInput::rate_limit_bucket` field). The layer is an adapter over it. Everything transport-shaped stayed put and is
unchanged: key derivation and the cratestack#871 bucket budget, the single
lookup timeout, the cratestack#846 store-error policy, and every response and
header the limiter renders. **No wire change:** `rate_limit_runtime.rs` and
`e2e_ratelimit.rs` pass with zero diff. Every API change is additive: `OpInput`
was already `#[non_exhaustive]`, and `OpExecutor`'s new field is private.

It answers with its own type rather than a new `Admission` variant, as #877's
text anticipated, because an *admitted* rate-limited call still carries data the
response needs (`X-RateLimit-Remaining`, and which bucket was charged). The
failure directions are pinned by name: an unidentified op is **charged** — the
same "apply the protection" answer idempotency gives by reserving, with the flag
polarity inverted. Not yet done: no in-process caller (ADR 0018's
`invoke_with_db`) is wired to the executor, so both admissions are still reached
from HTTP only.

`build_rest_ops_filter` / `build_rpc_ops_filter` keep their signatures and
behaviour, and are now projections of slice 1's op resolvers, so both concerns
share one lookup implementation. New: `RateLimitLayer::with_op_resolver`, which
takes the same resolver builders — including the `_with_prefix` ones — so a router
mounted with `Router::nest` can finally honour `@no_rate_limit`. Under the
filters it could not, and still cannot. Also fixed, for both layers: the
`build_{rest,rpc}_op_resolver_with_prefix` builders captured `prefix`'s lifetime
under edition 2024, so a prefix read from runtime configuration (a `String`)
could not be installed at all (E0597). They now borrow nothing (`use<>`).

Found on the way: `crates/cratestack-pg/tests/rate_limit_runtime.rs`, the
end-to-end check that `@no_rate_limit` is honoured over real HTTP, has never
run in CI. It is gated on the `rate_limit` feature, no recipe enabled it, and
every run printed `running 0 tests`. `just test-ci-host` now runs it.

### LSP completion offers `part` and `import` as reserved keywords (#952)

The editor's completion list now includes `part` and `import`, sourced from the parser's
`reserved_multi_file_keywords()` rather than a hand-copied list, so it cannot drift the way
the builtin-type list once did (cratestack#232). This matches the editor grammar, which
already highlights both words as keywords (#929), and rename, which already refuses them.

Each item carries a detail string saying the word is reserved for multi-file schemas
(cratestack#910), is never valid as a name, and introduces a declaration that is not
implemented yet. That caveat matters because the completion list is context-free: accepting
either suggestion today inserts a parse error wherever the cursor is.

### Reserve `part` and `import` for multi-file schemas — breaking (#922)

Every `.cstack` identifier position now rejects the exact, case-sensitive words
`part` and `import` with a contextual parse error. This keeps existing schemas
from claiming syntax reserved for future multi-file declarations. The words are
reserved consistently across declaration names, fields, variants, and parameters
so parsers and editor tooling share one context-independent keyword policy. The
word `of` remains available: reserving `part` is sufficient to protect a future
`part of` grammar sequence.

Errors underline the reserved name in `auth` and `datasource` headers as precisely
as other declarations, including CRLF and mixed-line-ending schemas. Their names
now carry `name_span` in the public `AuthBlock` and `Datasource` AST structs and
serialized schema representation; code constructing these structs must supply
the field. Validation consumes the parsed span instead of searching the source
again. Regression checks pin each diagnostic's owner name and ensure names such
as `datasource source` underline the identifier rather than part of the keyword.

### `rustls` moves to 0.23.45 (RUSTSEC-2026-0285), and the scanner that found it stops hiding its own failures

`Quality` has been red on `main` since 2026-09-16. The cause is a real
advisory, not a configuration problem: **RUSTSEC-2026-0285**, in `rustls`
0.23.43 — TLS 1.3 handshake messages were accepted at the wrong encryption
level when they followed a key-changing message in the same record, which
RFC 8446 §5.1 requires be rejected. The handshake transcript is still
authenticated, so this is not a handshake-forgery vector; the practical
effect is that a peer can send handshake messages in plaintext that should
have been encrypted, and rustls does not terminate the connection.

`rustls` is pinned to 0.23.45 in the workspace lock and in all five
standalone example locks (`client-only-verification`,
`no-database-verification`, `no-database-verification-api`,
`declarative-query-verification`, `db-transaction-verification`). All six
had to move together: CI builds those workspaces with `--locked`, and a
lock left behind fails the build rather than the advisory check. `cargo deny
check all` now reports `advisories ok, bans ok, licenses ok, sources ok`.

**Three separate defects made that one-line cause take a forensic pass to
find.** Each is fixed here, because a scanner nobody can read the output of
is not a scanner.

**The failure message was truncated out of the log.** `.ci/quality/run.sh`
reports a cargo-deny failure at the very end, by design, so every other
scanner still gets to produce a report first. But it also piped two
enormous streams through `tee` into the console on the way there:
`cargo deny check all` prints a full dependency tree per finding (~14k lines
on this workspace), and `semgrep` was passed **both** `--sarif` and
`--sarif-output`. Those two flags are not complementary — `--sarif` switches
stdout to the SARIF document while `--sarif-output` writes the same document
to a file, so the ~1.4 MB report was emitted twice, once of it straight into
the step log. Between them they exhausted GitHub's per-step log budget
*before* the script reached its own fatal error. The visible end of the
failing job was an unrelated semgrep rule warning, which pointed every
reader at the wrong scanner.

Now: cargo-deny's full report is redirected to `cargo-deny.txt` (still
uploaded as a build artifact) and the console gets its `error[...]` headline
lines plus the per-category summary; `--sarif` is dropped, which was
verified against the pinned semgrep 1.171.0 to leave the SARIF file
byte-identical as parsed JSON while replacing megabytes of stdout with a
short human summary. The console output of a failing run went from 25,994
lines to 12,133 — and the cause is now stated in line 4, not only line
12,132.

**And a fatal error now also emits a GitHub Actions `::error::`
annotation.** Annotations are rendered from the API rather than the log
body, so the reason a job failed survives truncation no matter how loud a
future scanner becomes. Outside Actions the prefix is inert text.

**One semgrep rule had never run.** `ts-any-type` used the patterns
`": any"` and `"as any"`, and **neither is a parseable standalone TypeScript
construct** — semgrep rejected the whole rule with
`Invalid pattern for TypeScript: Stdlib.Parsing.Parse_error` on every run
since it was written, which takes the rule out entirely, valid halves
included. It is rewritten as complete constructs (`$X as any`,
`let/const/var $X: any = $Y`, `function $F(...): any { ... }`), verified on
a fixture holding one of each. An arrow parameter and an interface member
are knowingly not covered; a `pattern-regex` would cover them and was
rejected on evidence — run against this repository it produced exactly one
finding, and that finding was the phrase "same as any direct API consumer
would" *inside a comment*. Semgrep patterns do not see comments; a regex
does. Across the whole repository the corrected rule produces **zero**
findings, so restoring it adds no review noise — it only stops semgrep
reporting a rule error on every run.

### Agent skills are a third repo, and a PR that announces a change now has to say what happened to them

CrateStack's user-facing surface is documented for humans at
[cratestack-docs](https://github.com/cratestack/cratestack-docs). It is now also
documented for coding agents at
[cratestack-skills](https://github.com/cratestack/cratestack-skills), installable
with `npx skills add cratestack/cratestack-skills` — fourteen skills covering the
schema language, the four facades, the server, policy and auth, data integrity,
embedded SQLite, the three client generators, RPC, migrations, the CLI, Studio,
editor tooling, troubleshooting, and this repo's own conventions.

The two companions fail differently, and the second failure is the dangerous one.
Stale prose misleads a human who is already reading sceptically. A stale skill
instructs a coding agent to generate code against a surface that no longer
exists — confidently, fluently, and at scale, with the tooling vouching for it.

So a PR that adds a `### ` entry under `## Unreleased` must now fill in section 9
of the pull request template with a link for each companion, or `n/a — <reason>`.
A bare `n/a` is rejected: the reason is what makes it a decision rather than an
omission. The gate is `just verify-parity-declaration`, wired as the CI job
`docs & skills parity (declaration)`.

**Read what that gate actually proves.** It reads the PR body and nothing else.
It cannot see the other two repositories, so a green run means somebody wrote
down what they did — not that docs or skills are in sync. That limit is stated in
the script, in the recipe, in the CI job comment and in the failure output,
because a checker whose scope is misread is worse than no checker.

The trigger is the changelog rather than a path allowlist on purpose. "Did this
PR touch `crates/cratestack-macros/`" fires on nearly every PR here, including
pure refactors with no surface change, and a gate that fires on everything gets
rubber-stamped and then stops meaning anything. A `### ` entry under
`## Unreleased` is this repo's own existing signal for "a human needs to be told
about this", so it costs no new metadata. The diff-parsing machinery is reused
wholesale from `changelog-placement-check.sh` (cratestack#739) rather than
reimplemented, and entries that land under a dated heading the same diff created
are excluded — a release bump promoting `## Unreleased` is not announcing
anything new.

Consequence, by design: a PR that ships a user-facing feature and writes no
changelog entry passes this gate. Closing that would mean a generic "every PR
needs a changelog entry" rule, which this repo has considered and not adopted.

### Optional scalars now expose equality filters on generated list routes (#953)

Generated Axum list routes previously emitted `eq`/`ne`/`in` query-filter
arms only for required fields. An optional field such as
`verificationId String?` therefore accepted `isNull` and string-pattern
filters but returned HTTP 400 for `verificationId=value`, even though the
typed Rust `Where` path and the underlying `FieldRef` already supported that
equality operation.

Optional filterable scalars now receive the same `eq`/`ne`/`in` arms as
required scalars, alongside their existing `isNull` support. Scalar-list and
unsupported custom fields remain excluded, and this change does not add
ordering operators to optional fields. RPC list calls inherit the fix through
their existing REST-query synthesis path; both transports have live-Postgres
regression coverage.

## 0.12.0 (2026-09-06)

### `main` was red: two #928 fixtures collided on the `orders` table

`cargo test -p cratestack-pg --test fixture_table_names` failed on `main` from
the moment #934 merged. `enum_query_filter.cstack` and
`enum_query_filter_rpc.cstack` both declared `model Order`, so both derived the
physical table `orders` — and each file under `tests/` runs as its own OS
process against one shared Postgres, so the two binaries race DROP/CREATE/INSERT
on it. `tests/fixture_table_names.rs` exists to catch exactly that class, having
been written after `customers`, `users` and `posts` each reproduced it for real.

The RPC fixture's model is now `RpcOrder` (table `rpc_orders`), with the reason
recorded in the fixture so the next person adding a paired REST/RPC fixture does
not repeat it.

Worth recording how it reached `main`: #928's verification ran the crates it
touched — `client-dart`, `client`, `macros`, `client-typescript` — and never
`-p cratestack-pg`, where the guard lives. The guard is pure static analysis and
needs no database, so it would have caught this in under a second had it been
run.

### `SchemaError` carries its own file, and `render()` lost its arguments — breaking (#916)

`SchemaError` held `message`, `span` and `line` but no file, and `render(path, source)`
took the pair as arguments. Nothing tied that pair to the error: a caller could hand any
source to any error and get a plausible-looking report, which is exactly the failure mode
multi-file schemas would have made routine.

The error now carries `file` and `source_text`, applied at the entry points in `entry.rs`,
and `render()` takes no arguments.

**Breaking, and wider than one crate.** `SchemaError` is re-exported from `cratestack-pg`,
`cratestack-api` and `cratestack-sqlite`, so a consumer on the documented
`cratestack = { package = "cratestack-pg" }` path who calls `error.render(path, source)`
gets a compile error. The fix is to drop both arguments; if you were passing a path you
knew, parse with `parse_schema_named` instead of `parse_schema` so the error carries it.

**Diagnostic output is byte-identical for `parse_schema_named` and `parse_schema_file`** —
verified by rendering 13 schemas × 5 paths through both entry points on both trees and
comparing SHA-256. It is *not* identical for the two path-less entry points. `parse_schema` and
`parse_schema_unvalidated` now render `<schema>` where a caller previously supplied their
own path at render time. That is the behavioural cost of making the error self-describing,
and it is why `cratestack-studio` moved to `parse_schema_named`. If you were passing a path
you knew, parse with `parse_schema_named` and the error carries it.

`ANONYMOUS_SCHEMA` is exported so a consumer can recognise that placeholder
(`error.file() == cratestack_parser::ANONYMOUS_SCHEMA`) instead of hardcoding the string.

The CLI's `--format json` diagnostics gain a `file` key. Purely additive — every existing
key keeps its value and type.

`Debug` for `SchemaError` is now hand-written rather than derived, and prints
`source_text_len` instead of the source. A derived `Debug` would dump the entire `.cstack`
file into every `.unwrap()` panic and every `{:?}` log line, with no compile error to warn
anyone it had started happening.

### `generate-typescript --rtk`: a generated RTK Query endpoint set, with invalidation tags derived from the schema

`@cratestack/adapter-rtk` has shipped `createRpcBaseQuery` (an RTK Query `BaseQueryFn` over the
generated RPC client) since the `@cratestack/api` package split, but its own README stated the gap
plainly: no fully-generated endpoint set existed, unlike the `rpc-react-query.ts.j2`/
`rest-react-query.ts.j2` hooks `--tanstack` already generates. `--rtk` (`crates/cratestack-client-typescript`)
closes it: `src/rtk-api.ts` exports `createCratestackRtkApi(client)`, a typed `createApi` with one
endpoint per model CRUD operation and per `procedure`/`mutation procedure`, on both REST and RPC
transports.

The two transports dispatch differently, on purpose — `@cratestack/adapter-rtk`'s `createRpcBaseQuery`
is inherently RPC-only (it adapts an opId-addressed `RpcCaller.call()`, which REST has no equivalent
of). RPC endpoints call the RESOLVED base query from inside `queryFn` (RTK Query's documented 4th
`queryFn` argument) so the wire response can still be revived through `reviveWireFields`/
`revivePagedWireFields` — the adapter's raw `call()` return has no `Decimal`/`Bytes` revival, and
skipping that step would type-check while shipping the wrong runtime shape. REST endpoints use RTK
Query's `fakeBaseQuery()` placeholder and call this same generated package's own REST client methods
from `queryFn` — never a second transport implementation on either side.

The part with real value: `providesTags`/`invalidatesTags` for the five model CRUD endpoints follow
RTK Query's own documented tagging convention, but a `procedure`'s tags are DERIVED FROM THE SCHEMA —
`crate::rtk::touch::touched_model_names` walks a procedure's own `args`/`return_type` (recursing
through `Page<T>`/`FindMany<T>`) and turns the models it finds into that procedure's tag list. A
mutation invalidating a bystander model it never mentions, or missing one it does, is exactly the
class of stale-UI bug hand-maintained invalidation produces — `tests/rtk_tag_derivation.rs` proves
the derived tags match a real mutation's real touched models, both transports, with a deliberately
broken derivation confirmed to fail that test first.

RTK Query's endpoint map is a single object literal, which makes a procedure/model name collision a
same-object duplicate key (`ts(1117)`) rather than the barrel-level `TS2308` `--swr` guards against —
`crate::rtk::naming` derives model endpoint keys from the RAW model name (`list{Model}`, never
pluralized, unlike `--swr`'s `model_fn_names`), which makes a model-vs-model collision structurally
impossible; `crate::rtk::collisions` still refuses the one collision that remains reachable
(procedure vs. model), the same posture `crate::tanstack_collisions` established.

Real `tsc` proof, not just source assertions: `tests/rtk_typecheck.rs` does a genuine `npm install` +
`npm run build` against both transports' generated output. It surfaced two real defects fixed here —
a `providesTags` map callback whose explicit parameter type was narrower than the actual (partial-
selection-optional) model field type, and a currently-published npm defect unrelated to this
change (`@cratestack/adapter-rtk@0.11.1` depends on an exact `@cratestack/ts-types@0.11.1` that was
never published; `0.11.0` correctly depended on `ts-types@0.11.0`) — the RPC test retries pinned to
that last known-good version rather than silently skipping, so it still proves the real claim.

Purely additive, composing freely with `--swr`/`--refine`/`--tanstack` and every transport: every
other emitted file is byte-identical with and without `--rtk`.

### An enum-typed field is now a filterable query-filter scalar, not just a sortable one (#928)

`query_scalar_parser_tokens` (`cratestack-macros`'s runtime value parser for `?field=value` /
`field__op=value` query filters) matched on a fixed list of builtin scalar type names and fell into a
`_ => return None` catch-all for anything else, and `generate_query_filter_arm` propagated that `None`
with `?` on its very first line — so an enum-typed model field got no `eq`/`ne`/`in` match arm at all.
The field stayed sortable (order-by generation never consulted this function), but any filter attempt
on it 400'd with `unsupported query filter '<field>' for <Model>`, invisibly: nothing failed at
schema-compile time, so the gap only showed up against a real running server.

Fixed by treating a declared enum as a first-class filterable scalar: `query_scalar_parser_tokens`
now recognizes an enum type name and parses the value through that enum's own generated `FromStr`
impl, wrapped in the same `BadRequest` shape every other scalar parser here already uses. An unknown
variant is rejected naming both the field and the accepted values (the enum's `FromStr` error text
itself now lists every variant, `crates/cratestack-macros/src/types/enums.rs`) — closing the exact gap
the issue called out: a rejection that used to fail invisibly with no indication of what values were
valid. Ordering operators (`lt`/`gt`/`lte`/`gte`) stay unsupported for enum fields, unchanged from
before this fix — declaration order is not a meaningful ordering to expose.

Transport parity: RPC's `model.<Model>.list` synthesizes a REST-shaped query string from
`RpcListInput.filters` and re-enters this exact same parsing path
(`cratestack-axum/src/rpc/synthesize.rs`), so the fix applies to both transports from one change with
no separate RPC-side code. Client parity: the generated Rust client's `<Model>Where` (already backed by
the fully-generic `FieldFilterInput<V>`), the TypeScript client's `<Model>Where` (already backed by the
generic `EqualityFilter<V>`/`ComparableFilter<V>`), and the Dart client's `<Model>Where` (which has no
shared generic filter base — a new per-enum `{EnumName}Filter` data class is now generated alongside
each schema enum) all now include enum-typed fields, matching what `<Model>SortField` already listed.

**Optional enum fields remain unfilterable.** `state OrderState?` still returns
`400 unsupported query filter` on every operator, because `filter_arms.rs` gates
`eq`/`ne`/`in` on `TypeArity::Required` — pre-existing behaviour for all optional
scalars, not introduced here. It is called out because #928's motivating list
(refund status, KYC status, vendor status) is full of plausibly-nullable enums,
and because the typed Rust `<Model>Where` path is deliberately *not* arity-gated,
so the two surfaces disagree here.

That disagreement is **not** enum-specific, and an earlier draft of this entry
said it was. It already holds for every optional scalar — `title String?` gets a
`FieldFilterInput<String>` in the typed `Where` and 400s on the untyped route —
and it holds for the Dart and TypeScript clients too, whose `is_filterable_scalar`
matches on type name with no arity check. Whether shipping with nullable status
enums unfilterable is acceptable is a maintainer call.

`SqlValue` is now exported from `cratestack-client`. It is
`IntoSqlValue::into_sql_value`'s return type, and exporting the trait without it
left the trait unimplementable by generated code in that facade — which is what
broke `include_client_schema!` above. `cratestack-pg`, `-api` and `-sqlite` all
already exported it; `cratestack-client` was the sole outlier.

### The Rust client's HTTP transport is pluggable, so retries and tracing no longer need a fork

`CratestackClient` hardcoded `reqwest::Client`. Both constructors (`new`,
`with_http_client`) took or built one, and both send paths called `self.http.request(...)`
on it directly, so a consumer wanting `reqwest-middleware` — retries with backoff, an
OpenTelemetry span per request, response caching, a token-refresh hook — had nowhere to put
it. On a Flutter/`flutter_rust_bridge` client, which is exactly where a flaky link makes
retries load-bearing, the only options were forking the crate or reimplementing the
transport.

New `middleware` feature (off by default). `CratestackClient::with_middleware_client(config,
codec, reqwest_middleware::ClientWithMiddleware)` builds a client whose every request runs
the chain; internally the `http` field became a two-variant `HttpClient` enum
(`Plain`/`Middleware`) over a small unified request builder. The existing API is untouched —
`new` and `with_http_client` keep their signatures and their behaviour — and a default build
resolves, compiles, and licence-checks exactly the dependency set it did before:
`reqwest-middleware` is a `dep:`-gated optional dependency. The feature is forwarded by
`cratestack-pg`, `-api`, `-client`, `-sqlite` and `-client-flutter`, so it is reachable from
whichever facade a consumer already picked. `reqwest-middleware` 0.5 is the first line built
against reqwest 0.13; the pairing crates are `reqwest-retry` >= 0.9 and `reqwest-tracing` >= 0.6.

A retry middleware also needs to know *which* requests may be replayed, and that is not a
question the middleware can answer for itself. Every request now carries a
`RequestIdempotency` extension, readable with `extensions.get::<RequestIdempotency>()`, whose
value defaults to the RFC 9110 answer for the method — `GET`/`DELETE` idempotent,
`POST`/`PATCH` not, which is right for every generated REST CRUD route. Two cases the method
cannot express get an explicit override, `CratestackClient::with_idempotency` for REST and
`RpcClient::with_idempotency` for RPC (both take a cheap clone, both land on the same field):
every RPC call is `POST /rpc/{op_id}`, so reads look non-idempotent to the default, and a
REST `@query` procedure is a `POST` whatever it does. The per-op truth already exists as
`OpDescriptor::idempotent_by_default`; passing it from *generated* client code, rather than
by hand at the call site, is follow-up work. Note that the REST-side
`RouteTransportDescriptor` carries no such field today — only the RPC `OpDescriptor` does.

Two smaller things fell out. `ensure_crypto_provider` is now public: `new` installs the #440
`ring` fallback for you, but `with_http_client` and `with_middleware_client` are handed an
already-built `reqwest::Client`, so under `rustls-no-provider` the panic fires in the
caller's code before this crate can do anything — callers on those paths need a way to say
"install it now", and had none. And the extension is deliberately a no-op on the plain
transport rather than a silent half-feature: reqwest 0.13 keeps `Request::extensions_mut()`
`pub(crate)`, so there is no supported way to write one into a bare `reqwest::Request` from
outside that crate, and no middleware chain to read it back out either.

Errors stay where callers already look for them. A transport failure raised *through* a
middleware chain is still `ClientError::Transport` / `RpcClientError::Transport`; only a
failure raised *by* a middleware becomes the new (feature-gated, non-exhaustive-enum)
`Middleware` variant, wrapping the cause opaquely so `anyhow` never reaches this crate's
public signatures. Across the FFI bridge it is reported as the existing
`RuntimeErrorCode::Transport` — that enum's discriminants are a serialized contract every
Dart/Swift/Kotlin consumer switches on, and from the far side "retries exhausted" *is* "the
HTTP call did not complete"; the middleware's own message is preserved verbatim.

Covered by `crates/cratestack-client-rust/tests/middleware.rs` (a counting middleware sees
both REST calls; a GET is replayed on 503 and a POST is not; the override flips a POST; an
RPC call is replayed only with `with_idempotency`; a middleware failure maps to
`ClientError::Middleware` and still chains through `Error::source`) plus a doctest on the new
constructor. `--workspace` resolves default features only, so `just lint` and `just
test-ci-host` each gained one `--features middleware` line — without them the feature would
have shipped never once linted or run in CI.

### The npm publish wrapper retried the wrong things, and a green exit code was not a publish

v0.11.1 (run 33808402763's tag, release run 33808493207) landed during npm's "Intermittent Failures
Impacting npm Publish" incident (opened 21:42 UTC, eighteen minutes before the cbor-node job started
publishing). Every affected attempt failed with `E401 … Failed to generate Web Auth URLs due to
error: BadRequestError: token is invalid` — a registry-side auth failure on an OIDC publish whose
provenance sigstore had already accepted. Four Linux legs cleared it on their second attempt.
`@cratestack/cbor-node-darwin-arm64` got three of them and then `E409 Cannot publish over previously
staged version "0.11.1"`: npm had accepted an earlier attempt and was processing it. And
`darwin-x64` and `win32-x64-msvc` exited 0 with `+ name@0.11.1 … being processed` and stayed absent
from the registry for about an hour before appearing — a window in which the job's green meant
nothing a consumer could act on.

Two defects in `.github/scripts/npm-publish.sh` turned that into a misleading log. Its retry
classifier grepped the *whole* output for `transparency log` — which also matches the informational
notice npm prints on **every** publish ("Provenance statement published to transparency log: …") —
so every failure of any kind was reported as a "sigstore tlog conflict" and retried four times; a
permanent 403 would have been too. And "previously staged" was treated as a give-up failure although
retrying can only repeat the 409.

Now: only `npm error` lines are classified; a sigstore tlog conflict, the `Web Auth URLs` 401, and
5xx/reset/timeout errors are retried; anything else fails on the first attempt and says so; and
"previously staged" exits 0 with a `::warning::`, because npm already holds the tarball. What decides
whether the release is complete is a new step in `publish-npm-cbor-node` that asks the registry —
polls `registry.npmjs.org/<name>/<version>` for the main package and every platform subpackage for
up to six minutes and fails naming the ones that never became visible. It is skipped on rehearsal
(nothing was published, so nothing can be visible) and only ever reads.

`.ci/npm-publish-tests.sh` pins the classification with the real 0.11.1 output lines against a fake
`npm`, wired into CI as `just npm-publish-test`. Its "permanent error with the notice line present"
case fails against the previous wrapper — that is the proof the fix is load-bearing.

What this does *not* fix: 0.11.1 itself. crates.io (all crates, `cratestack-exec` included), pub.dev,
`@cratestack/cli`, the api family, `cbor-web`, `refine` and four Linux cbor-node subpackages are live;
`cbor-node-darwin-x64` and `-win32-x64-msvc` appeared about an hour after the run;
`cbor-node-darwin-arm64` (staged) and `@cratestack/cbor` (skipped as a dependent) are not live, and
cannot be re-run from CI (every publish job is gated on the tag push). `@cratestack/cbor-node@0.11.1`
bundles every `.node` binary, so consumers still resolve a working binding.

### A `@computed` field may be typed with a `type` block on a model, not only on a `type`

`docs/design/computed-fields.md` has said since the feature shipped that "a computed field's own type
must be a scalar, enum, or non-computed-bearing `type`". On a `type` owner that was true. On a `model`
owner it was not: `reject_type_decl_as_model_field_type` (#230, fixed by #235) rejected *every* model
field declared with a `type` block, and it runs per field with no regard for the field's attributes,
so `@computed` never got a say. `check` failed with "cannot use `type X` as its storage type" on a
field that has no storage.

That rule is entirely storage-shaped — its own diagnostic says "not backed by a database column" and
"Postgres has no `CREATE TYPE` emitted for it" — and neither hazard exists for a computed field,
because a computed field never becomes a column at all: `cratestack-migrate`'s `convert.rs` drops it
before `field_to_column` runs. `migrate diff` on such a schema emits a table with the stored columns
and nothing else. So the check now returns early for `@computed` fields, and only for them: a
*stored* model field typed with a `type` block is still rejected, with the same diagnostic, and a
regression test pins that.

The other `@computed` type rules are untouched and still govern. `validate::computed` already
iterated models and `type`s uniformly and already rejected a computed field typed as a `model` (the
resolver would have to fabricate a row) or as a computed-bearing `type` (resolver return values are
serialized as-is, so nested computed fields would ship unresolved) — which is why the fix is an
exemption in one function rather than a new rule anywhere.

Nothing downstream needed changing, which was checked by running it rather than by reading it. The
generated resolver returns the declared type because the macro's return-type mapping never
distinguished scalars from `type` blocks; `ProjectedValue::leaf` takes any `Serialize` value and
nests it as an object through `erased_serde`; and the Dart, TypeScript and Rust client generators all
route model-field type mapping through the same mapper they already use for procedure arguments and
nested `type` fields. Dart emits a `ProductDefaultMedia? defaultMedia` field with a `fromWire` nested
decoder, TypeScript emits the interface plus the `nested` wire-shape entry, and the riverpod/swr
per-file presets place the model-owned type in that model's own file. Several comments in those
generators asserted the old invariant as permanent — including one calling the model-owned-`type`
import path "currently unreachable", which it no longer is — and have been corrected in place.

New coverage, because none existed: every `@computed` field in the test suite was `String`-typed, so
even the `type`-owner case that already passed `check` was untested. A new
`cratestack-parser/src/tests_computed_type_valued.rs` holds the accept cases (bare and
parameterized) and three no-regression guards — its own file rather than more of the already
grandfathered `tests_computed.rs`, which stays at the length the allowlist records — and
`crates/cratestack-pg/tests/computed_fields_type_valued.rs` proves the whole path over RPC against a
real Postgres — the response carries a nested object rather than a scalar, `computedParams` reaches a
`type`-valued resolver, `list` composes per row, and `fields` exclusion still skips the resolver.
`crates/cratestack-client/tests/computed_type_valued.rs` pins the other side of the wire: the
generated client model types the field as the declared `type` (the struct literal would not compile
otherwise) and round-trips it as a nested object, `null` included.

Closes #909.

### A roadmap, and a recorded decision not to add SeaORM or Diesel

There was no roadmap — no `ROADMAP.md`, no milestones, four open issues. The
direction existed but was scattered across four places a newcomer would never
assemble: the one open epic and its slices, ADR status fields (0016 sits at
*Proposed*), ADR 0001's reserved-but-unwritten 0006-0010 range, and design docs
specifying things not yet built. `rpc-transport.md` §4 specified `OpExecutor` on
2026-05-15 and `layering.md` §2 called L3 "the one layer with no members" for
three months before ADR 0015 settled building it — that gap was invisible unless
you already knew where to look.

`ROADMAP.md` now assembles all four, plus a shipped-capability table (the
changelog is 7,000 lines and answers "what exists?" badly), the OpExecutor slice
status, and the open maintainer decisions marked rather than resolved.

It also records a decision, so it stops being re-proposed. **SeaORM and Diesel
were both evaluated as additional SQL engines and both rejected.** SeaORM is
built on top of sqlx, so it adds a layer above the driver already in use — no new
database, no new driver — and its entity codegen competes directly with what
`cratestack-macros` generates from `.cstack`. Diesel is a genuinely different
stack, but its value is a compile-time query DSL, and CrateStack renders SQL as
strings through `cratestack-sql` + `Dialect`; adopting it means bypassing the
DSL and keeping Diesel as a connection pool.

The demand behind "more engines" is MySQL/MariaDB and server-side SQLite, which
sqlx already drives — and which the macro's own error message has promised. The
coupling was measured rather than estimated: 760 of ~886 `sqlx::` references sit
inside `cratestack-sqlx`, `cratestack-sql` is genuinely agnostic (its only two
`sqlx` mentions are doc comments), but `cratestack-macros` emits `FromRow<'_,
PgRow>`/`sqlx::Row`/`PgPool` across 10 files, and the SQL carries 83 `RETURNING`,
43 `ON CONFLICT` and 17 `MATERIALIZED` — none of which MySQL supports as written.
The `Dialect` trait is one method wide today, which is evidence the job hasn't
started rather than that it is nearly done.

Three capability gaps are named honestly after reviewing what comparable
schema-first frameworks ship: polymorphism/model inheritance (the largest —
`mixin` is field reuse, not a type hierarchy), OpenAPI emission, and client
capability slicing. Most of the rest of that comparison was already shipped here.

The road to 1.0 is left blank on purpose. There is no written definition of what
1.0 means, and inventing one is not a documentation change.

## 0.11.1 (2026-09-03)

### Procedures and auth providers are plain `async fn` — in every example, and in the trait docs

Every `impl` block an application hands to the generated `router()` — a `ProcedureRegistry`, an
`AuthProvider`, a `ComputedFieldResolver` — implements a trait whose methods are declared as
`fn … -> impl Future<Output = …> + Send`. That trait-side spelling is necessary (an `async fn` in a
trait cannot promise `Send`, and every axum handler needs it). What was *not* necessary is the
impl-side spelling every example in this repo used: `-> impl core::future::Future<Output = …> + Send
{ async move { … } }`, nine lines of signature around a three-line body, eighteen times across eight
examples. Since Rust 1.75 an impl may satisfy such a method with a plain `async fn`, and the compiler
checks the `Send` bound on the concrete future.

All eighteen sites are now `async fn` (`examples/{rpc-procedures, rpc-batch, rpc-batch-debounce,
rpc-streaming, react-vite-swr, microservice-pair, no-database-verification,
no-database-verification-api}`), the generated `ProcedureRegistry` trait and `AuthProvider` gain a doc
comment saying so, and `crates/cratestack-api/tests/async_fn_impls.rs` guards the property against the
real generated `router()` — if the trait ever changed to a shape `async fn` cannot satisfy, that file
stops compiling. No API change; existing long-form impls keep compiling.

Recorded honestly: this PR first built a `#[cratestack::service]` attribute macro to do the rewrite,
and deleted it when its own break-it check (remove the attribute, expect a signature mismatch) passed
`cargo check` instead. `justfile`'s `-A clippy::manual_async_fn` — rationale: "examples/tests return
`impl Future` by hand" — had been muting the lint that says exactly this; the 36 facade test files
that still use the long form, and un-muting that lint, are `docs/design/boot-surface.md` §8.1.

That document is the wider frame: a Spring-Boot-shaped, compile-time-only application surface for
CrateStack (one-line boot, typed config, health, declared cross-cutting concerns, test client,
scaffolder), each piece tested against ADR 0012 and refused where it would need a proxy or a registry.
This is its phase 1; phases 2–3 wait on the document's §8 decisions.
### A beginner on-ramp, and a README that stops describing itself by comparison

The repository had three issue forms, all of them internal planning forms. Epic, User Story and
Development Ticket each demand an intent statement, a linked source of truth, acceptance criteria, a
test plan, verification evidence and a named accountable human — which is the right bar for work we
commit to doing, and an absurd one to put in front of someone who just wants to say "this command in
your README doesn't work". Blank issues are disabled, so there was no lighter path at all.

Four short forms now sit alongside them — bug report, question, documentation problem, and idea —
asking only what a maintainer genuinely cannot work without. They carry `needs-review` and are
explicitly *not* the governance forms: if a report is accepted, a maintainer writes the Development
Ticket and links the report as its source of truth. The governance CI check is PR-only and is
unaffected by any of this.

New: `CODE_OF_CONDUCT.md` (Contributor Covenant 2.1), `SUPPORT.md`,
`docs/contributing/filing-an-issue.md` (which form, and what makes a report actionable — the smallest
reproducing `.cstack` schema, above everything else), and
`docs/contributing/first-contribution.md` (clone to merged PR, assuming no prior knowledge of this
codebase, including the Linux GTK/WebKit prerequisite, the `--exclude embedded_flutter_native` rule,
and why a green `cargo test` does not mean the PG paths ran). `CONTRIBUTING.md` gains a
ways-to-contribute table and the two conventions — the file-length ceiling and REST/RPC parity — that
otherwise cost a review round-trip.

The README is rewritten. It led with a macro inventory and a facade migration note, ended on a
"Current Limits" section whose second bullet was "full ZenStack-style policy and exposure parity",
and told the reader that browser and mobile examples would "land in follow-up PRs" — there are now
about thirty of them, including Next.js, Flutter/Riverpod and Tauri. It now opens with what the tool
does, shows a schema, and gets to an install command inside a screen. The ZenStack comparison is
gone; the limits it was standing in for are stated directly instead.

Three factual corrections came out of the rewrite:

- The examples table said `cargo run --example sqlite_quickstart -p cratestack`. That package is the
  documentation-only vitrine crate and has no examples: `error: no example target named
  sqlite_quickstart in cratestack package`. The four example files carried the same wrong invocation
  in their own header comments. All now name `-p cratestack-sqlite` / `-p cratestack-pg`, and
  `cargo run --example sqlite_quickstart -p cratestack-sqlite` was run to confirm it.
- The "Validation" section prescribed `cargo check --workspace --all-targets --all-features` and
  `cargo test --workspace --all-features`. `--all-features` enables both mutually-exclusive
  `decimal-*` backends and trips a `compile_error!` in `cratestack-core` — the README was handing new
  contributors the one flag `CONTRIBUTING.md` and every `just` recipe deliberately avoid.
- The facade snippets pinned `version = "0.7"` against a 0.11.0 workspace.

### Open VSX publishing is live

`publish-openvsx` is no longer an armed-but-unexercised job. It has published all five platform
targets on both the v0.10.1 and v0.11.0 tags:

```
🚀  Published cratestack.cratestack-vscode-plugin v0.11.0@darwin-arm64
```

The listing is <https://open-vsx.org/extension/cratestack/cratestack-vscode-plugin>, which reaches
VSCodium, Cursor and Windsurf — VS Code still sees only the Marketplace, which is a separate publish
on separate credentials. `docs/tooling/vscode-publishing.md`, `RELEASE.md` and
`release-vscode.yml`'s header all still said no version had been published to either registry and
that the manual `.vsix` download was the only way in; they now describe installing from a registry,
with the `.vsix` demoted to the fallback it is. The extension README — which is also the listing
page on both registries — gains the install section it never had.

One verification step changes shape as a result. `curl -o /dev/null -w '%{http_code}'` against the
Open VSX API was a valid check while a 404 meant "nothing has ever shipped"; now that the listing
exists permanently, a 200 proves only that *some* version did. The documented check reads the
`version` field instead.

### ADR 0015 accepted (amended): the L3 OpExecutor is being built in slices

`docs/design/rpc-transport.md` §4 has specified an `OpExecutor` since 2026-05-15, and ADR 0015
deferred building it behind a gate: L3 gets built when a dispatch path must make an admission
decision from an input that is not an `http::Request`. That gate has fired — not by WebSocket, which
is what everyone expected, but by ADR 0018. Making the in-process invocation path (`invoke_with_db`,
`db.transaction(...)`, `db.queries().<name>().run(...)`) a compatibility-committed dispatch surface
created a second input shape with real, CI-exercised consumers. Alternative (a) — build L3 now — was
rejected in August on the single ground that N = 1 transport shape cannot validate a
transport-neutral design. N = 2 today, so ADR 0015 is now **Accepted (amended)** at alternative (a).

Three facts the original ADR's argument rested on had gone stale in the month it sat open, and the
amendment corrects them rather than editing the Context section in place:

- `rate_limited_by_default` **is** read at runtime. `ratelimit/{rest,rpc}_ops_filter.rs` (#474)
  resolve a request to its descriptor and consult the flag through
  `RateLimitLayer::with_should_rate_limit_fn`, driven end to end by
  `crates/cratestack-pg/tests/rate_limit_runtime.rs`. `@no_rate_limit` is not inert. This
  *strengthens* the case for L3 rather than weakening it — #474 shipped the substance of
  alternative (c) for one of the two flags (a resolver closure over the static table rather than the
  matched descriptor) and it worked, leaving idempotency as the only concern that still cannot see
  the op it is about to run. `extensions.md` §5 said the `rate_limit` Cargo feature "gates the
  dispatch-layer codegen that reads `rate_limited_by_default`"; there is no such codegen reader, the
  readers are runtime and ungated, and that bullet now says so.
- `AuditSink` has a consumer — `SqlxRuntime::with_audit_sink` (#473), dispatched post-commit and
  asserted by `banking_audit.rs`. Alternative (b) is still not adopted, but no longer on the grounds
  that fan-out has no call site.
- The open question "is `mcp` the non-HTTP dispatch path?" is answered: no. `mcp { }` parses as an
  inert config block and neither `cratestack-macros` nor `cratestack-axum` mentions it.

The work lands one concern at a time, each with byte-identical wire behaviour as its acceptance bar
and the existing test suites as the regression oracle — unedited, which is the point. Slice 1
(idempotency, #876) creates `cratestack-exec` at L3 and finally makes `@no_idempotency` do
something after two release cycles of parsing and being ignored. Slice 2 (rate limiting, #877) waits
for #871 so that rewrite is not re-landed against L3. Epic: #875.

No code changes here — this is the decision, its amendment, and the pointers from the four design
documents that had been describing `OpExecutor` as unbuilt.

### `@no_idempotency` works, and idempotency admission moves to a new L3 crate — breaking

`@no_idempotency` has parsed since before it was written down and done nothing at runtime —
`crates/cratestack-axum/src/idempotency/mod.rs` documented the wiring as a follow-up that never
landed, and `idempotency-rate-limit-declarative-surface.md` §6 declared its own ticket unopenable
until `OpExecutor` had a concrete plan. It now works: a procedure carrying the attribute takes no
idempotency reservation, on REST and on RPC.

The mechanism is ADR 0015's first slice. A new crate, `cratestack-exec`, occupies layer 3 — the
slot `docs/adr/layers.toml` recorded as "empty by design" — and owns the admission decision:

```rust
let admission = executor.admit(&OpInput { op, principal, idempotency_key, fingerprint, ctx }).await?;
// Bypass | Reserved { token } | Replay(record) | InFlight | Conflict
```

`IdempotencyLayer` becomes the thin adapter around it that `rpc-transport.md` §4 predicted. It has
two dependencies, `cratestack-core` and `uuid`, because `layering.md` §2's two L3 exclusions hold:
the request fingerprint arrives already computed (method, path and content-type are transport
facts), and no `&mut Transaction` crosses the boundary — audit persistence stays at L2, where its
"the audit row commits with the mutation" guarantee requires it to be.

**Nothing changes for an existing consumer.** Honouring the attribute is opt-in, via a resolver
that reads the generated descriptors, mirroring how `@no_rate_limit` is wired:

```rust
IdempotencyLayer::new(store, ttl)
    .with_op_resolver(build_rpc_op_resolver(cratestack_schema::axum::OPS))
// or, for REST schemas:
    .with_op_resolver(build_rest_op_resolver(cratestack_schema::axum::ROUTE_TRANSPORTS))
```

**A nested router must be told its mount point.** Descriptors record the path the schema
declares (`/$procs/notify`); `MatchedPath` and `Uri::path` report the full path including the
mount, so under `Router::nest("/api", router)` — the example this crate's own README gives —
every lookup misses and the attribute silently does nothing. Use
`build_rpc_op_resolver_with_prefix("/api", OPS)` / `build_rest_op_resolver_with_prefix(...)`.
The prefix is supplied rather than inferred: nothing in a request says which leading segments
were the mount, and guessing would trade a silent no-op for a silent mis-match.

Two related fixes. `@no_idempotency(true)` used to pass `cratestack-cli check` with `schema OK`
and then emit `idempotent_by_default: false` — the argument was accepted and silently did the
opposite of what it said; arguments and duplicates are now parse errors. And a bypassed op no
longer pays the 2 MiB idempotency request-body cap it was skipping the response cap for, so a
`@no_idempotency` POST larger than that succeeds exactly as it would without the header.

That second fix has a visible half worth calling out: an exempt op no longer runs the principal
fingerprint either. If you install a resolver, a `@no_idempotency` request that previously drew
#416's `412 Precondition Failed` — no `Authorization` header and no `ConnectInfo<SocketAddr>`
peer — now succeeds, and stops contributing to that check's once-per-process warning. This is
intended: the fingerprint exists to namespace a reservation, and an exempt op takes none. It
only affects ops the schema marks exempt, and only once a resolver is installed.

Install no resolver and every request looks unresolved, and unresolved **reserves** — so the layer
guards exactly what it guarded before. That fail-closed direction is the inverse of the rate-limit
filters' (a miss there throttles; a miss here reserves), because the two descriptor flags are
polarised opposite ways. Both mean "when in doubt, apply the protection", and both are tested for
the miss rather than only the hit.

`RouteTransportDescriptor` gains `idempotent_by_default`, which RPC's `OpDescriptor` already had.
**Breaking**: it is a required field on a struct that is not `#[non_exhaustive]`, so any
hand-written literal needs the new field; in practice these are emitted by codegen.

The three new types in `cratestack-exec` — `Admission`, `OpAdmission`, `OpInput` — *are*
`#[non_exhaustive]`, which is deliberate and is the opposite call from the one above. Slices 2
and 3 add exactly the variants and fields this would otherwise force a second breaking release
for (a rate-limit refusal, a policy denial, the context slot `OpInput::ctx` reserves), and the
crate is unreleased, so the marker costs nothing today. Build them with `OpInput::new` /
`with_ctx` and `OpAdmission::new` / `unresolved` / the two `From` impls. This follows the
existing house precedent (`CratestackError`, `OpKind`, `cratestack-sql`'s `ConflictTarget`,
`StoreErrorPolicy`) rather than introducing it. One consequence is load-bearing: an external
exhaustive `match` on `Admission` now needs a wildcard arm, and `cratestack-axum`'s is
fail-closed — it refuses the request rather than falling into either arm that would run the
handler. REST needed it because shipping this on RPC alone would
have reproduced #474 — a fix that works on one transport and silently no-ops on the other.

Still at L4 and unchanged: rate limiting (slice 2), audit fan-out, and row-level `@@allow` replay
for subscriptions (slice 3). `invoke_with_db` keeps its signature; an idempotent variant is
additive and separate.

### breaking (#871): the rate-limit bucket keyspace is bounded

`RateLimitLayer` runs before authentication, so the `Authorization` header its default key function
hashes has been validated by nobody. Measured in the #846 security review: 20 requests with a
rotating bearer token created 20 distinct Redis keys, each with a ≥60s TTL, and driving that to
`maxmemory` made every subsequent write fail. #846 stopped that from *disabling* the limiter; this
closes the primitive.

The default key derivation now carries a **cardinality budget** that the store applies atomically
with the token consumption (a separate lookup would race — N concurrent requests each read "under
budget" and each mint a bucket):

| Request carries | Bucket key | Scope | Cap | Charged past the cap |
|---|---|---|---|---|
| `VerifiedPrincipal` extension | `princ:<sha256>` | — | none | — |
| `Authorization` + `ConnectInfo` | `auth:<sha256>` | `peer:<addr>` | **128** | the peer's own `ip:<addr>` bucket |
| `Authorization`, no `ConnectInfo` | `auth:<sha256>` | `global` | **8192** | one `overflow` bucket |
| `ConnectInfo` only | `ip:<addr>` | — | none | — |

`<addr>` is the peer address for IPv4 and its **/64 prefix** for routable IPv6 — in the scope
*and* in every bucket key. A /64 is the smallest block routinely delegated to one subscriber, so
leaving bucket keys un-aggregated let an attacker rotate the source address inside their own
prefix and evade the cap entirely. **The accepted cost: two distinct hosts inside one routable
IPv6 /64 share a throttling bucket.** IPv4 is not aggregated (a /24 under CGNAT is thousands of
unrelated subscribers), and **IPv4-mapped addresses (`::ffff:a.b.c.d`, which is how a dual-stack
`[::]` listener delivers every IPv4 client) are unwrapped to their IPv4 form before any
aggregation** — without that, every IPv4 client in the world shares one `ip:::/64` bucket.

Bucket key *shapes* are unchanged, so no existing bucket moves. Past the cap a caller is collapsed
onto its own peer bucket rather than refused — refusing would hand an attacker a deterministic
outage of every rate-limited route, the failure mode #846 was fought over. Under the cap, distinct
callers still never share (#416).

**Behaviour changes to know about:**

- `InMemoryRateLimitStore` now evicts. Buckets idle for a full TTL (`cratestack_core::
  bucket_ttl_secs`, the same horizon Redis's `EXPIRE` uses) are dropped by an amortised sweep, and
  live buckets are capped at `DEFAULT_MAX_BUCKETS` (**100 000**) — past which a request for a
  *new* identity is refused with `CratestackError::Internal`, a logical class that stays closed
  under every `StoreErrorPolicy`. Existing buckets keep being served. `with_max_buckets(n)` raises
  it; `without_max_buckets()` removes it.
- `RateLimitStore` gains `consume_bounded`. It has a default that delegates to `consume` and
  reports `Charged::Unbounded`, so **third-party stores keep compiling and behaving identically** —
  but they are not bounded, and the layer says so in a throttled `WARN`.
- New: `RateLimitBucketBudget`, `VerifiedPrincipal`, `UnverifiedAuthPolicy`, and the builder methods
  `with_bucket_budget` / `without_bucket_budget` / `with_unverified_auth_policy`.
  `RateLimitService` moved to its own module (the re-export path is unchanged).
- `RedisRateLimitStore` writes one new key kind, `<prefix>:rls:<sha256(scope)>` — a scope's member
  set, a `ZSET` scored by last use. `consume` (no budget) creates none.
- **`window` (default 60s) is a floor on a sliding per-credential slot, not a fixed window.** Each
  admitted credential holds a slot for `max(window, bucket_ttl_secs(config))` after it was **last
  used**; slots expire individually. So a slot always outlives the bucket it admitted (no fresh
  generation can open beneath a live one), an actively-used caller never loses its slot, and a peer
  whose tokens rotate reclaims the slots of credentials it stopped using instead of being capped at
  its first `max_distinct` forever. `cratestack_core::scope_ttl_secs` and `MAX_TTL_SECS` are new and
  public at the crate root; a `Duration::MAX` window is now clamped rather than failing every request.
- **`InMemoryRateLimitStore`'s cap now bounds the scope index too.** Admission is gated on the
  bucket being creatable, so a request refused at the cap no longer interns a scope entry and a
  member key on its way out. New `#[doc(hidden)] _scope_count()` seam alongside `_bucket_count()`.

**Not bounded, stated plainly:** distinct peers (a botnet), stores that do not implement
`consume_bounded`, `with_key_fn` overrides (the layer cannot see the derivation, so bounding it is
the consumer's job), Redis Cluster (three un-hash-tagged keys → `CROSSSLOT`, refused loudly rather
than hash-tagged onto one node), and distinct hosts sharing one routable IPv6 /64.

Full write-up, including why verified principals are opt-in rather than the default and why IPv6 is
aggregated but IPv4 is not: `docs/design/ratelimit-bucket-cardinality.md`.

### `cbor-example-verify`'s headless-Chrome step no longer flakes on a cold CI runner

The `flutter (cratestack_cbor example — linux + web, real builds)` job failed three times in one
day on unrelated PRs and on `main` (runs 33694021063, 33771671818, 33772875028), always with every
real build step green and always the same shape: `verify_web_console.dart` launched headless
Chrome, then ~15s later threw `Bad state: Chrome DevTools Protocol never became ready on 9333` — and
a plain rerun always passed. Three compounding root causes, all in
`dart-packages/cratestack_cbor/example/tool/verify_web_console.dart`:

- The DevTools-readiness poll had a hardcoded 15s deadline (200ms interval) — too tight on a loaded
  runner. It is now 60s by default (250ms interval), overridable per-run via
  `--devtools-ready-timeout-seconds` or `CRATESTACK_CBOR_DEVTOOLS_READY_SECONDS`.
- Chrome's stderr was discarded (`process.stderr...listen((_) {})`), so a failure explained nothing.
  It is now captured (bounded to the last ~4 KB) and included in the thrown error.
- Nothing checked whether the Chrome process had already exited, so a dead Chrome still waited out
  the full deadline before failing. The wait now races the poll against `process.exitCode` and fails
  immediately, with the real exit code, the moment Chrome dies.

A readiness failure now also gets one automatic relaunch (fresh Chrome process, logged loudly, same
port if it frees up in time or the next port otherwise) before giving up; a second failure is fatal
with full diagnostics from both attempts.

`verify_web_console.dart` is split into `verify_web_console/{chrome_launch,chrome_stderr_capture,
devtools_ready,fake_devtools_server,hard_timeout_watchdog,options,self_test,
self_test_subprocess}.dart` to keep every file under this repo's 200-line convention — the script's
contract (exit codes, `CRATESTACK_CBOR_EXAMPLE_RESULT` marker semantics, existing CLI options) is
unchanged.

**This fix's own first landing hung the job it was fixing** — this PR's own CI run sat for the full
45-minute `timeout-minutes` after printing `PASS:`, with the tool's Dart process still alive as an
orphan the runner had to force-kill. `waitForDevtoolsReady` reading `process.exitCode` (needed for
the "did Chrome already exit" check above) opens a native exit-watch handle that keeps the Dart
isolate alive until the process is truly reaped, and a bare `process.kill()` (SIGTERM) doesn't
guarantee that — the old script never touched `process.exitCode` at all, so it always drained
cleanly regardless. Fixed by not relying on the event loop draining at all: every exit path now
tears down deterministically (`ChromeProcess.shutDown`, escalating to SIGKILL if SIGTERM doesn't
reap the process within 5s) and finishes with an explicit `exit(code)`. A new in-process
`HardTimeoutWatchdog` (`--hard-timeout-seconds`, default 180s) is a backstop against any future
regression of the same shape, and `just cbor-example-verify` now also wraps the tool invocation in
`timeout 300` as a second, OS-level line of defence.

`verify_web_console/self_test.dart` (manual, not CI-wired, ~20s) now proves four things: a fake
Chrome exiting with stderr fails fast with that stderr and exit code; a fake DevTools server which
only becomes ready after 20s fails under the old 15s deadline but succeeds under the new 60s
default; a fake Chrome that keeps running after the marker is observed still lets the tool exit
within 5s; and the hard-timeout watchdog fires and exits 2 when the marker never arrives. Removing
the teardown/`exit(code)` reproduces the hang in the third of those (confirmed while writing this
fix — it fails by timing out, not by a wrong assertion).

## 0.11.0 (2026-09-03)

### The Marketplace item page lags a successful publish

After `publish (Marketplace)` succeeded for v0.10.1, the listing page returned 404 for several
minutes — in both publisher casings — while the extension was already fully published with all five
target platforms. That is the same write-path/read-path split that makes `npm view` unreliable
immediately after publishing, and it reads exactly like a failed publish.

The verification section now says so, and gives the `extensionquery` gallery API call to use instead:
it is consistent with the write path and returns `targetPlatform` per version, so it also confirms all
five targets landed, which the item page does not show directly.

Also recorded: `itemName` is case-insensitive. Both `cratestack.` and `Cratestack.` resolve, which
matters because the gallery API reports the publisher as `Cratestack` while `package.json` declares
`cratestack` — enough of a mismatch to look like a problem when it isn't.


### The extension's display name is `CrateStack Schema`

`displayName` moves from `CrateStack`, which the Marketplace rejects as already taken. This is
independent of the extension ID: `cratestack.cratestack-vscode-plugin` was accepted at v0.10.1 and
the publish failed anyway, on the display name alone, after auth and package validation had both
passed.

Nothing public holds the old name — an `extensionquery` for `CrateStack` across the entire gallery,
not just VS Code extensions, returns zero results. Whatever reserves it is unlisted, removed, or
internal, which means gallery search cannot be used to check a candidate name in advance. Only a real
publish attempt answers the question.

Open VSX published `CrateStack` at v0.10.1 without objection, so the two registries genuinely
disagree about this name's availability; v0.10.1 is live there under the old display name.

### `release-vscode.yml` accepts a Marketplace-only manual dispatch

Dispatching the workflow builds all five targets and publishes to the Marketplace alone;
`attach-github-release` and `publish-openvsx` are gated `if: github.event_name == 'push'`, so a manual
run can neither create a Release nor reach Open VSX.

This amends the rule stated in that workflow's own header — *"a throwaway `workflow_dispatch` test run
must never reach either registry"* — and narrows it to Open VSX, which keeps the guarantee absolutely.
The rule was written to stop accidental publishes of throwaway artifacts. The `displayName` collision
above is the case it did not anticipate: a rejection discoverable only at publish time, on a field
baked into the vsix at package time, where a failed release is bumped past rather than re-run. Under
the old rule every candidate name costs a version. A failed manual publish costs nothing, because the
Marketplace only consumes a version on success.

The trade is that a successful probe is a real publish, and can put a version on the Marketplace whose
artifact differs from the one attached to that tag's GitHub Release — which is exactly what happens
when the probe is what fixed the artifact. Cosmetic, resolved at the next real tag, and documented at
the point of use rather than left to be discovered.

### Rate-limit store failures fail open only for transport errors, and every middleware error body is typed — breaking (#846)

A single dropped Redis connection in `RateLimitLayer` took a production RPC call down twice over: the
layer turned the store error into a 500, and the 500's body was a bare `text/plain` string, so the
generated client reported `RPC call returned status 500 with an unrecognized error body` rather than
a code it could branch on.

**`StoreErrorPolicy` — the breaking part.** `RateLimitLayer` gains
`with_store_error_policy(...)`, defaulting to `StoreErrorPolicy::Allow`. `Allow` is
**class-conditional**, not a blanket fail-open: it serves a request unthrottled only when the store
failure is *transport-class* — the socket broke, the server is unreachable — and refuses every other
store failure exactly as `StoreErrorPolicy::Deny` does. Backends signal the transport class with
`CratestackError::Unavailable`; anything else they return stays closed.

That distinction is the whole design, and it is not the one this change originally shipped with. A
blanket fail-open rests on the premise that a store failure is never caller-controlled, and that
premise is false: the default key function hashes an **unvalidated** `Authorization` header (the
layer runs before authentication), so an unauthenticated caller mints one Redis key per request just
by rotating that header. Driven to `maxmemory`, every write then fails with `OOM` — and a blanket
fail-open would serve *every* request through, including from buckets already exhausted. That is a
global limiter bypass reachable by anyone. This change closes the bypass but not the primitive
underneath it — an unauthenticated caller can still mint one Redis key per request, which is tracked
separately as #871. An `OOM`, a `NOPERM`, a poisoned mutex or a malformed reply are all
reachable-and-refusing, do not self-heal, and stay closed. A broken pipe is caused by
nobody, fixable by nobody in the request path, and self-heals — refusing there would convert a
limiter hiccup into a simultaneous outage of every rate-limited route, which is why it is the one
class that degrades to unlimited. Key derivation itself remains fail-closed under both policies
(#416) for exactly the reason the `OOM` case does.

**Set `StoreErrorPolicy::Deny` to keep the previous behaviour** — every store failure, transport
included, refuses the request exactly as before this change. That is what deployments using the
limiter as a security control (a paywall, a brute-force guard) rather than a capacity control want.
`RateLimitConfig` has no env-driven surface, so this is a builder-only knob; there is no environment
variable to set.

**A bounded store lookup, also new.** `with_store_timeout(Duration)` (default 500ms) caps one
`consume` — first attempt *and* any backend-internal retry — as a single budget, and reports an
elapse as a transport-class failure. Without it, "degrade to unlimited" silently meant "hang, then
allow": `redis`'s `ConnectionManager` defaults both its connection and response timeouts to `None`,
so each attempt awaited an unbounded reconnect cycle, measured at 9.46s and doubled to 18.92s by the
retry. Nineteen seconds of blocking is worse for the caller than the refusal it replaced, and is
itself a denial-of-service lever. Both Redis stores now also configure explicit connection/response
timeouts on the `ConnectionManager` (2s each), so a store used outside this layer is bounded too —
including `RedisIdempotencyStore`, which stays fail-closed but now fails promptly.

**Check the 500ms default against your Redis latency.** A store whose p99 `consume` exceeds the
budget is classified transport-unavailable and, under the default `Allow`, served **unthrottled** —
so an under-provisioned or cross-region Redis turns into a silent partial limiter bypass rather than
a slow one. Deployments with a Redis in another region, or a heavily loaded one, should raise the
budget with `with_store_timeout` (or set `Deny`) rather than take the default on faith. The
per-10s `WARN` names the elapse, so the condition is visible, but it is visible only if someone is
reading.

**Typed error bodies, both middleware layers, both transports.** Every response the two tower layers
emit themselves now carries the framework's own codec-negotiated error envelope, encoded through the
same `Accept` negotiation and the same two wire shapes the generated handlers use — the REST
`CratestackErrorResponse` for ordinary paths, `RpcErrorBody` for RPC ones. That covers the rate-limit
layer's throttled `429`, its identity refusal and its refused store error, and — a deliberate scope
extension, same crate and same bug class — the idempotency layer's key conflict, in-flight `409`,
fingerprint refusal and buffer-limit errors. The idempotency layer gets **no** fail-open policy: a
failed idempotency store must keep failing the request, which is the entire point of having one.

Content negotiation never rewrites the status of these responses. `Accept` is caller-controlled, so
passing a negotiation failure through would let any caller downgrade its own throttle — `Accept:
text/html` turned a `429` into a `406`, and a malformed `Accept` into a `400`. An unsatisfiable or
malformed `Accept` now falls back to the default codec and keeps the original status, which RFC 9110
§12.5.1 explicitly permits for a server-originated response.

The `429` needed a code of its own, so `CratestackError` gains `TooManyRequests` (additive, the enum
is `#[non_exhaustive]`) mapping to `TOO_MANY_REQUESTS` over REST and gRPC-style `resource_exhausted`
over RPC. Every client that maps codes back to statuses carries an arm for it: the Rust client, the
TypeScript and Dart RPC runtimes, and `@cratestack/link-batch`'s `errorStatus` — that last one
matters most, because a `/rpc/batch` response is always HTTP 200 and the per-frame status is
synthesized from the code, so a missing arm turned a throttle into a synthetic 500.

Consumers who assert on these bodies as text will see the change: a throttled response is now a CBOR
(or JSON, per `Accept`) `{code, message, details}` map rather than the string `rate limit exceeded`.
`Retry-After` and the `X-RateLimit-*` headers are unchanged.

**Retry-once in the Redis rate-limit store.** `RedisRateLimitStore::consume` re-issues its script
exactly once when the first attempt fails with a transport-class error, keyed on
`RedisError::is_unrecoverable_error` — precisely the set `ConnectionManager` itself reconnects on, so
"the driver considers this connection finished" and "we treat it as transport-class" cannot drift
apart. That set also covers `ErrorKind::Parse`, a half-read reply from a dying socket, which a
narrower connection-dropped test misses. Per `ConnectionManager`'s own contract (see
`docs/design/redis-store-connection-reuse.md`, #174) the command that observes a dropped connection
still fails while the manager reconnects in the background, so a Redis idle-timeout used to cost
exactly one user-visible request; the retry awaits the replacement connection instead. Deliberately
bounded: exactly one retry, never a loop, and never for a deterministic refusal such as `OOM` or
`NOSCRIPT`. `consume` is not idempotent, so a retry after a mid-flight drop can spend a second token;
that is one token out of a bucket that exists for approximate capacity protection, against a failed
user request. The idempotency store gets no such retry, for the opposite reason.

Both store-error `WARN`s are rate-limited (10s and 60s budgets, carrying the count they suppressed),
since an attacker-induced outage must not double as a log-volume amplifier. The mechanism is a new
public module, `cratestack_core::log_throttle` (`LogThrottle`/`ThrottleDecision`) — additive API,
usable by any crate with the same problem, and deliberately not a general-purpose rate limiter: no
token bucket, no configuration, no allocation.


### `@cratestack/cbor-node` ships musl (Alpine) platform packages

`napi.targets` gains `x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl`, so
`@cratestack/cbor-node` builds a binary for Alpine on both architectures and — once the one-time npm
bootstrap described below is done — publishes `@cratestack/cbor-node-linux-x64-musl` and
`@cratestack/cbor-node-linux-arm64-musl` alongside the five existing platform packages
(cratestack#850). Alpine consumers are not gated on that bootstrap: the main package's tarball
bundles every `.node` binary and the loader prefers the bundled file over the subpackage, so a
released `@cratestack/cbor-node` initializes on Alpine either way.

The failure it fixes was not a *fallback* to something slower — it was fatal. The generated
`native.mjs` detects musl and looks only at the `-musl` names; the `-gnu` binary sitting next to it
is never attempted, and the loader ends at *"Cannot find native binding. npm has a bug related to
optional dependencies…"*, which points at npm rather than at the missing platform. Reproduced by
loading the glibc `.node` under `node:22-alpine` before the change, and fixed under the same image
after it.

The `wasm32-wasi` branch further down that loader is dead: nothing publishes a `.wasi.cjs` or a
`@cratestack/cbor-node-wasm32-wasi` package, so it only appends another `Cannot find module` to the
error chain. Left alone deliberately — it is generated output, and the fix for musl is musl binaries.

`build-cbor-node` grows two legs. They cross-compile glibc→musl with zig + `napi build -x`, which is
what napi-rs documents today; the `nodejs-rust:lts-alpine` image it used to recommend is deprecated.
Each leg runs on the runner architecture it targets, so each one then **loads what it just built
under `node:22-alpine`** and asserts a fixed encode/decode vector through the package's own
`native.mjs`. That step is the point: cratestack#850 was a load failure that a build-only pipeline
reported as green for an entire release line, and it is now checked on the arm64 leg as well as x64,
on real hardware rather than emulation.

### `publish-npm-cbor-node` no longer stakes the release on one platform name

Adding a napi target adds an npm package name that has never been published, and npm's Trusted
Publishing categorically cannot create a name (npm/cli#8544) — the first publish of any name is
manual. The old shape turned that into a release-wide failure: `prepublishOnly` ran
`napi prepublish -t npm`, which published each platform subpackage *sequentially from inside* the
root `npm publish`, so the first 404 aborted the hook — earlier platform packages live, later ones
skipped, the main package never published, and the tag's version number spent.

`prepublishOnly` now runs with `--skip-optional-publish` and the job publishes each
`npm/<platform>` package itself, through the same `npm-publish.sh` wrapper every other package here
uses. The loop attempts **every** name, publishes the main package whether or not the loop
succeeded, and only then exits non-zero listing what failed. An un-bootstrapped platform name costs
a red job, not a release.

The same change closes a pre-existing hole that adding targets had made reachable: in rehearsal mode
the root `npm publish --dry-run` does not propagate `--dry-run` into the `prepublishOnly` hook, so
`napi prepublish` was attempting real subpackage publishes during a run whose contract is "writes to
no registry". Each name now goes through the wrapper, which honours `NPM_PUBLISH_REHEARSAL`.

**The two new names needed a manual first publish**, since npm Trusted Publishing cannot create a
name (npm/cli#8544). Both were bootstrapped on 2026-09-02 and are live at 0.10.1
(`npm view @cratestack/cbor-node-linux-x64-musl libc` → `musl`), so nothing is outstanding — but
the next target added to `napi.targets` will need the same treatment.

That bootstrap procedure in `docs/tooling/npm-publishing.md` was rewritten in the same change, and
the old version of it is now actively wrong rather than merely dated: it told you to `npm publish`
at the package root and let the `prepublishOnly` hook create and publish the subpackage as a side
effect, which `--skip-optional-publish` disables. The new procedure publishes `npm/<platform>/`
directly — it is a complete standalone package (own `package.json`, no `scripts` key, so no hook
runs; verified with `npm pack --dry-run` inside it), which also means the all-targets validation is
never reached and the old "temporarily narrow `napi.targets`" workaround is gone. The binaries come
from `gh run download`, so no local Rust or zig toolchain is needed, and each new name still needs
its own Trusted Publisher entry afterwards before CI can publish its next version.

### `napi.targets` and the `build-cbor-node` matrix are checked against each other

`.ci/napi-targets-check.sh` (`just verify-napi-targets`), wired as its own CI job that invokes
that same recipe. The platform list is duplicated between
`packages/cratestack-cbor-node/package.json` and `release-cli.yml`, and `release-cli.yml` cannot be
exercised on a PR — its first execution against any change is a production release. So a mismatch
produced no signal until a tag was already pushed. Both directions are errors: a target with no
matrix leg aborts the publish job, and a matrix leg with no target builds a binary that is silently
dropped, which is the shape of #850 itself — a platform users needed, absent, with CI green.

The `build-cbor-node` legs also now add their cross-target to the *pinned* toolchain rather than to
`stable`. A release rehearsal on the first version of this change failed both musl legs with
`error[E0463]: can't find crate for 'core' … the x86_64-unknown-linux-musl target may not be
installed`: `dtolnay/rust-toolchain@stable`'s `targets:` input installs std for `stable`, while
`rust-toolchain.toml` pins 1.98.0 and cargo selects that inside the checkout. `build-cbor-macos` and
`build-cbor-ios` already carried the same workaround.

Still uncovered: `win32-arm64`. `--no-native-cbor` remains the escape hatch there.


### A `.cstack` schema can declare a parameterized custom SQL query

`query <name>(<arg>: <Type>, ...): <ResultType>` is a new top-level block carrying an
opaque SQL body and a policy:

```cstack
type LoyaltyFeeSummary {
  total     Int
  thisMonth Int
}

query loyaltyFeeSummary(userId: String, cutoff: DateTime): LoyaltyFeeSummary
  @@sql("""
    SELECT
      COALESCE(SUM(discount), 0)::bigint AS "total",
      COALESCE(SUM(discount) FILTER (WHERE created_at >= $2), 0)::bigint AS "thisMonth"
    FROM loyalty_fee_events
    WHERE user_id = $1
  """)
  @allow(auth() != null && auth().subjectId == userId)
```

Call it as `db.queries().loyalty_fee_summary(&args, &ctx).await`. This is the last of epic
#488's five gaps: two aggregates in one round trip, a `FILTER (WHERE …)` clause, a window
function or a CTE had no expression in `.cstack` at all — the generated aggregate builder
handles exactly one column and one aggregate per call — so any service that needed one was a
direct `sqlx` dependent. `examples/declarative-query-verification` proves it isn't any more,
from a `Cargo.toml` with no `sqlx` line and a `src/` with no SQL string in it, against a real
Postgres in CI.

What the framework checks that hand-written `sqlx` cannot:

- **`$N` references, at build time, in both directions.** A `$3` past the declared parameter
  count fails `cargo check`, and so does a declared parameter no `$N` uses. Both are needed:
  typing `$3` where you meant `$2` trips the first, but only the second names the parameter
  that silently went dead.
- **`@allow`/`@deny`, unconditionally, before any SQL runs.** There is one generated entry
  point and no unchecked variant, so there is nothing to bypass by construction. A query that
  declares no `@allow` denies everyone.
- **The result is a declared `type`**, decoded into real Rust fields.

Deliberate limits, so none is discovered as a surprise:

- **A query reads only, and the database enforces it.** The statement runs inside a Postgres
  `READ ONLY` transaction, so `INSERT`/`UPDATE`/`DELETE`/`TRUNCATE` and DDL are refused with
  SQLSTATE `25006` — including inside a data-modifying CTE like
  `WITH ins AS (INSERT … RETURNING …) SELECT …`, which is an ordinary `SELECT` to the driver.
  A write reaching the database this way would bypass `@@audit`, the `@@emit` outbox,
  `@version`, soft-delete, `@@internal` and the target model's own write `@@allow`. Use a
  `procedure` or a model write builder to change data.
- **A query runs on its own pooled connection**, and takes a *second* one while it does. It
  does not observe uncommitted writes made by an enclosing `db.transaction(...)` — read after
  that transaction commits. And on a pool with no free slot, calling a query from inside a
  transaction blocks for `acquire_timeout` and then fails with "pool timed out while waiting
  for an open connection": a deadlock on a small pool, not just a stale read.
- **The policy gates whether the call is permitted, not which rows match.** Nothing injects a
  `deleted_at IS NULL` predicate or a row-level `@allow` filter into a `query` body the way
  every generated read gets one. Query a soft-delete-enabled model's table and deleted rows
  count toward your totals unless you say otherwise. You own every predicate.
- **Postgres only.** A `query` under `include_embedded_schema!` or `db = None` is a compile
  error naming the block. There is no `@@embedded_sql` twin — the escape hatch exists for
  Postgres spellings no portable dialect could translate.
- **No client surface.** No REST route, no RPC op id, no Rust/Dart/TypeScript stub, no
  migration output. A query is reachable only from Rust already running in the process.
- **Column names are the declared field names, verbatim.** A `type` field `thisMonth` decodes
  from a column named `thisMonth`, so alias it `AS "thisMonth"` — quoted, since Postgres folds
  unquoted identifiers to lower case. A mismatch fails loudly at first execution rather than
  resolving to something else.
- **Parameters** may be `String`, `Cuid`, `Int`, `Float`, `Boolean`, `DateTime`, `Uuid` or
  `Bytes`, required arity. `Decimal` is excluded for now because its Rust type depends on the
  schema's `decimal =` backend; a `Decimal` *result* column is unaffected. Widening the list
  later is additive.

`auth().isSystem()` now works in a `procedure` or `query` `@allow` as well as a model's. It
has been available on the model read path since #486, but the procedure policy dialect never
got an arm for it, so `@allow(auth().isSystem())` failed to compile with a message about
string literal arguments. A system-caller reconciliation read is the case this whole feature
exists for, so it could hardly stay unsupported.

**Breaking, for anyone matching `ProcedurePredicate` exhaustively:** that enum gained an
`AuthIsSystem` variant, and is now `#[non_exhaustive]` — the convention
`cratestack_core::CratestackError` and `TransportStyle` already follow. Adding the attribute in
the same release as the variant costs nothing extra (the variant already breaks such a match)
and stops the next variant doing it again. Add a `_ => …` arm. Constructing variants is
unaffected, which is what generated code in every consumer crate does.

Two shared fixes fall out of the same work and apply to `view` as well as `query`, since both
read their SQL through one extractor: a `@@sql`/`@@server_sql` argument that is not a quoted
string is now a schema error naming the accepted forms (it used to yield an empty body — for a
query that meant `SQL = ""` with every `$N` check skipped; for a view, silent treatment as
embedded-only), and `\"` inside a single-line body is now unescaped rather than passed to
Postgres literally.

Purely additive: no existing schema changes behaviour, and `query` was not previously a valid
top-level keyword.

Design: `docs/design/declarative-custom-query.md`, accepted in #488's 2026-09-02 decision
comment. That decision also settled #488's open question 2 — using CrateStack as an ORM is a
supported posture — now recorded as `docs/adr/0018-orm-posture.md`.

Closes #867. Refs #488, #515.


## 0.10.1 (2026-09-01)

### `azure/login` needs `allow-no-subscriptions` for Marketplace publishing

The `cratestack-vsce-publish` managed identity holds no RBAC role on the subscription, and needs
none: publishing authenticates to Azure DevOps, not to ARM. `azure/login` nonetheless enumerates
subscriptions by default, finds zero, and aborts with `No subscriptions found for ***` — *after* a
successful OIDC exchange, so it reads like an authentication failure while the federation is in fact
working correctly.

Found by the first real run of the `Marketplace Identity ID` workflow, which failed exactly here.
`publish-marketplace` in `release-vscode.yml` made the identical call, so the first genuine
Marketplace publish would have failed the same way on a release tag rather than on a throwaway
dispatch. Both now pass `allow-no-subscriptions: true`.

The flag alone is not enough: with `subscription-id` still passed, `azure/login` stops enumerating
and starts *selecting*, failing `The subscription of '***' doesn't exist in cloud 'AzureCloud'`
instead. Both call sites now omit it too, so `AZURE_SUBSCRIPTION_ID` is no longer read by any
workflow — kept as a secret only because a future ARM-touching job would want it.

Both failures land after a successful OIDC exchange, and both advise `Double check if the
'auth-type' is correct`, which is the one thing that was never wrong in either case.

Fixed this way rather than by granting the identity a subscription role, which would also work and
would leave a standing ARM permission nothing in this pipeline uses.


### The VS Code extension is renamed `cratestack-vscode-plugin`

`packages/cratestack-vscode/package.json`'s `name` moves from `cratestack-vscode` to
`cratestack-vscode-plugin`. The `publisher` (`cratestack`) is unchanged, so the published extension
ID becomes `cratestack.cratestack-vscode-plugin` and the release assets become
`cratestack-vscode-plugin-<target>-<version>.vsix`.

Done now specifically because **nothing has been published to either registry yet** — Open VSX's
`cratestack` namespace reports `{"extensions":{}}` and there is no Marketplace item. An extension ID
is immutable once published: renaming afterwards orphans the old listing permanently, with no
redirect and no carry-over of install counts or reviews. This was the last moment the rename was
free.

Deliberately scoped to the manifest name. The directory stays `packages/cratestack-vscode`, so every
`working-directory:`, the `pnpm-workspace.yaml` glob, `repository.directory`, and `homepage` are
untouched. Two consequences worth recording, both verified rather than assumed:

* Every `turbo` filter in CI is path-based (`--filter='./packages/...'`), not name-based, so no
  workflow needed editing to keep matching the package.
* `pnpm-lock.yaml` keys workspace importers by path (`packages/cratestack-vscode:`), not by name, so
  no lockfile refresh was required — confirmed by a passing `pnpm install --frozen-lockfile`, which
  is what CI runs.

`test/vscode-suite.js` needed no change either: it derives the extension ID as
`${pkg.publisher}.${pkg.name}`, which is exactly the fix made after the earlier `vaam-store` →
`cratestack` publisher rename left a hardcoded ID that silently resolved to `undefined`. That
mechanism paid for itself here.

Historical CHANGELOG entries, the two path references in `release-vscode.yml`'s comments, and the
v0.7.16 `Invalid pattern` error quoted verbatim in that workflow all keep the old name on purpose —
they describe what things were called at the time, and rewriting quoted evidence would falsify it.

Also corrected in passing: `ci.yml`'s `js` job comment claimed the extension "has no
build/test/lint scripts, so turbo simply skips" it. That stopped being true when the package was
brought into CI; it defines all three and participates in that job. Only `@cratestack/cli` (a
`postinstall`-only package) is actually skipped.

### Publishing status docs match reality again

Both registry publish jobs are now configured and fire on the next tag. Open VSX has `OVSX_PAT` and
the `cratestack` namespace; the Marketplace has its publisher, the `cratestack-vsce-publish` managed
identity, a federated credential scoped to the `vscode-marketplace` environment, and the three
`AZURE_*` secrets. Neither has ever actually run a publish.

That second one changes the failure mode of a release. While `AZURE_CLIENT_ID` was absent,
`publish-marketplace` exited 0 and a tag stayed green no matter what; it can now turn a release red.
The step most likely to be missing is authorizing the managed identity **on the Marketplace
publisher**, which is the only one that succeeds silently at setup and fails at publish time with
`InvalidAccessException`. Both the doc and the workflow header now say so at the point of use.

`docs/tooling/vscode-publishing.md`, `RELEASE.md`, and `release-vscode.yml`'s header all described
both registries as "dormant" and the Marketplace as blocked on a Microsoft-account 2FA loop. All
three carried that same claim, so fixing one would have left two contradicting it. Each now states
the per-registry status, and the doc leads with a channel table.

Two things the old text never said, both of which are the actual source of confusion here:

* **Open VSX does not reach VS Code.** It serves Cursor, Windsurf, and VSCodium; Microsoft's VS Code
  build can only see the Marketplace. VS Code users stay on the manual `.vsix` download, without
  auto-updates, until the Marketplace path is finished — so the Open VSX work does not close that
  gap, and `product.json` `extensionsGallery` overrides are a per-user hack no publisher can ship.
* **A green `publish-openvsx` is not evidence of a publish**, because the job exits 0 when the
  secret is absent. The verification section now gives a `curl` against the Open VSX API, and flags
  that no publish has landed there yet.

The Marketplace setup's step 1 is also corrected: `az identity create` needs an explicit
`--location` (it fails `InvalidArgumentValue: Missing required field: --location` without one, even
though the resource group already has a region), and it does not create the resource group, so
`az group create` is now a real command in the block rather than an aside. Both were hit in order
while following the doc as written.

## 0.10.0 (2026-08-31)

### Generated client version ceilings follow the release line automatically

All five emitted floors — Dart's `cratestack_annotations`/`cratestack_builder`/`cratestack_cbor` and
npm's `@cratestack/refine`/`@cratestack/cbor` — are now ranges whose **upper** bound is derived from
the release line, while the **lower** bound stays a hand-verified constant.

The two halves answer different questions and only one of them is mechanical. A floor says "this
release is the first that carries what the generator emits" — a fact about published archives that no
arithmetic can derive. A ceiling exists to stop a client resolving across a pre-1.0 minor, and the
boundary it wants is always "the line after the one this generator was built from". A caret conflated
them: `^0.8.15` means `>=0.8.15 <0.9.0`, so the moment 0.9.0 shipped every generated client refused
the only releases a user could still install. That is #838, and closing it by hand means editing five
constants across two crates at every minor bump forever — a step #838 proves gets missed.

What changes today, at workspace 0.9.4:

| Package | Before | After |
|---|---|---|
| `cratestack_annotations` | `>=0.8.10 <0.10.0` | unchanged |
| `cratestack_builder` | `^0.9.3` | `>=0.9.3 <0.10.0` |
| `cratestack_cbor` | `^0.9.3` | `>=0.9.3 <0.10.0` |
| `@cratestack/refine` | `^0.8.0` | `>=0.8.0 <0.10.0` |
| `@cratestack/cbor` | `^0.8.15` | `>=0.8.15 <0.10.0` |

The two npm ones genuinely widen — they were capped below `0.9.0` and can now resolve the 0.9.x
releases the registry has carried since the 0.9.0 bump. Checked against npm rather than assumed: both
publish 0.9.1 through 0.9.4.

**A fully version-derived floor was considered and rejected on measurement, not principle.** Deriving
*both* bounds (at 0.9 → `>=0.8.0 <0.10.0`) fails twice. `0.8.0` was never published for
`cratestack_annotations` or `cratestack_builder` — pub.dev's 0.8.x line starts at 0.8.5 — so the floor
would name a version that does not exist. And pinned to 0.8.5, the generated client does not compile:

```text
error • The named parameter 'nonDefaultingListFields' isn't defined
        lib/src/models/board.dart:282:20 • undefined_named_parameter
```

Worth noting how that surfaced: `dart run build_runner build` exited 0 and wrote 13 outputs. Only
`flutter analyze` caught it. Codegen succeeding is not floor validation.

**What this costs.** Generator output is a function of the release version again in one component, so
`just bump` no longer leaves the committed snapshots and `examples/flutter-riverpod/client`
byte-identical across a **minor** bump (it still does across a patch bump). #754 decoupled these
deliberately, so this is a partial reversal of that decision rather than an oversight. The failure
#754 cared about does not return: that was a *floor* naming an unservable version, whereas a ceiling
is an exclusive upper bound that is supposed not to exist yet.

The arithmetic lives in a new `release_line` module per client crate, unit-tested against a
hand-written table (two-digit minors, tens boundaries, the 0.0.x line, pre-release suffixes). It is
duplicated rather than shared because the only crate both generators depend on is `cratestack-core`,
which holds runtime metadata, not codegen concerns — ADR 0014's layer direction is CI-enforced.

The #779/#849 tripwire literals survive unchanged in spirit: `native_cbor_generator.rs` still
hand-writes the **floor** and still turns red when the real constant moves, but composes the ceiling,
which by design names a version that does not exist yet and would otherwise redden every minor bump
for no defect.

### The generated Dart annotations floor is a range, and every emitted floor is now quoted

`CRATESTACK_ANNOTATIONS_FLOOR` moves from `^0.9.3` to `>=0.8.10 <0.10.0`.

`^0.9.3` was not an API-compatibility statement. It arrived with the lockstep 0.9.3 release rather
than because the generator started reading anything new off `cratestack_annotations`, which left the
constant contradicting its own doc comment — the justification said 0.8.10, the value said 0.9.3. By
this module's stated rule (raise a floor only when the generator emits an annotation argument the
floor release lacks) 0.8.10 is still the honest lower bound.

It has to be a range rather than a caret, for the same reason `cratestack_builder`'s own constraint
is one: `^0.8.10` means `>=0.8.10 <0.9.0` and forbids the 0.9.x release a generated client resolves
today, while `^0.9.3` has an **empty intersection** with the `^0.8.10` that every already-generated
client still declares. Only a range satisfies both. `<0.10.0` keeps the pre-1.0 ceiling a caret would
have given — deliberately bounded, since an open-ended `>0.9.0` would let pub resolve 1.0.0, a
forward-compatibility promise across a major that nothing here backs.

**All three emitted floors are now quoted in both pubspec templates**, not just the one that needs it
today. Unquoted, a leading `>` is YAML's folded-block-scalar indicator and `>=` is not a valid
header, so a bare range is a hard `ScannerError` at the consumer's `pub get` rather than a value that
parses wrongly. Quoting a caret is a no-op, so the next floor to become a range does not have to
rediscover this. Verified by unquoting the committed example client on purpose and confirming
`flutter pub get` fails in `Scanner._scanBlockScalar`, then confirming it resolves
(`cratestack_annotations 0.9.3`) once quoted.

The quoting rationale lives in non-rendering `{#` template comments rather than YAML ones, so it is
not shipped into every user's generated pubspec.

### Revert #845: the floor literal was a tripwire, and removing it was the wrong fix

#845 replaced `native_cbor_generator.rs`'s hand-written `CRATESTACK_CBOR_FLOOR` literal with a value
derived from `src/package_floors.rs`, on the grounds that the copy had drifted. Reverted, because the
drift *was the guard working*: it had caught an incomplete revert of the real constant during the
0.9.3 floor work. Removing it traded a working guard for a quieter test run.

The literal is deliberate on two counts, only one of which #845 accounted for. It is a regression
guard — a derived expectation would agree with the generator by construction and could not observe a
floor that wrongly tracks the release version (#779). It is also a **process** guard: raising the
real floor turns this test red, forcing the second edit to be a deliberate act with a reason
attached. The TypeScript twin says so outright — *"do not 'fix' it by deriving"* — and records the
tripwire working for #806. That instruction was there before #845 and should have settled it.

The real defect was legibility, and that is what is fixed instead. A disagreement used to surface as
three unrelated "pubspec must depend on cratestack_cbor" assertions dumping whole generated files,
which is what made it read as noise. Both crates now carry a `literal_matches_the_real_floor` test
that states it in one line and says what to do:

```
this file's CRATESTACK_CBOR_FLOOR literal (^0.9.3) disagrees with src/package_floors.rs (^9.9.9).
This is the tripwire, not a bug: raising the real floor is meant to force a deliberate second
edit here. Confirm ^9.9.9 names a version pub.dev actually serves, then update the literal.
```

Verified by forcing the real constant to `^9.9.9` in each crate and confirming the new test fails
with that message — and that the expectation itself is still the hand-written literal, so the
tripwire is intact rather than automated away.

A sweep for the same pattern found no other copies: the Dart `ANNOTATIONS`/`BUILDER` floors and the
TypeScript `REFINE` floor have no duplicates, as constants or bare literals. `CRATESTACK_CBOR_FLOOR`
is duplicated in both crates by design, and both are now guarded.

#845's own entry has been removed from this section rather than left standing. It described the
floor as "now derived, not hand-synced", which stopped being true in the same unreleased window —
both landed after 0.9.4, so nothing shipped either state. Leaving it would have made these notes
announce a change and its reversal as two independent features.

### PostGIS spatial columns are declarable (#842)

`cratestack-sql` has shipped `ST_Covers`/`ST_DWithin` filters since 0.6, and `cratestack-migrate`
has emitted `USING gist` indexes — but there was no way to *declare* the column they operate on.
`BUILTIN_TYPES` had no geospatial entry, so every PostGIS-backed model needed a hand-authored
migration stacked on the generated one, plus a duplicate "input" column in the `.cstack` to carry
the value a trigger derived from. `migrate diff` then reported `no changes` forever, so the
committed snapshot and the real table permanently disagreed about the table's columns.

A schema can now say what it means:

```cstack
extension postgis {
}

model DeliveryZone {
  id          Int    @id
  serviceArea Geography(Polygon, 4326)
  pickupPoint Geography(Point, 4326)?
  @@index([serviceArea], using: gist)
}
```

which emits `CREATE EXTENSION IF NOT EXISTS postgis;` and a real
`service_area geography(Polygon,4326) NOT NULL` column. `Geometry(...)` is accepted alongside
`Geography(...)`, the SRID is optional (`Geography(Point)` defers to PostGIS's own default), and a
bare `Geography` is a legal unmodified column. Subtype names are validated against PostGIS's
vocabulary — including the `Z`/`M`/`ZM` dimensionality suffixes — so `Geography(Polygone, 4326)` is
now a schema error rather than a runtime SQL error. Casing is normalised into the snapshot, so
re-casing a subtype doesn't read as a column change.

Alongside the column type:

- **`extension postgis { }`** joins the closed extension list, gated by a `postgis` Cargo feature
  forwarded from `cratestack-pg`/`cratestack-client` down to `cratestack-macros`/`cratestack-sqlx`,
  exactly like `pgvector`. `include_embedded_schema!` rejects it unconditionally — rusqlite ships no
  SpatiaLite, so no feature could make it valid there.
- **Generated `FieldRef`s** mean `covers_geography`/`dwithin_geography` stop being string-keyed. A
  typo in a column name is a compile error instead of a runtime failure.
- **`ST_Distance` ordering** via `FieldRef::order_by_distance_to(point)` — the ordering half of the
  pair whose filtering half is `dwithin_geography`, so "closest N within X metres" no longer needs
  the distance recomputed in application code after the radius filter returns.

Verified end-to-end against `postgis/postgis:16-3.4`: the DDL `cratestack migrate diff` generates
applies cleanly and produces columns Postgres reports as `geography(Polygon,4326)`, with a real
GIST index.

Two things #842 reported that turned out not to be bugs, recorded so they aren't re-filed:

- **An unrecognised scalar was already a parse error.** `validate_type_ref` has rejected unknown
  type names with ``unknown type `X` `` since #69, including in the 0.9.1 release the issue was
  measured against, and `migrate diff` goes through the validating parse path. `Geography` did not
  silently become `TEXT` — it failed to parse.
- **`scalar_to_postgres`'s fallback comment was wrong**, which is what made the above look like a
  bug. It claimed unknown scalars were "passed through unquoted — the developer is responsible",
  while the arm returns a literal `"TEXT"` and discards the name (it returns `&'static str`; it
  *cannot* pass the name through). The comment now describes what the code does and why the arm is
  unreachable from a `.cstack` file.

Also fixed, both surfaced by the new grammar: the field-line tokenizer split a type on the first
whitespace, and the procedure-argument splitter split on every comma — so any parametric type
containing a space or comma was silently truncated before reaching the type parser.

#### Breaking: the geospatial query surface is now behind the `postgis` feature

`SpatialFilter`, `SpatialPoint`, `point()`, `FilterExpr::Spatial` and the
`FieldRef::covers_geography` / `dwithin_geography` accessors have shipped unconditionally since
0.6. They now live behind `cratestack-sql`'s `postgis` feature, forwarded from each facade's own
`postgis` feature, so a build with no spatial columns doesn't carry the surface. Enabling it is one
line:

```toml
cratestack = { package = "cratestack-pg", features = ["postgis"] }
```

Off by default, matching every other extension feature. Note this is an API-surface gate, not a
dependency-weight one — PostGIS's wire format is EWKB, i.e. bytes, so the feature pulls in no
third-party crate at all.

### `cratestack migrate diff` no longer panics on a `pgvector` schema

Independent of the above, and a real bug found while wiring #842: `cratestack-cli` enabled neither
`pgvector` nor `postgis` on its `cratestack-migrate` dependency, but the emitter's gate assumes any
crate that can be handed such a schema was built with the feature on. The shipped binary can be
handed any schema, so `migrate diff` on a schema declaring `extension pgvector { }` hit a deliberate
`unreachable!`:

```text
internal error: entered unreachable code: ColumnType::Vector(3) reached the Postgres emitter
without the `pgvector` Cargo feature enabled on cratestack-migrate
```

Both features are now enabled unconditionally on that edge, for the same reason
`postgres-introspect` already was: DDL emission is a runtime capability of the shipped binary, not a
build variant.

### `up.pre.sql` is a real mechanism (#843)

**Breaking:** `cratestack_sqlx::Migration` gains an `up_pre: Option<String>` field. Code that
constructs it with a struct literal must add `up_pre: None`; the type now derives `Default`, so
`..Default::default()` works too. Nothing else about the type changed.

`migrate diff` used to prepend this to a blocking `up.sql`:

```
-- will fail on a non-empty table unless an `up.pre.sql` backfills
```

No such mechanism existed. Nothing wrote the file and nothing read it, so an operator who followed
the instruction literally got a file that was silently ignored and a deploy that failed with the
exact NOT NULL violation the warning was about — and only against a table with rows, which the
fresh scratch database CI migrates never has.

It exists now. `migrate diff` scaffolds `up.pre.sql` whenever it emits a blocking operation,
`cratestack_sqlx::apply_pending` runs it immediately before `up.sql` **inside the same
transaction**, and `Migration::checksum` covers it, so editing a pre-script after it has been
applied is drift like any other edit. `cratestack_service::migrations_from_dir` loads it.

Two details worth knowing:

- **Existing checksums do not change.** `up_pre` is mixed into the digest only when `Some`, and a
  scaffold left as comments is normalised to `None`. A migration with no pre-script hashes exactly
  as it did before this field existed — pinned by a test, because getting it wrong would turn every
  applied migration in every deployment into a `ChecksumMismatch` on upgrade.
- **SQLite gets no scaffold.** cratestack ships no migration runner for the embedded backend, so a
  file there would be exactly the phantom this change removes. Its guidance moved into `up.sql`,
  where a NOT NULL promotion means the 12-step table rebuild — SQLite has no `ALTER COLUMN`, and a
  pre-script could not help regardless.

The warning text was also wrong about *which* operation blocked: it always said "a required column
was added without a default", including for the `Optional → Required` promotion in the report,
where no column is added at all. Warnings are now generated per-op from the same list that drives
the scaffold, so the two cannot disagree. Where a pre-script genuinely cannot help — a newly added
required column does not exist yet when `up.pre.sql` runs — it says so instead of offering an
`UPDATE` that would fail.

### `@default(dbgenerated())` no longer drops the default it asserts exists (#843)

`ALTER COLUMN … DROP DEFAULT` is no longer emitted when a column switches **to**
`@default(dbgenerated())`, nor when it switches away from it. That marker means "a database-level
default exists, supplied by something cratestack cannot see" — a trigger, `GENERATED … AS
IDENTITY`, hand-authored DDL. Dropping it left a column the schema says has a default with none at
all, so a hand-written `INSERT` omitting it began failing on NOT NULL the moment the migration
landed. A comment recording the transition is emitted instead.

The rule is now symmetric: cratestack sets and drops defaults it can express, and leaves alone the
ones it cannot. That symmetry is load-bearing — `down.sql` is generated by swapping `from`/`to` and
re-running the emitter, so an unconditional drop on the reverse would have destroyed the external
default anyway.

## 0.9.4 (2026-08-30)

### The generated Dart client floors move to `^0.9.3` (#838)

Step 2, and the last one. A generated client emitted `cratestack_cbor: ^0.8.0` — `>=0.8.0 <0.9.0` —
so an app depending on `cratestack_cbor` **directly** at any 0.9.x could not resolve alongside it:

```
So, because <app> depends on cratestack_cbor ^0.9.1, version solving failed.
```

That is the user-facing bug #838 opened for, and this closes it. `cratestack_builder` and
`cratestack_cbor` now emit `^0.9.3`. `cratestack_annotations` moved to `^0.9.3` here as well, and
then to the range `>=0.8.10 <0.10.0` later in this same unreleased window — see the annotations-floor
entry above for why a caret cannot express that one. The net state for this release is two carets and
one range.

It took two releases because the floors could not move until a *published* `cratestack_builder`
accepted `cratestack_annotations` 0.9.x — 0.9.1 and 0.9.2 both declared `^0.8.10`, which excludes it.
0.9.3 published the range `>=0.8.10 <0.10.0`, so pinning the floors at `^0.9.3` now resolves. Verified
by running the gate that blocked it twice: `flutter pub get` on the committed example client with all
three pinned to the published 0.9.3 releases.

Every floor names a release that is live on pub.dev, checked against the registry rather than
assumed — which is the rule `package_floors.rs` exists to enforce, and why this could not simply
follow `just bump`.

## 0.9.3 (2026-08-30)

### `cratestack_builder` accepts `cratestack_annotations` 0.8.x AND 0.9.x (#838)

Step 1 of moving the generated-client Dart floors off `^0.8.10`. The floors do **not** move in this
release, and that is the finding rather than an omission.

`cratestack_builder` declared `cratestack_annotations: ^0.8.10` — `>=0.8.10 <0.9.0` — so once
annotations published at 0.9.x the builder *forbade* it:

```
Because cratestack_builder >=0.8.14 depends on cratestack_annotations ^0.8.10
and <client> depends on cratestack_annotations ^0.9.1,
cratestack_builder >=0.8.14 is forbidden.
```

Raising it to `^0.9.1` breaks the mirror case: `>=0.9.1 <0.10.0` has an **empty** intersection with
the `^0.8.10` floor every already-generated client declares, so a raise breaks all of them. Both
directions were measured against the published packages, not reasoned about.

So the constraint becomes a **range**, `>=0.8.10 <0.10.0`, and the floors wait. They cannot move in
the same release: the `flutter (flutter-riverpod example)` job pins the *published* builder, and
neither 0.9.1 nor 0.9.2 accepts annotations 0.9.x. This publishes one that accepts both; the floors
move next release against it. Same shape as the analyzer 12/13 range in 0.9.2, one layer down.

`package_floors_tests.rs`'s requirement parser now understands a two-sided range and compares its
lower bound. The assertion is unchanged and still bites — verified by raising the builder's
requirement above the emitted floor and confirming the test fails.

Four Dart test harnesses also gain a `pubspec_overrides.yaml` pointing at this repo's own
`dart-packages/`, so they verify working-tree constraints rather than the last release's.
`cratestack_cbor` is deliberately **not** overridden — it still resolves from pub.dev, which keeps
proving the emitted floor names a really-published release.

## 0.9.2 (2026-08-30)

### `cratestack_builder` now supports analyzer 12 AND 13, which unblocks the migration (#828)

The `analyzer <13.0.0` ceiling was stale — `riverpod_generator` moved to `^13.0.0` in 4.0.6 and
4.0.8 requires it, so the ceiling had become the *cause* of the incompatibility it was written to
prevent. It could not be fixed by flipping to `>=13 <14`, and v0.9.0 proved that the hard way.

Two CI gates constrain this package from opposite directions:

* `just verify-dart` resolves `cratestack_builder` from the **working tree**, so the generated-client
  templates must match the in-tree constraint.
* the `flutter (flutter-riverpod example)` job pins the floors from `package_floors.rs` and resolves
  from **pub.dev**, so those same templates must match the *published* builder.

While in-tree and published sat on different majors those were mutually exclusive — no single
release satisfied both, and the floor gate correctly refused a generated client no user could have
resolved.

A range spanning both majors dissolves the deadlock with **no gate disabled and no compatibility
promise narrowed**: `analyzer: '>=12.0.0 <14.0.0'`. This release publishes a builder that satisfies
analyzer 12 and 13 while the templates stay on their analyzer-12 pins, so both gates stay green.
Only then can the templates and `CRATESTACK_BUILDER_FLOOR` move to analyzer 13, against a published
builder that already accepts it — that is the follow-up, not this release.

`sdk:` deliberately stays `^3.5.0`. analyzer 13.0.0 needs `^3.9.0` and 13.1+ needs `^3.11.0`, so on
an older SDK pub simply resolves analyzer 12 from the range. The earlier attempt at this migration
forced `^3.11.0` and narrowed a published package's compatibility promise; this one does not.

One source change makes the range possible: `param.isInitializingFormal` becomes
`param is FieldFormalParameterElement`. Analyzer 13 deprecates the getter, and this package analyzes
with `--fatal-infos`, so the old form was a build failure there. The type test is semantically
identical and valid on both majors — measured, not assumed: `dart analyze --fatal-infos` reports
"No issues found!" and `dart test` passes 12/12 against a coherently-resolved analyzer 12.1.0 graph
(test_core 0.6.18) and against 13.3.0 alike.

### Dependabot no longer proposes TypeScript 7 for the webpack example

`examples/embedded-browser-webpack/web` is held at TypeScript `^6` because TS 7 is the Go-native
compiler and no longer exports the classic API (`ts.sys`, `ts.findConfigFile`, `ts.createProgram` are
undefined at runtime), which `ts-loader@9` is built on — `tsc --noEmit` passes while `webpack` dies.

The ignore needed its own update entry rather than a line in the shared npm one: `ignore` applies to
a whole entry, and the shared entry spans ten directories, so scoping it there would have silently
stopped TypeScript updates for the 28 manifests that are correctly on `^7`.

## 0.9.1 (2026-08-29)

### Release rehearsal was broken on any branch with a slash in its name (#652)

`rehearsal: true` is documented as "safe on any branch", but it could not complete on the branches
this repo actually creates. With no `tag` input the resolver falls back to `GITHUB_REF_NAME` — a
**branch** name — and that value was interpolated straight into the CLI asset filename. On
`claude/release-0.9.1` the slash is a path separator, so `tar` was asked to write
`cratestack-cli-x86_64-unknown-linux-gnu-claude/release-0.9.1.tar.gz` into a directory that does not
exist. All five `build` jobs failed there, *after compiling successfully*.

The consequence was worse than a broken filename: `preflight` needs every `build` job, so a
rehearsal could never reach the pre-flight — the single thing it exists to exercise, and the thing
that had just blocked a release. Found by rehearsing rather than by reading.

`prepare` now emits `asset_slug` alongside `tag`, with `/` replaced by `-`, and only the asset
filename uses it. For a real release tag the two are identical (`v0.9.1`), so nothing about a tagged
run changes; `ref:` checkouts and the GitHub Release `tag_name` keep using `tag` unchanged.

### crates.io now publishes before the other registries, because no probe can prove publish scope (#651)

The pre-flight's stated purpose is that "publish-crates would fail after other channels had already
published". It approximated that with an HTTP probe, because all eleven publish jobs ran in
parallel behind it. Reading crates.io's own `src/auth.rs` shows the approximation cannot be made
complete:

* `AuthCheck::default()` is `allow_token: true, endpoint_scope: None`.
* `endpoint_scope_matches` returns **false** for `(Some(scopes), None)` — a *scoped* token is
  rejected by any endpoint that declares no scope.
* So a scoped token only passes endpoints declaring a matching `PublishNew`/`PublishUpdate`
  scope — and every one of those mutates. **There is no read-only endpoint that proves publish
  authorization.**

The probe is still correct for what it *can* prove. `/api/v1/me` is `only_cookie`, so it rejects at
the `allow_token` check (`"this action can only be performed on the crates.io website"`) *before*
reaching the scope check — which makes it behave identically for legacy and scoped tokens, and
makes that response positive proof of authentication. It stays, with its limits documented.

Authorization is now gated the only faithful way: `publish-crates` runs first and the nine npm and
pub.dev publish jobs depend on it. A crates.io failure of any kind — bad token, wrong scope, a crate
rejected on content — now stops the other registries before they write anything immutable, which is
what the pre-flight was reaching for.

### The crates.io pre-flight probed a website-only endpoint, so it could never pass (#651)

Follow-up to #835, which fixed the missing `User-Agent` on this check. That fix was necessary and
revealed the real defect underneath: **`/api/v1/me` is a website-session endpoint that no API token
can complete**, so the check's `HTTP 200` success condition was unreachable by construction. It had
never passed, which matches the record — every `release-cli` run before v0.9.0 had no pre-flight
job at all, so v0.9.0 was its first execution.

crates.io evaluates authentication first and the endpoint's session requirement second, which makes
the two failures ordered and separable:

```
bad/unknown token -> {"errors":[{"detail":"authentication failed"}]}
VALID token       -> {"errors":[{"detail":"this action can only be performed on the crates.io website"}]}
```

The second message is only ever emitted **after** authentication succeeds, so reaching it is
positive proof the credential is good — which is how the v0.9.0 token was cleared without rotating
it. The check now treats that response as success, `authentication failed` as the only
rotate-worthy outcome, and an empty body as an edge rejection that says nothing about the
credential.

### Released as 0.9.1, not 0.9.0

v0.9.0 was tagged and its GitHub Release cut, but **nothing reached any registry**: the publish
pre-flight (#651) failed on its first ever real run and gated all ten channels before any of them
executed. crates.io, npm and pub.dev all remained on 0.8.15 throughout, so no version was
half-published — which is precisely what that gate exists to prevent.

The pre-flight failure itself was a bug in the check, not a bad credential (see the entry below),
and is fixed. The version number moves to 0.9.1 as a maintainer decision: `v0.9.0` remains as a tag
and a GitHub Release that shipped nothing to any package registry, and should not be mistaken for a
real release.

### The release pre-flight failed a valid crates.io token because it sent no User-Agent (#651)

The publish pre-flight added by #651 ran for the first time on v0.9.0 and blocked the release,
reporting `crates.io rejected CARGO_REGISTRY_TOKEN (HTTP 403) — the token is set but not valid`
and advising a rotation. The token was fine: it had published successfully hours earlier, and it
was never evaluated.

crates.io rejects curl's default `curl/X.Y.Z` User-Agent at the edge, **before** reading the
`Authorization` header, and answers `403` with a **zero-byte body**. The check sent no
`--user-agent`, so it hit that path every time. Reproduced directly:

```
curl -o /dev/null -w '%{http_code}' -H 'Authorization: <anything>' https://crates.io/api/v1/me
  -> 403, body 0 bytes                       # no UA: token never read
curl ... --user-agent 'x' -H 'Authorization: <bad>' ...
  -> 403, {"errors":[{"detail":"authentication failed"}]}
```

crates.io does not use `401` for any of these, so the status code alone cannot separate "blocked
before auth" from "bad credential" — only the body can, which is exactly why the check's own
`head -c 400` diagnostic printed nothing and the failure looked like a dead token.

Fixed by sending a real User-Agent, and by splitting the error message on the body: an empty body
now says explicitly *do not rotate on this signal*, and names the reproduction command; a body
containing `authentication failed` is the only case that advises rotating. The gate's behaviour is
otherwise unchanged — it still refuses to let any channel publish, which is what kept v0.9.0 from
going out half-published across ten registries.

### Dependency and toolchain audit — 2026-08

A full sweep of GitHub Actions, Cargo, container images, npm and pub.dev. Every "latest"
figure was checked against a live registry/API rather than recalled, and each item below was
verified by running the thing it claims to fix.

**Deadline-driven (GitHub Actions).** Six actions still declared `runs.using: node20`, which
GitHub removes from runners on **2026-09-23**; the `ACTIONS_ALLOW_USE_UNSECURE_NODE_VERSION`
opt-out was not set anywhere. `setup-node`→v7, `download-artifact`→v7 (deliberately **not** v8
— that release makes digest mismatches a hard error and stops blanket-unzipping, which deserves
its own change), `upload-artifact`→v7, `pnpm/action-setup`→v6, `action-gh-release`→v3,
`cache`→v6, and `codeql-action/upload-sarif`→v4.37.9 (v3 is formally deprecated). Every action
reference in `.github/` was then resolved back to its own `action.yml`: all node24 or composite,
zero node20. `checkout`→v7 (its only breaking change restricts `pull_request_target`/
`workflow_run`, neither of which this repo uses). `node-version: 20` → `24` at all ten sites —
Node 20 has been EOL since 2026-04-30, and `prepare-release.yml` already carried a comment
documenting a *reproduced* release failure caused by that exact pin.

**Security.** Four HIGH advisories cleared, all inside existing caret ranges: `brace-expansion`,
`nanoid`, `fast-uri`, `js-yaml`. The `brace-expansion` one was the only advisory with real
end-user exposure — `cratestack-vscode` bundles with `bundle: true`, so it was inlined into the
shipped `dist/extension.js`; the fix is verified in the rebuilt bundle, not merely in the source
tree. A yanked `chacha20 0.10.0` reached the published `cratestack-auth` via `cuid2` and is
cleared. `.github/dependabot.yml` added covering github-actions, cargo, and all nine pnpm
lockfile roots — the eight example roots are independent workspaces and had nothing refreshing
them, which is why the backlog accumulated.

**CI was testing against EOL databases.** `testcontainers-modules` hardcodes `postgres:11-alpine`
and `redis:5.0`, and no call site overrode them — so `just test-pg-tc`, which is what CI runs, was
exercising **PostgreSQL 11** (EOL 2023-11-09) while `just test-pg` used PostgreSQL 18. Seven majors
apart, on a framework whose job is generating SQL. All eight sites now pin explicitly (`18-alpine`
/ `7.4`), verified by `SELECT version()` against a live container rather than by a green suite.
A crate bump would not have fixed this: upstream still hardcodes the same defaults.

**Toolchain and dependencies.** Rust 1.95.0 → **1.98.0** (`rust-version` moves in lockstep, as
`ci.yml`'s three-way equality assertion requires — note this raises the *published* MSRV).
`sqlx` 0.8.6 → **0.9.0**: not cosmetic, it is the durable fix for `pgvector` re-resolving onto
sqlx 0.9 and putting two `sqlx_core` majors in one graph, a break that was invisible to a default
`cargo check` because `pgvector` is off by default. Also `tower-http` 0.7, `base64` 0.23, `toml` 1,
`rusqlite` 0.40.2, `minicbor` 2.3 + `minicbor-serde` 0.7.1, `syn` 3, and the
`rand`/`sha2`/`hmac`/`ed25519-dalek` cluster as one atomic change.

Two of those needed proof rather than argument. The **minicbor** bump touches the default wire
format, so 32 representative payloads were hex-dumped through the real codec before and after:
byte-identical, and the harness was itself shown to detect drift. **sha2 0.11** returns a type
with no `LowerHex`, breaking `format!("{:x}", ..)` at five sites that produce *persisted* strings
(migration checksums, Redis keys, schema hashes) — the replacement is gated by a test that fails
if the hex casing changes.

Three bare `"0"` requirements (`axum`, `chumsky`, `chrono`) were tightened to `"0.8"`/`"0.13"`/
`"0.4"`. Under Cargo's 0.x rules every 0.x minor is a semver-major, so `"0"` opted the workspace
into every future breaking release on any `cargo update`. Zero resolution change; two design docs
already reasoned specifically against "axum 0.8.9, this repo's pinned version".

**Container image.** `crates/cratestack-mock-wiremock/docker/Dockerfile` no longer git-clones and
Gradle-builds `wiremock-state-extension` from source. Its comment claimed the shaded artifact "is
never published anywhere" — that has been false since release 0.9.x. The `-standalone` classifier
on Maven Central is the `shadowJar` output (572 relocated Handlebars entries, zero unrelocated),
now fetched with a build-time sha256 check. The JDK stage, the git clone and the Gradle-vs-Java
version risk all go away.

**Node support floor.** `engines.node` moves to `">=24"` across the published packages (Node 18
has been EOL since 2025-04-30, and `vitest@4` cannot run on it, so the old floor was a promise
nothing exercised), and pnpm to 11. pnpm 11 stops reading pnpm settings from `.npmrc`, where this
repo's `link-workspace-packages=true` lived — left unaddressed, the first install silently
re-pointed every workspace importer at the last *published* tarballs instead of the working tree.
`linkWorkspacePackages: true` now lives in `pnpm-workspace.yaml`.

**Convention enforcement.** `just verify-file-length` added, asserting the ~200-line-per-file
ceiling `CLAUDE.md` declares over `crates/*/src`. Nothing enforced it before and it had drifted to
116 files, the largest at 553 lines — the same silent way `[workspace.lints]` drifted before
cratestack#523. A dated allowlist grandfathers the backlog so the ceiling binds for new code
immediately, and a stale entry is a hard failure so the list can only shrink. `crates/cratestack-auth`
is deliberately absent from it: it was the worst offender and was split in the same change, from
6 files (largest 1381 lines, all tests inline) to 65 (largest 193, zero inline test modules), with
its public API proven unchanged.

**Not in this release: the Dart analyzer-13 migration.** It was attempted and reverted, and the
reason is worth recording. `cratestack_builder`'s `analyzer <13.0.0` ceiling is stale —
`riverpod_generator` moved to `^13.0.0` in 4.0.6, so the ceiling now causes the incompatibility it
was written to prevent — but it cannot be fixed in one release. `just verify-dart` resolves
`cratestack_builder` from the working tree, while the floor-pinning step in the `flutter
(flutter-riverpod example)` job resolves the *published* floor, and both are CI gates. With the
in-tree and published builders on different `analyzer` majors those constraints are mutually
exclusive, so it has to be sequenced across two releases. The floor gate refused the attempt
rather than letting a generated client ship that no user could resolve — which is exactly what it
exists to do. Tracked in #828.

Two now-stale `deny.toml` ignores (RUSTSEC-2026-0194/0195) were deleted — their own recorded
revisit condition, "when tauri ships a plist >=1.10", is met, and `cargo-deny` reports both as
not-detected.

### Linux arm64: corrected from "half open" to blocked upstream, both halves (#823)

Every doc that described this gap drew a distinction that does not exist. The claim — inherited from
#563 and repeated in the package README, the library doc, `native_cbor_codec.dart`'s header and its
`UnsupportedError` message, `cratestack-cli`'s `--no-native-cbor` help, and
`docs/tooling/cratestack-cbor-development.md` — was that *Flutter* on arm64 Linux is blocked upstream
but plain `dart test`/`dart run` "needs no Flutter bundling at all" and so remained separately
reachable and separately fixable.

Measured on a clean `dart:stable` container with no Flutter on `PATH`, and it fails identically for a
pub.dev dependency, a `path:` dependency, and the package in place:

```text
Because cratestack_cbor requires the Flutter SDK, version solving failed.
```

`dart-packages/cratestack_cbor/pubspec.yaml` declares `flutter.plugin.platforms`, which obliges
`environment.flutter` — pub validates the one against the other — so the Flutter SDK is required to
**resolve** the package, not merely to bundle it. That reproduces on x86_64, so it was never an
architecture question. With no published Flutter SDK for arm64 Linux (re-verified: 734 entries in
`releases_linux.json`, zero containing `arm` or `aarch`), an arm64 Linux user fails at `pub get`
before `createCborCodec()` runs, and a vendored `blobs/linux-arm64/` would be unreachable.

#823 was filed to add that blob and is closed unimplemented on this evidence. `--no-native-cbor`
remains the answer for that target. Docs only — no behaviour change.

### The generated Dart `pubspec.yaml` no longer claims `cratestack_cbor` is version-locked (#563, #823)

`crates/cratestack-client-dart/templates/pubspec.yaml.j2`'s comment above the `cratestack_cbor`
dependency said the constraint was "version-locked to this generator's own crate version, the same
lockstep convention `just bump` already applies". That stopped being true with #779, which moved
every generated dependency constraint to a constant API floor: `context.rs` emits
`CRATESTACK_CBOR_FLOOR`, and it deliberately does *not* move with `just bump` — which is the whole
point, since deriving it from the release version is what broke `Prepare Release` for 0.8.14 (#754).
The correct account was three lines below in the same file, for the sibling constraints. The comment
now points at `package_floors.rs` instead, and at #823 for the Linux arm64 gap it mentions (#563,
which used to track that gap, closed on 2026-08-29).

Comment-only. The emitted `cratestack_cbor:` constraint is byte-identical.

### `.cstack` files carry the CrateStack mark in the VS Code explorer

`.cstack` files rendered with whatever generic glyph the active icon theme falls back to, so a
schema was visually indistinguishable from any unrecognised file in the tree. The extension now
contributes `icons/cstack-light.svg` and `icons/cstack-dark.svg` through
`contributes.languages[].icon`.

Worth being precise about what this does, because the mechanism is a fallback rather than an
override: VS Code shows a language icon only when the active file icon theme has no icon of its own
for that language or extension, and does not set `"showLanguageModeIcons": false`. Under Seti (the
default) `.cstack` matches nothing, so the mark renders; a theme that already ships a `.cstack` glyph
still wins, and one that opts out still shows nothing. An extension cannot force an icon into a theme
the user chose — the only alternative is shipping an entire icon theme, which would make users
abandon Seti or Material Icon Theme to see one file type.

The artwork is the approved extension mark redrawn as geometry rather than traced, so it stays crisp
at the 16x16 the explorer actually renders, with the palette sampled exact from `icon.png`
(`#F7B270`/`#E88A3A`/`#BF6A26`). The gallery tile's `#1E222E` background is deliberately dropped: a
file icon sits on the explorer's own background, where an opaque plate would render as a dark box on
every theme that isn't that navy. The light variant deepens the palette one step for legibility
against a near-white tree; the hue is unchanged.

Requires VS Code 1.64+ (microsoft/vscode#14662, implemented January 2022). `engines.vscode` is
already `^1.91.0`, so no floor change — but `test/language-icon.test.js` now asserts that floor stays
above 1.64, because below it the contribution is parsed and silently ignored, and lowering the floor
would un-ship the icon for exactly the users a lower floor was meant to reach. The same test guards
that both variants are declared, resolve to real files, and are SVG. All four assertions were proven
by breaking them independently.

Both SVGs were confirmed inside a built `.vsix` by sha256 against the working tree, not inferred from
`.vscodeignore` being a denylist. What no automated check here covers is whether the icon *looks*
right at 16x16 in a real explorer.

### `Bytes` now survives `transport rpc` — two independent defects, one symptom (#820, #806)

A `Bytes` field on an RPC schema did not reach the wire in any shape a server-side `Vec<u8>` could
decode, on **either** codec. Two separate causes had to be fixed for it to work, and each was
invisible while the other was present:

**#820 — the generated client destroyed the value before any codec ran.** `encodeWireFields` had no
`Uint8Array` branch. A typed array is not `Array.isArray`, so it fell into the generic object case and
was rebuilt through `Object.entries` into `{"0":1,"1":2,"2":3}`. `terminalLink` calls that function
unconditionally, so it broke both codecs at once: the native codec emitted a CBOR map where a byte
string belongs, and on the JSON path `encodeBinaryAsJson` never saw a real `Uint8Array`, so its
`Array.from` never fired. Fixed by passing `Uint8Array` through untouched — which is what
`encodeBinaryAsJson`'s own doc comment already said the native codec required.

**#806 — no published codec encoded it correctly either.** `CRATESTACK_CBOR_FLOOR` is raised from
`^0.8.0` to `^0.8.15`, the first published `@cratestack/cbor` whose codec encodes a `Uint8Array` as a
CBOR byte string (major type 2). Verified against the registry rather than a changelog, which is the
standard #754 established.

Both were needed. With only the floor raised, the client still shipped map-encoded bytes; with only
the client fixed, any consumer resolving `^0.8.0` still got the broken codec.

**REST was never affected** and needs no change — `rest-runtime.ts.j2` calls `encodeBinaryAsJson`
directly without `encodeWireFields`, which is why `tests/bytes_round_trip.rs` passed throughout. The
asymmetry is the defect's shape, not an omission.

The new test asserts **wire bytes**, deliberately. The defect is invisible at the type level
(`Uint8Array` typechecks against both) and invisible to a decode-side round trip, because the same
broken walk reads its own output back. Only the encoded bytes distinguish them.

Also in `package_floors_tests.rs`: a floor may now **equal** the workspace version when its release
has already published, listed in `PUBLISHED_EQUAL_FLOORS` with the evidence. The previous strict `<`
was a conservative proxy for "the floor names a shipped release", correct on a bump PR and
over-strict in the window between a release publishing and the next bump — which is exactly the
window #806 landed in. A second test deletes the exemption once it is no longer needed, so it cannot
rot into a blanket hole.

### The iOS round-trip check detects from the log store, not the live subscription (#723)

`cbor-example-verify-ios` decided pass/fail by grepping a live `log stream` subscription, falling back
to the log store only after the full 90-second budget expired. #723 was opened to hold that open until
the capture defect could be observed once rather than theorized. It has now been observed, repeatedly,
and the verdict is recorded on the issue.

**The decisive measurement** — job 97444502262: the live capture delivered **0 Runner-attributed lines
/ 95 bytes** while the log store held the marker. The healthy baseline is ~1050 lines / 270,521 bytes.
Not a slow subscription; nothing at all. The round trip itself was fine.

The poll loop now queries the log store (every 2s, bounding the simctl round trips) and the live stream
is demoted to diagnostics. Consequences:

- A run with a dead subscription passes in **~2s instead of ~103s**. The old shape recovered the same
  marker, but only after burning the whole budget — which is why job 97444502262 reported the marker
  "103s after launch, -13s of margin". That was the recovery timestamp, not the app's.
- Capture health is now reported on **every** run rather than gathered by a bespoke watch workflow. An
  unreported signal that no longer causes failures is indistinguishable from one that was fixed.
- The live stream is still subscribed, captured, counted and dumped on failure. It is a far richer
  failure dump than the marker-filtered store query, and it is the measurement that keeps a future
  regression in the subscription visible.

Positive evidence from the stream is still accepted. "Detect from the store" means detection must not
*depend* on the live stream, not that a marker it demonstrably captured should be thrown away — so the
inverse anomaly (store empty, stream has it) passes and is reported rather than failing on a
technicality about which channel won.

### Releases can be rehearsed without consuming a version number (#652)

`release-cli.yml` gained a `rehearsal` input. Trigger it from the Actions tab, on any branch, with the
tag input left empty: every artifact is built, every content gate runs, and every irreversible write
is skipped. No registry is touched and no version number is spent.

Eleven PRs (#629, #631–#638, #640, #641) fixed release-pipeline defects between v0.8.0 and v0.8.3.
Not one was found by CI. Every one was found by cutting a real release and watching it fail — or
watching it *succeed while shipping nothing*. The reason is structural: this workflow only ran on a
tag push, so its first execution against any change to it **was** a production release.

**It is a flag on the real pipeline, never a second copy.** That is the ticket's first Risk, and a
diverging rehearsal stops representing reality within one release. Concretely: the seven npm
publishes all route through the one wrapper they already shared, `npm-publish.sh`, which switches to
`npm publish --dry-run` on `NPM_PUBLISH_REHEARSAL=1`; crates.io uses `just release-publish dry`, the
same recipe in its existing dry mode; the pub.dev jobs run every vendor step, every cross-host
artifact download and the archive-contents gate, and stop before `dart pub publish`.

**The rehearsal cannot publish, and that is now checked rather than asserted.** The ticket asks for
it "verified by inspection of every publish step's guard, not by trusting a flag", so the inspection
is a script — `.ci/release-rehearsal-guard-check.py` — wired into CI as its own job. It fails if any
irreversible write loses its `github.event_name == 'push'` guard, if a step delegating to the
rehearsal-aware wrapper stops wiring the signal through, and if its own pattern ever matches nothing
(a check that silently stops checking is the failure mode it exists to prevent).

**What a rehearsal does NOT cover, reported rather than implied.** pub.dev's OIDC trust is configured
per-tag-pattern, so no non-tag run can mint a token it would accept (#641). The pre-flight reports
that channel as NOT COVERED and the manifest repeats it. A green rehearsal is never rendered as LIVE
either — a successful publish job in rehearsal mode reads "rehearsed — gates passed, nothing
published", because rendering it as LIVE would recreate the false-green both #651 and #652 exist to
kill, one level up.

The existing `workflow_dispatch` path that rebuilds binaries for an existing tag is unchanged; the
tag input is now optional only so a rehearsal can run without one.

### Releases gate every publish behind one pre-flight, and end with a channel manifest (#651)

Maintainer decision on #651 (2026-08-29): options **(b)** and **(c)** combined, recorded in a policy
comment at the head of `release-cli.yml` so the next person does not re-derive it.

Previously the publish jobs fanned out in parallel from `prepare`, each individually correct and
collectively unsafe: during v0.8.1–v0.8.3 the pub.dev leg failed three times — a hang, then a false
green, then an OIDC error — while crates.io and every npm package had *already* published
irreversibly. Three version numbers were spent recovering from a failure in the least-established
channel.

**(b) The pre-flight.** A new `preflight` job waits on every cross-host `build-*` job and validates
each channel's credentials; all ten publish jobs now carry it in their `needs`. A missing artifact or
a bad credential in *any* channel therefore blocks *every* publish, rather than being discovered
after eight of them are live.

The crates.io check asks crates.io — `GET /api/v1/me` — rather than testing the secret for
non-emptiness. That distinction is the point: an expired token is present and non-empty, and a `-z`
check waves it through into a release that has already spent every other channel.

**(c) The manifest.** A `release-manifest` job runs with `if: always()` and reports every channel as
LIVE (irreversible) / FAILED / not attempted / cancelled at the release version, with a recovery note
saying plainly that a mixed outcome needs a new version number rather than a re-run. `skipped` is
reported as "not attempted" and never folded in with a failure.

**pub.dev is reported as NOT COVERED, never as passed**, on any trigger other than a tag push. Its
OIDC trust is configured per-tag-pattern, so a `workflow_dispatch` run cannot mint a token pub.dev
would accept (#641). A pre-flight that quietly green-lit an unverifiable credential would recreate
the exact false-green this came from.

Nothing existing was weakened: the pub.dev archive-contents gate and the post-publish "did pub.dev
actually receive this version" poll are untouched. And what the pre-flight *cannot* cover is stated
in the workflow rather than implied — `publish-pubdev-cbor` vendors its Linux/web/Android artifacts
inside the publish job, so those specific artifacts are not behind the barrier.

### `cbor-example-verify-windows` polls for the marker instead of waiting a fixed 20s (#803)

The Windows CBOR round-trip verification ran the built `.exe` under `timeout 20 ... || true` and
grepped its captured stdout exactly once, after the full 20 seconds had unconditionally elapsed. Two
independent defects, byte-for-byte the pair #753 documented on Linux:

- A cold start slower than 20s failed the job even though the app would have printed moments later.
- `|| true` discarded the exit status, so a crash, a non-zero exit and a slow start all reached the
  same grep and produced the same "did not print the expected round-trip marker" message — true in
  every case, diagnostic in none.

It now polls to a 45s deadline and stops the instant the marker appears, so a healthy run finishes
*faster* than the old fixed wait rather than slower. A timeout is reported as a timeout; an early
exit names its status; a marker followed by a non-zero exit is a pass, decided explicitly and
documented inline (the same answer #800 gave for Linux, plus a Windows-specific reason — the poll
loop's own `kill` races the app's normal exit, so a non-zero status in that branch may be nothing but
our own signal).

This was the last platform in the family: iOS was fixed in #720/#722, Linux in #753/#800, and macOS
and Android already polled. `expected_hex` is untouched and still shared across all five.

Where the Linux fix could not simply be transplanted, that is said rather than assumed. On Linux
`timeout` is load-bearing for signal delivery because it wraps `xvfb-run`; Windows launches the
`.exe` directly, so `timeout` is only the outer deadline there. Whether `kill` on the MSYS `timeout`
pid reaches a native Win32 grandchild is unverified from a Linux dev machine — and if it does not,
the recipe still reports the correct verdict and merely waits out the deadline on an
already-successful run, which is no worse than the fixed wait it replaces.

### BREAKING (`--template-dir` only): TypeScript templates render under `UndefinedBehavior::Strict` (#774)

The TypeScript generator's minijinja environment no longer treats an undefined name as falsy. A
template that branches on — or interpolates — a field the render context does not provide now fails
generation with `failed to render template '<name>'` instead of quietly taking the else-branch.

**Why.** minijinja's default is `Lenient`, and two shipped defects came from it within one week:
`native_cbor` (#765) and `models_import_path` (#764), each a field present on `TemplateContext` and
absent from `SwrSchemaContext` while both render the same template. In both cases the generator
emitted TypeScript that compiled, looked right, and was wrong — one spoke `application/json` where
the rest of the same package spoke `application/cbor`. A build failure would have been strictly
better than either.

**Who this affects.** Only `--template-dir` users. Every template this project ships already renders
clean under Strict — the full `cratestack-client-typescript` suite and `just regen-examples --check`
both pass unchanged. If you override a template and it references a name the contexts do not define,
generation now stops and names the template. Delete the reference, or guard it with
`{% if name is defined %}`.

`SemiStrict` was not chosen, and not on the ticket's say-so — measured. Under `SemiStrict` an
undefined `{{ interpolation }}` does fail, but an undefined `{% if %}` condition is still silently
false, which is exactly the case that produced #765 and #764. Only full `Strict` closes it.

Not extended to the Dart generator: its two pipelines share zero template files, so the
one-template-two-contexts class this fixes cannot arise there.

### Read policies gained `in` / `not in` against a set of literals (#666)

`@@allow`/`@@deny` read-policy comparisons now accept set membership:

```
model Asset {
  id Int @id
  purpose AssetPurpose

  @@allow("read", purpose in [product_image, product_thumbnail])
  @@deny("read", purpose not in [product_image, product_thumbnail, product_video])
}
```

This is the second half of #666. The first half — comparing a required enum field against a single
variant — shipped earlier; `in` was scoped out then because it needed a genuinely new multi-value
predicate shape rather than another literal arm, and this closes it.

`in` is not enum-only. It reuses the same literal parser as `==`, so it accepts every type that arm
already accepted: required `Boolean`, `Int`, `String`, and enum fields. Optional and list fields stay
rejected, for the same reason as before — `column IN (...)` and `column NOT IN (...)` both evaluate to
NULL when the column is NULL, so a nullable column would silently fall out of *both* branches.

**It is not a desugaring.** `purpose == a || purpose == b` still works and still lowers to an `Or`
tree of single comparisons; `purpose in [a, b]` lowers to one flat `ReadPredicate::FieldInLiterals`
and renders as a single `purpose IN ($1, $2)`, one bind slot per element.

Rejected at compile time rather than accepted quietly:

- `field in []` — an empty set is a constant `FALSE` wearing a policy's clothes, and SQL has no valid
  `IN ()` form to render it to.
- A trailing or doubled comma, naming the position.
- An unknown enum variant *anywhere* in the list, naming the offending variant — a typo among
  otherwise-valid variants silently narrows a policy, which is the failure this whole issue is about.
- A bracketed term with no `in` keyword (`join [...]`). Without this guard the trailing `in` is
  stripped off the *field name*, and if the shortened name is also a real column the malformed term
  compiles into a working policy that gates on the wrong data.

Commas inside a quoted string literal do not split the list, so `status in ["a,b", "c"]` is two
elements.

### The `ovsx` publish CLI is pinned instead of fetched at publish time (#811)

`packages/cratestack-vscode`'s `publish:open-vsx` script and the `publish (Open VSX)` job in
`release-vscode.yml` both invoke the Open VSX CLI as `npx ovsx`, but `ovsx` was declared in neither
`devDependencies` nor `pnpm-lock.yaml`. `npx` resolves a locally installed binary when one exists and
otherwise downloads the package from the registry at run time — so that step executed whatever npm
served that moment, unpinned and unreviewed, in the one job that holds `OVSX_PAT`. `@vscode/vsce`
sitting beside it was pinned and resolved locally, so the two publish paths were asymmetric for no
reason anyone had chosen.

Nothing was failing, and that is the point: the job would have gone green either way. Open VSX
publishing is dormant today (#811 covers turning it on), so the fix lands *before* the first real
publish rather than after — an Open VSX publish cannot be cleanly deleted and retried.

`ovsx` is now a pinned `devDependency` and present in the lockfile, so `pnpm install
--frozen-lockfile` is what puts it on disk. Verified by the resolution flipping: on `main`,
`npx --offline ovsx --version` fails with `ENOTCACHED` and a request to `registry.npmjs.org`, proving
the network fetch; with the fix it prints `1.1.1` from `node_modules/.bin`.

`test/publish-tooling.test.js` guards the general rule rather than the one package that broke it —
every tool a script reaches for via `npx` must be a declared dependency — plus a second assertion that
the scan still matches the publish scripts, so the guard cannot pass vacuously if a script is reworded
or `npx` is swapped for `pnpm exec`. Both were proven by breaking them independently: undeclaring
`ovsx` fails the first and not the second, and rewriting `npx ovsx` to `pnpm exec ovsx` fails the
second and not the first.

The Open VSX setup doc now runs its one-time `create-namespace` step from the package directory, so
that command uses the pinned CLI too.

## 0.8.15 (2026-08-28)

### A misspelled field attribute is now a parse error, not a silent no-op (#679)

`.cstack` attributes parse generically and an unrecognised one is simply inert, so a typo'd
`@raedonly` reported `schema OK` while quietly leaving the field ordinary and writable. The author
got positive confirmation that a protection was in place when it was not — failing in the unsafe
direction. (`@allow`/`@deny` at field position were already rejected; this is the typo half #679
also reports.)

**Maintainer decision: option (b), near-miss detection, not a closed attribute set.** An unknown
attribute is rejected only when it is a near-miss of a name the language knows. `@raedonly` now fails
and names `@readonly`; `@totallyBogusAttribute` stays inert exactly as before. Option (a) — reject
anything not on an allowlist — matches the ticket's first criterion literally but commits the
language to a closed set with real blast radius: the supported set has to be reconstructed from
scattered comparisons with no in-repo spec, it must be correct for all five field-bearing
declarations, and a too-narrow list breaks users' schemas on upgrade. That is a worse failure than
the no-op it replaces.

Distance is optimal string alignment — Levenshtein plus transposition as one edit. That is
load-bearing, not a refinement: `raedonly` -> `readonly` is a transposition, costing 2 under plain
Levenshtein, so without it the canonical case would need a looser threshold and far more noise.
Names under three characters never produce a suggestion, since at that length almost anything is one
edit from something.

The reference set deliberately lists every attribute the language knows at *any* position, not just
field-valid ones — under option (b) an extra name only reduces detections and can never cause a
false rejection, while a missing one is the only real hazard. It includes the names
`removed_attributes` rejects outright, so an exact `@allow` still gets that module's specific
guidance rather than a generic suggestion.

Verified against every committed schema, not just new fixtures: all 195 `.cstack` files in the repo
were parsed before and after, and the result is byte-identical (189 parse, 6 are negative fixtures).
The rejection test was observed failing with the check disabled, and both "must still parse" controls
stay green in that state — so "reject everything" cannot satisfy the suite. All five field-bearing
declarations (`model`, `view`, `mixin`, `type`, `auth`) are covered, because a missed call site fails
silently, which is the exact bug.

### `--tanstack` rejects a procedure hook that collides with a model hook (#802)

`--tanstack` emits per-model hooks (`use<Model>ListQuery`, `useCreate<Model>Mutation`, …) and
procedure hooks (`use<Procedure>Query`/`Mutation`) into the **same** `src/react-query.ts`, and
nothing checked whether the two families derived the same identifier. A procedure named `create_post`
alongside a `model Post` produced two `export function useCreatePostMutation` declarations in one
file — a package that cannot compile, discovered at the consumer's build.

#777 fixed this class for `--swr` and explicitly scoped `--tanstack` out as "structurally identical
but not currently triggered". This is that half. Generation now fails up front, naming the procedure,
the model, the operation, and the shared identifier.

The check is gated on the flag, per decision spike #317: a schema never generated with `--tanstack`
must not be constrained by `--tanstack`'s naming scheme. A test asserts the default and `--swr`
layouts still accept the same fixtures, so "reject everything" cannot satisfy the suite. Both
transports are covered — `rest-react-query.ts.j2` and `rpc-react-query.ts.j2` are separate templates
emitting the same two families, so a REST-only fix would have left the hazard live on RPC.

The three rejection tests were observed failing against the pre-fix generator, not merely passing
after.

**Correction to the ticket:** #802 predicted `tsc` would report TS2300. It does not. Generating the
collision fixture with the check disabled and running real `tsc` reports **TS2393** (duplicate
function implementation) and **TS2323** (cannot redeclare exported variable). The error message names
the codes it actually produces, so a user grepping their build output finds it.

### `cbor-example-verify`'s Linux marker capture polls for readiness instead of sleeping a fixed 15s window (#753)

The Linux half of `cbor-example-verify` ran the built example under `xvfb-run` with `timeout 15
... || true`, checking for the round-trip marker exactly once, after a fixed 15s had already
elapsed — so a cold GTK/EGL start slower than that (observed in CI: a DRI3 device-lookup failure
forcing a software EGL fallback) failed the job even though the app would have printed moments
later. `|| true` also discarded the binary's exit status, so a crash, a non-zero exit, and a slow
start all produced the identical "did not print the expected round-trip marker" message.

This is the Linux analogue of the iOS fix in #720/#722: the recipe now backgrounds the run under
`timeout` and polls the captured log for the marker up to a 45s deadline, ending the moment it
appears rather than always paying the full window. The binary's real exit status is captured via
`wait` and reported distinctly — a timeout reads `timeout`'s own well-known status 124 and is
reported *as* a timeout, while a process that exited on its own without printing the marker names
its exit status instead of only saying "missing marker". Verified locally that `timeout`, not a
plain `kill` on `xvfb-run`'s own pid, is required to reach the whole process tree `xvfb-run` starts
without `exec`ing away, so early-exit kills reliably clean up the wrapped Flutter binary rather than
orphaning it.

Decided explicitly, per the ticket's open question: marker-printed-then-non-zero-exit is treated as
a **pass** — under `xvfb-run` the app can exit untidily on teardown (AT-SPI/DBus noise), and the
round trip this recipe exists to prove has already completed by the time the marker is captured.

Windows and Android verify recipes are out of scope for this ticket and unchanged, even though the
Windows recipe has the same fixed-timeout-plus-`|| true` shape.

### The changelog tooling stops arming its own next false alarm, and starts checking where entries land (#739, #740)

Two related fixes to `.ci/`'s changelog tooling, sharing the test harness in `changelog-seed-tests.sh`.

`changelog-seed.sh`'s no-op auto-fill scope (`CHANGELOG_NOOP_SCOPES`) included a package's own
`CHANGELOG.md` in the range it counted commits over, so a docs-only edit to that file — including the
hand-written fix for the *previous* occurrence of this exact defect — counted as a "functional change"
to the package and armed the placeholder seed on the next bump (`#728` → hand-fixed by `#731` → caused
`#736` → hand-fixed by `3de442b8` → 0.8.14 armed). The scope now excludes the changelog file itself via
a `:(exclude)` pathspec derived from the declared map key, so it cannot go stale as packages are added.
Verified against this repo's own `v0.8.9..v0.8.10` and `v0.8.12..v0.8.13` ranges: a changelog-only
commit is now correctly excluded, and a real source change in the same range is still counted (#740).

`changelog-check.sh` only ever grepped for the unedited-seed TODO marker; it never examined WHERE an
entry landed, so an entry misfiled under an already-released `## X.Y.Z (date)` section instead of
`## Unreleased` passed clean (`#672`, `#680`, `#686`, and most recently `#737`, four releases behind
where its feature actually shipped). The check now diffs a PR's changes against its base ref and flags
any newly-added `### ` entry whose nearest preceding `## ` heading is a dated section that already
existed before the diff — naming the file, the line, and the offending section. Scoped to lines the PR
itself adds (historical misfilings already on `main` do not retroactively fail future PRs), and a
release bump's legitimate promotion of `## Unreleased` into a freshly-created dated section is not a
violation, whether or not that promotion also adds entries under the same, newly-created heading (#739).
### `cratestack-vscode` ships an extension icon (#782)

The extension declared no `icon`, so the Marketplace, Open VSX, and the in-editor Extensions sidebar
after a manual `.vsix` install all rendered the generic grey placeholder. For a pre-1.0 framework
asking people to trust its codegen, an unbranded listing reads as abandoned or unofficial — and it is
cheap to fix now, awkward once a listing is live and indexed.

`packages/cratestack-vscode/icon.png` is a 256x256 PNG (Marketplace rejects SVG and enforces a
128x128 floor; 256 is the safer HiDPI source), paired with a `galleryBanner`. There was no CrateStack
mark to derive from, so the artwork was approved by the maintainer rather than defaulted by the
implementation — the ticket called that out specifically, to avoid a placeholder becoming permanent
by being first. The mark is a stack of three isometric crates.

Verified inside the built archive rather than in the source tree, since `.vscodeignore` is a denylist
and a future entry could exclude a file that exists on disk: `unzip -l ./*.vsix` lists
`extension/icon.png`, and its sha256 matches the committed file. The field is platform-independent,
so all five `vsce_target` builds carry it.

`test/icon.test.js` guards the manifest half offline — the field exists, resolves to a real file, and
that file is a square PNG of at least 128x128 (dimensions read from the PNG IHDR chunk, no image
dependency). Proven by breaking it both ways the ticket names: removing the `icon` field fails three
assertions, and renaming the file on disk while leaving the field in place fails two. Neither break
disturbs the build, the lint, or `vsce package` — which is exactly why the test exists.

### Every generated dependency constraint is an API floor, not the workspace version (#779)

#754 established the rule — *a generated dependency constraint states an API compatibility
requirement; it is never derived from `CARGO_PKG_VERSION`, at any precision* — and applied it to two
of the six sites that had the defect. The remaining four are fixed now: `cratestack_cbor` in both the
default and riverpod Dart pubspecs, and `@cratestack/refine` and `@cratestack/cbor` in the generated
`package.json`.

Each one independently reopened the release-cycle window #754 closed. `just bump` moves the workspace
version *before* the tag that publishes the packages, so anything derived from it names a version the
registry cannot serve for the whole window. The `@cratestack/cbor` site is the subtle one: it already
used a `^{major}.{minor}.0` floor rather than an exact pin, which survives a patch bump — but a minor
floor is still derived from the current version, so it would move to `^0.9.0` at the 0.9.0 bump and
name an unpublished package until that release landed. Narrowed from "every bump" to "every minor
bump", not closed. All four are now constants, so generator output is no longer a function of the
release version at all.

The payoff beyond correctness: **`just regen-examples` no longer passes `--no-native-cbor`**, and
`examples/flutter-riverpod/client` demonstrates the default native codec instead of the fallback.
That flag was hardcoded specifically to dodge this defect (#707) — a committed example pinning the
workspace version drifts on every bump and cannot resolve during the release window — and the
justfile's own comment called the trade "real and accepted" only because the pin format forced it.
With a constant, neither failure is reachable.

The floors were chosen against the registry, not the changelog, because #754's receipt is that a
hand-written floor read `^0.8.8` — a version pub.dev never published. Every candidate was checked by
unpacking the published archives and grepping the shipped `lib/`/`dist/*.d.ts` for the exact
identifiers the templates reference.

Two guards, both demonstrated failing rather than merely passing:

- The tests that assert the emitted constraint used to *recompute* the expected value from
  `CARGO_PKG_VERSION`, so they agreed with the generator by construction and stayed green while the
  emitted range walked off the registry. They now assert a literal, which disagrees the moment the
  generator starts moving with `just bump` again — on the bump PR, which is where the damage lands.
- A new `just verify-typescript-floors` (called by CI, so the recipe *is* the check) generates a
  client and typechecks it against the **exact** floor versions. A plain `npm install` resolves the
  caret to the newest match and proves only the ceiling; pinning is what tests the floor. Confirmed
  by deliberately lowering `@cratestack/refine` to `0.7.14`, which predates the `ResourceMap` type
  the generated `refine.ts` imports: `tsc` exits 2 with `TS2307`. The Flutter job's existing
  resolve-at-the-floor step gained `cratestack_cbor` on the same terms.

**One known gap, stated rather than absorbed.** No *published* `@cratestack/cbor` encodes a
`Uint8Array` as a CBOR byte string — as of `0.8.14` a `Bytes` field still reaches the wire as a CBOR
map that no server-side `Vec<u8>` can decode. #783/#787 fixed that, but the fix has not shipped
(`0.8.14` published the day before #787 merged). The honest floor for a `Bytes`-carrying schema is
therefore the first release containing #787, and the constant must be raised once it publishes. It is
deliberately not raised pre-emptively: naming an unpublished version is the exact defect this ticket
removes, and it would break every `npm install` today. The gap is unchanged by this PR — the
`^{major}.{minor}.0` being replaced already emitted `^0.8.0`.

### The generated Dart client caches its CBOR codec for successes only (#798)

Both generated Dart runtimes resolved `cratestack_cbor`'s `createCborCodec()` through a plain
`_cratestackCborCodecFuture ??= createCborCodec()`. That never re-evaluates once the field holds a
settled *rejected* future, so a single transient failure — a wasm asset that 404s on web, a vendored
library that was not there yet — bricked every later request in the isolate, replaying the same
error instead of retrying. Nothing about the failure was permanent; only the cache made it so.

Both now clear the cached future on failure and rethrow with the original stack trace, so the next
request gets a fresh attempt while a *successful* resolution stays cached exactly as before. This
brings the Dart runtimes in line with `@cratestack/cbor-web`'s `ensureInitialized()`, the generated
TypeScript RPC runtime's `resolveCodec()`, and `cratestack_cbor`'s own `createCborCodec()` (#794),
which had all already been fixed for this.

REST and RPC changed together, as the transport-parity rule requires — the cached accessor is
generated twice, once in `rest-runtime.dart.j2` and once in `rpc_runtime/types.dart.j2`, so fixing
one would have proven nothing about the other.

The new test is behavioral, not a source-text match: it generates a real package per transport,
points it at a stub `cratestack_cbor` whose factory fails on demand, and runs it under `flutter
test`. Asserting the fixed *expression* appears in the rendered template would repeat the mistake
the TypeScript suite already made once — a string match on the buggy line kept passing with the bug
fully present.

### `cratestack_cbor`'s `createCborCodec()` no longer throws on a second call (#794)

An app that uses CBOR directly and also has a generated `transport rpc` Dart client ends up with
two independent initialisers: its own `createCborCodec()` call, and the one the generated client's
RPC codec makes from inside its own runtime, against `package:cratestack_cbor` directly. The second
threw `Bad state: Should not initialize flutter_rust_bridge twice`. Neither call site is wrong,
neither is reachable from the other, and the generated client cannot be told to reuse an existing
codec. It surfaced only against a live service — everything compiled and every offline suite passed.

`createCborCodec()` is now idempotent by two independent mechanisms, because the `bool` flag it
replaced provided neither. The returned `Future` is memoized, so concurrent callers share one
initialization rather than both seeing "not initialized" and both calling `init`. And the `init`
itself is guarded on flutter_rust_bridge's own state rather than on a flag private to the library,
which covers what memoization structurally cannot: a consumer that already bootstrapped the bridge
through its own path. Only a *successful* initialization is memoized — the same rule, for the same
reason, as the generated TypeScript RPC runtime's `resolveCodec()`.

A new `isCborRuntimeInitialized` is exported next to `createCborCodec` on every platform, so a
consumer with its own bootstrap can ask instead of guess.

Separately, and the reason such bootstraps get written at all: under `flutter test` the package
could not resolve its vendored library, because `flutter_tester` does not implement
`Isolate.resolvePackageUriSync`. That did not fail softly — it threw `Unsupported operation`, and
the only workaround was `CRATESTACK_CBOR_NATIVE_LIB`, an env var a Dart process cannot set for
itself. Resolution now falls back to reading `.dart_tool/package_config.json` directly, walking up
from the working directory so nested directories and pub workspaces resolve too. The two problems
compounded: the workaround for the resolution gap is what created the double-init. The package's
own suite now runs under `flutter test` as well as `dart test` in CI, with the env var explicitly
unset, so neither half can regress unnoticed.

### The parser rejects a schema name that collides with the generated client's own methods (#784 follow-up)

Found while checking a claim made when #784 was closed, which turned out to be wrong. That comment
said the generated Rust client had an equivalent, unfixed collision between a model accessor and a
procedure method — `model Order` alongside `procedure orders`. It does not: accessors live on
`Client` and procedure methods on `ProceduresClient`, so the two never share a namespace, confirmed
by `cargo check` rather than by re-reading the templates. The claim is retracted on the issue.

Checking it did turn up two real collisions, on the same surface and of the same class #784 closed —
a schema-derived method landing on one the client defines for itself:

- `model Procedure` derives the accessor `pluralize(to_snake_case("Procedure"))` = `procedures()`,
  which `Client` already defines.
- `procedure new` derives `to_snake_case("new")` = `new()`, which `ProceduresClient` already
  defines.

Both compiled to `error[E0592]: duplicate definitions with name ...`, naming neither the model nor
the procedure that caused it. `cratestack-parser`'s `validate::client_method_collisions` now rejects
both up front, naming the declaration, the derived method, the built-in it hits, the rustc error it
would have produced, and the remedy.

The check covers `new`/`runtime`/`procedures`/`rpc`/`batch` — the union across both transports —
even though `pluralize` only appends, so `procedures` is the only one a model accessor can actually
reach today. Checking the whole list means a built-in added to `Client` later is guarded without
anyone re-deriving that argument.

Deliberately not rejected, with tests pinning each: a model accessor matching a *procedure* method
name (different types, compiles); an all-caps `model PROCEDURE`, which `to_snake_case` normalizes to
`p_r_o_c_e_d_u_r_e` and so does not collide; and `procedure runtime`/`procedures`/`batch`/`rpc`,
since those built-ins are on `Client`, not `ProceduresClient`. Model-vs-model accessor collisions
were already rejected by `route_collisions` — an accessor name *is* the REST route segment.

This affects both roles: the client module is emitted by `include_server_schema!` (for the server's
own peer-calling client) as well as by `include_client_schema!`.

### `@cratestack/refine` converts every method's errors the same way, and stops destroying them (#786)

The data provider handled a thrown error two different ways depending on which method threw.
`getList` and `getMany` had no `catch` at all and rethrew the original untouched; `getOne`,
`create`, `update` and `deleteOne` each ran it through `toRefineError`, which returned a **plain
object literal** for anything that was not a `CratestackHttpError` — discarding the value's class,
`name`, `cause` and every own property, leaving only `message`.

A consumer throwing a typed error from a custom `fetch` transport (a `DeviceNotEnrolledError`
raised before the request ever leaves the browser) and classifying it with `instanceof` therefore
got **correct behaviour on list screens and silently wrong behaviour on every detail/create/edit
screen** — a bug that shipped, because the retry classifier was validated against the one list-only
resource, which is the single path where `instanceof` held. The workaround it forced was
string-matching exported message constants, the only field that survived flattening.

Both halves are fixed:

1. **All seven methods** — the six named in the report plus `custom`, which had the same gap —
   now route thrown values through `toRefineError`. Leaving `custom` out would have recreated the
   defect one method over.
2. **`toRefineError` annotates the thrown value in place and returns it**, rather than building a
   bare object literal. `message` and `statusCode` (the two fields refine renders) are set on the
   original object, so `instanceof` keeps working, `name`/`cause`/own properties survive, and a
   `CratestackHttpError`'s `status`/`payload`/`response` stay readable on the same value. Mutating
   rather than cloning is deliberate: an `Object.create`-based copy preserves the prototype but
   silently drops private class fields, which is the state a typed error's own methods read.

When the thrown value cannot be annotated — a thrown primitive, a frozen or sealed object, a class
exposing `message` as a getter with no setter — the result is `{ message, statusCode, cause }` with
the original under `cause`, the report's stated minimum.

Unchanged: the `412 Precondition Failed` conflict message and the promotion of a
`CratestackHttpError` envelope's `payload.message`. `message` remains the one field conversion
rewrites, so it remains the wrong field to classify on; the README's new "Errors" section says so.

Behavioural note for existing consumers: `getList`/`getMany` errors now carry `statusCode` (they
previously reached refine with none), and a 412 surfaced from a list call now carries the conflict
message rather than the raw one.
### **Breaking:** generated TypeScript clients type `Bytes` as `Uint8Array` (#783 follow-up)

A schema `Bytes` field is now a real `Uint8Array` on **both** sides of a generated TypeScript
client, not a `number[]`. This is what the Dart client has always done (`Bytes` → `Uint8List`,
converted at the wire boundary in `wire_encode.rs`/`wire_decode.rs`), so the two clients now agree.

**What breaks.** Reading a `Bytes` field as `number[]` no longer compiles:

```ts
const digest: number[] = blob.digest;        // was fine, now a type error
const digest: Uint8Array = blob.digest;      // the replacement
Array.from(blob.digest);                     // if you genuinely want a number[]
```

Writing one gets easier, which was the point — `client.seal({ payload: bytes })` instead of
`client.seal({ payload: Array.from(bytes) })`. Node `Buffer` works too (it is a `Uint8Array`
subclass).

**The wire is unchanged.** A `Bytes` field still travels as an array of integers in both
directions, so this is a client-side type change only — no server, Dart, or Rust client is
affected, and a mixed-version fleet is fine. The conversion happens in the generated runtime:
`encodeBinaryAsJson` on the way out, and the `bytesKeys`/`bytesListKeys` arms of the shape walk on
the way back.

Two details worth knowing:

- **Why not `Uint8Array | number[]` on inputs only.** A union has to be narrowed by every *reader*,
  and it cannot be applied consistently anyway: a `type` block is a single generated interface that
  can sit in an argument position, a return position, or both (`procedure seal(env: Envelope):
  Envelope`), so there is no input-only place to widen. Model interfaces and `Create`/`Update`
  inputs *are* cleanly split, but `type` blocks are not — one type in both directions has no such
  ambiguity.
- **Why the runtime converts rather than the codec.** `JSON.stringify` turns a `Uint8Array` into an
  index-keyed object (`{"0":1,"1":2}`) that no server-side `Vec<u8>` can decode — the same defect
  #783 fixed for CBOR, in a different disguise. `encodeBinaryAsJson` runs on the JSON paths only
  (`jsonRpcCodec` and the REST request body); the native `@cratestack/cbor` codec keeps receiving
  the real `Uint8Array` so it can emit a compact byte string. It is a pre-walk rather than a
  `JSON.stringify` replacer because Node's `Buffer` defines its own `toJSON`, which
  `JSON.stringify` applies *before* any replacer, yielding `{"type":"Buffer","data":[...]}`.

**Renamed generated exports.** The decode-side registry now carries `Bytes` as well as `Decimal`,
so its names no longer say "decimal": `decimalShapes` → `wireShapes`, `DecimalShape` → `WireShape`,
`reviveDecimalFields` → `reviveWireFields`, `revivePagedDecimalFields` → `revivePagedWireFields`,
`reviveDecimalScalar` → `reviveWireScalar` (now taking a second `kind` argument),
`encodeDecimalFields` → `encodeWireFields`. These are generated-client internals; application code
rarely imports them, but a client with a customised template will need the rename.

`Bytes` keys are recorded per arity (`bytesKeys` vs `bytesListKeys`) because the wire form is not
self-identifying at every value: a populated `Bytes` is `number[]` and a populated `Bytes[]` is
`number[][]`, but `[]` is both. The schema knows which; the runtime cannot.

### `generate-dart` stops emitting dead imports for a schema with no models (#785)

`cratestack generate-dart` on a schema with zero `model` blocks emitted `import 'queries.dart';`
into `lib/src/apis.dart` and `import 'models.dart';` into `lib/src/queries.dart` unconditionally,
with nothing on either side to reference them. `flutter analyze` reports each as `unused_import` —
a warning, and `--fatal-warnings` (Dart's own default, and what `just verify-dart` runs) makes a
warning a failed build. The reporting consumer had to add a `knownAnalyzeFailures` allowlist entry
to work around it, which silently downgrades a future real regression to a warning.

Both are now gated on the loop that actually consumes them: `apis.dart`'s `queries.dart` import on
`model_apis`, and `queries.dart`'s `models.dart` import on `selection_models`. Same one-line
mechanism as #629's `{% if procedures | length > 0 %}`, which fixed this defect one level up (a
class body rather than an import line) and does not reach import statements.

A third, unreported case is closed with it: `apis.dart`'s own `models.dart` import is live for a
procedure-only schema (every procedure gets a generated `{Procedure}Args` wrapper there) but dead
for a schema with **neither** models nor procedures, which is valid today. That gate is applied on
both transports — `rpc-apis.dart.j2` carries the same import and the same condition.

The riverpod preset was already correct: its `queries.dart` never imported `models.dart`.

Verified end-to-end rather than by inspection. A `procedures_only_rest` fixture joins
`just verify-dart`'s default-preset list, where `verify_pkg` runs real `flutter pub get` →
`build_runner` → `flutter analyze --fatal-warnings`. Nothing else in that list has a zero-model
shape, which is why this shipped: a dead import is invisible to text-level generator tests and only
a real analyzer fails on one. Confirmed the fixture reports the two warnings on the pre-fix
templates and `No issues found!` after — and likewise for the zero-model/zero-procedure schemas on
both transports (three warnings before, clean after).
### The parser rejects a procedure colliding with a model's generated CRUD handler (#784)

`model Order` alongside `procedure getOrder` generated the Rust item `handle_get_order` twice into
the same axum module — once from `axum/model/prep.rs`'s per-model CRUD handlers, once from
`axum/procedure.rs`'s per-procedure handler — and the same for the `_dispatch` twins the RPC
transport dispatches through. `cratestack check` reported `schema OK`; the only diagnostic was a raw
`error[E0428]: the name 'handle_get_order' is defined multiple times`, which names neither the
procedure, nor the model, nor the fix. It cost two rounds of guess-the-cause in production porting
work (`deleteBuyerAddress` vs `model BuyerAddress`, `getOrder`/`getSubOrder` vs `model
Order`/`SubOrder`).

`cratestack-parser` now refuses such a schema, naming the procedure, the model, the operation, the
shared identifier, and the remedy — a fifth validator in the mould of `snake_case_collisions`,
`route_collisions`, `builder_collisions` and `procedure_idents`. Detection runs on the
`to_snake_case`-normalized form, so `procedure get_order` is caught identically, and it covers both
the handler and its `_dispatch` twin, so `getOrderDispatch` is caught too. `list`/`create` are
matched against the *pluralized* stem (`handle_list_orders`) and `get`/`update`/`delete` against the
singular one, mirroring the macro exactly.

`@@internal(...)` is deliberately not an exemption: route suppression omits the `.route(...)`
registration, not the handler function, so the ident collides either way.

The collision is proved against the real emitters rather than a re-derivation —
`cratestack-macros/src/axum/handler_collision_tests.rs` runs `generate_model_axum_handlers` and
`generate_procedure_axum_handler` for the reported pair and asserts the emitted `fn` names
intersect on exactly `handle_get_order` and `handle_get_order_dispatch`, and that the issue's
recorded workaround rename clears it.

Four in-repo fixtures were themselves this defect and are renamed (`listPosts` → `searchPosts`,
`getWidget` → `widgetSummary`, `listUsers` → `searchUsers`, `listOrders` → `searchOrders`). One of
them is #777's `--swr` collision fixture, which now exercises `create` rather than `list`: `create`
is the only one of the five operations whose `--swr` free function (`createPost`) and generated
handler (`handle_create_posts`) disagree on plurality, and so the only one that is a
`--swr`-specific collision rather than an `E0428` the parser now catches first. #777's
generator-level check is unchanged and still owns the cases this one cannot see.
### `Bytes` fields round-trip a JS `Uint8Array` (#783)

`@cratestack/cbor` serialised a JS `Uint8Array` as a CBOR **map** of index→value
(`{"0":1,"1":2,…}`) rather than a byte string, because both its builds funnelled every JS value
through `serde_json::Value` — a type with no byte-string variant, and one whose napi conversion
classifies a typed array as a plain object. A generated Rust `Bytes` field is a `Vec<u8>` whose
blanket `Deserialize` accepts only a sequence, so such a request failed at the codec with
`400 invalid_argument` and never reached the handler. Callers had to write `Array.from(bytes)` at
every call site — a workaround that is easy to "optimise" back into a break, and that costs ~2x the
wire bytes of the byte string it stands in for (as measured in the issue, on a random-filled 16 KiB
payload: 31,180 bytes as `number[]`, ~16,400 as a byte string, and 118,374 in the broken map form).

Both codec builds now bridge through `cratestack_core::Value`, the framework's own canonical wire
value, which has a `Bytes` variant:

- **`encode`** — `Uint8Array` (including Node `Buffer`) and `ArrayBuffer` become a CBOR byte string
  (RFC 8949 major type 2). A subarray contributes its own window, not the whole backing buffer.
  Everything else — `Uint8ClampedArray`, `DataView`, `Int32Array`, … — keeps its previous behaviour
  rather than being silently reinterpreted; pass
  `new Uint8Array(view.buffer, view.byteOffset, view.byteLength)` for those. That set is identical
  in the node and web builds on purpose: a TypeScript client has to put the same payload on the wire
  whichever runtime it loads in, so the node build accepts no more than the web build can.
- **`decode`** — a CBOR byte string comes back as a `Uint8Array`.
- A plain `number[]` is unchanged in both directions. An untyped value carries no schema, so nothing
  at the codec layer guesses that an integer array "meant" bytes.

For that to work end to end, the server had to accept the shape. A schema `Bytes` field — on a
model, a CRUD input, a `type` block, or a procedure argument — now deserializes from **either** a
CBOR byte string or the integer array every already-deployed Rust/Dart/TypeScript client sends
(`cratestack_core::lenient_bytes`, attached by `cratestack-macros`' `shared::bytes_serde`). That
keeps `application/json`, where the integer array is the only expressible shape, working untouched,
and it makes this an additive change rather than a wire break: **nothing about the outbound shape
changed.** A `Bytes` field still serializes as an integer array on both transports and in all three
client languages, so every existing decoder — the Dart client's `cratestackAsValueList`, the
TypeScript client's `number[]` — keeps working. Flipping the outbound shape would be a real break
and is deliberately not bundled here.

Two knock-on effects of the bridge-type change, both edge cases of `Value`'s number model (already
the framework's wire contract for `Json` fields, procedure `Json` arguments and RPC error details):
an integer above `i64::MAX` (a JS `BigInt` past 9223372036854775807) now degrades to a float instead
of staying an exact unsigned integer, and a non-finite float (`NaN`, `±Infinity`) now survives as
itself rather than decoding as `null`. Every byte-free payload is otherwise byte-identical, pinned
by the cross-language fixtures both the Rust and vitest suites assert.

Two limits worth naming: `POST /rpc/batch` carries each frame's input as an opaque
`serde_json::Value`, so a byte string inside a *batched* frame still fails at the envelope — send
`number[]` there, or use unary RPC. And the generated TypeScript client still types `Bytes` as
`number[]`, so passing a `Uint8Array` needs a cast until that type is widened.

## 0.8.14 (2026-08-27)

### Generated Dart clients declare an API floor, not the workspace version (#754)

A generated Dart client used to declare `cratestack_annotations: ^{workspace version}` and
`cratestack_builder: ^{workspace version}`. Because pub.dev publishing runs off a tag pushed *after*
the version-bump PR merges, that meant every generated client spent each release cycle naming a
version pub.dev could not serve yet. It took down `Prepare Release` for 0.8.14: five snapshot
fixtures, three `flutter pub get` tests, and `just regen-examples --check`, from one cause.

Both requirements are now **API-compatibility floors** — constants in
`cratestack-client-dart/src/package_floors.rs`, used by the default and riverpod presets alike, that
name the earliest release whose annotation surface the generated code actually needs (`^0.8.10`).
A constant never moves with the release, so it can never name an unpublished version at any bump
size — unlike a "minor floor" (`^{major}.{minor}.0`), which still moves at a minor bump. The wider
effect is that generator output stops being a function of the release version at all, so the
committed snapshots and example clients survive a bump instead of being invalidated by it.

**Behavioural change for consumers:** a regenerated Dart client now asks for `cratestack_annotations`
/ `cratestack_builder` `>=0.8.10 <0.9.0` rather than pinning the current release. Pub resolves that
to the newest 0.8.x, so the packages a client actually gets are unchanged today. After 0.9.0 ships,
generated clients keep resolving 0.8.x until the floor is deliberately raised — staleness rather than
breakage, and raising it is the considered act the rule prescribes.

**A correction that came out of this.** `dart-packages/cratestack_builder/pubspec.yaml` declared
`cratestack_annotations: ^0.8.8`, justified in `docs/tooling/dart-publishing.md` as "the first
release with `touchFlagFields`/`nonDefaultingListFields`". Checked against pub.dev's API and the
published archives, both halves were wrong: **0.8.8 was never published** (0.8.8/0.8.9 were skipped
releases, so versions run 0.8.7 → 0.8.10) and **0.8.7 contains neither identifier** — 0.8.10 is the
first that does. It was harmless only because a caret resolves upward. The declaration and the doc
paragraph are corrected, and because that is a hand-maintained floor rotting before anything relied
on it, the new floors are backed by checks rather than by comments:

- Unit tests assert the emitted floor is at least the floor `cratestack_builder`'s own pubspec
  declares (read from that file, so raising one flags the other), and that both sit strictly below
  the current, not-yet-published workspace version.
- CI's `flutter (flutter-riverpod example)` job now resolves the committed client at the *exact*
  floor via a generated `pubspec_overrides.yaml` and re-analyzes it. Verified to fail as intended:
  pinned to 0.8.7, `flutter analyze` reports `undefined_named_parameter` on the emitted
  `@CratestackBuilder(nonDefaultingListFields: …)` call sites. Note `build_runner` alone does *not*
  catch it — an older builder silently ignores an argument it does not know, exits 0, and reports
  outputs written; that is why the check is `flutter analyze`.

Unchanged: what the packages themselves publish as. `just bump` still moves every
`dart-packages/*/pubspec.yaml` `version:` in lockstep with the Cargo workspace, which pub.dev's
`v{{version}}` tag pattern requires. Also unchanged, and tracked separately: `cratestack_cbor` (Dart)
and `@cratestack/refine` / `@cratestack/cbor` (npm) still derive their emitted requirements from the
release version.

### `--swr` rejects a procedure whose name collides with a generated model function (#777)

`--swr` is the only TypeScript layout that exports a model's CRUD operations as top-level free
functions (`listPosts`/`getPost`/`createPost`/…, derived from the model name), and its
`src/swr/index.ts` barrel `export *`s both `./models/<model>.js` and `./procedures.js`. A schema
declaring `model Post` alongside `procedure listPosts` therefore put two bindings of the same name
into that barrel, and the generated package failed to compile — `tsc` reported
`TS2308: Module "./models/post.js" has already exported a member named 'listPosts'`. Generation
itself exited 0 with no warning, so the failure only surfaced at the consumer's own build.

`generate-typescript --swr` now refuses such a schema up front, before any file is written, naming
the procedure, the model, the operation and the shared identifier. The collision is detected on the
`to_camel_case`-normalized form, so `procedure list_posts` is caught too, not only an
already-camelCase spelling. Suppressed operations are exempt: a name that `@@internal` or a missing
`create` rule keeps out of the generated file cannot collide, and `get<Model>WithResponse` is
checked for REST schemas only, since the RPC template never emits it.

This mirrors #344's precedent (two models whose kebab-case file names collide) in both placement and
stance: the check lives in the generator that owns the naming scheme rather than in
`cratestack-parser` — per decision spike #317 — so a schema that never passes `--swr` is unaffected,
and it fails loudly rather than silently picking which of two public function names to rename.

The default (non-`--swr`) layout was never exposed: its model operations are methods on per-model
client classes (`client.post.list(...)`), leaving nothing for a top-level procedure function to
collide with. `--refine` adds no comparable surface. `--tanstack` has the same category of hazard
structurally (model and procedure hooks share `src/react-query.ts`) but is not addressed here and no
committed fixture triggers it — see #777's "Out of Scope".

The `ci_rest.cstack`/`ci_rpc.cstack` verification fixtures rename their `listPosts` procedure to
`searchPosts` accordingly; this is why `just verify-typescript`'s `--swr` + RPC leg, added in #776,
is green again.

### `--swr` + `transport rpc` now honours `native_cbor` too — breaking (#765)

`cratestack generate-typescript --swr` on an RPC-transport schema emits `src/swr/runtime.ts` from
the same `rpc-runtime.ts.j2` template as the default layout's `src/runtime.ts`, but the two were
rendered through independently-maintained context structs. `SwrSchemaContext` had no `native_cbor`
field, so every `{% if native_cbor %}` site in the shared template silently evaluated falsy
(minijinja's `UndefinedBehavior::Lenient` treats an undefined condition as false rather than
erroring) regardless of the actual flag — `src/swr/runtime.ts` always emitted the plain
`jsonRpcCodec` fallback, even though `@cratestack/cbor` became the default RPC codec for the
default layout in #746/#752. One generated package therefore shipped two runtimes that disagreed
about the wire codec: `src/runtime.ts` spoke `application/cbor`, `src/swr/runtime.ts` spoke
`application/json`, for the same models.

`SwrSchemaContext` now carries `native_cbor` (mirrored from `TypeScriptGeneratorConfig::
native_cbor`, same as the default layout's `TemplateContext`), so `src/swr/runtime.ts` now resolves
`@cratestack/cbor`'s `createCborCodec()` by default exactly like `src/runtime.ts` does, and
`--no-native-cbor` turns both off identically. No template changes were needed — `rpc-runtime.ts.j2`
already branched on the field name correctly; it was only ever missing from one of its two callers'
contexts.

**This is the same breaking change #752 already made and changelogged for the default layout,
applied here for real:** regenerating a `--swr` + `transport rpc` client's wire codec changes from
`application/json` to `application/cbor`. A server built against a JSON-only `CodecSet` will now
reject a regenerated `--swr` client's requests with `406 Not Acceptable` / `415 Unsupported Media
Type`, same as it already does for the default layout — `--no-native-cbor` (or an explicit `codec:
jsonRpcCodec` passed to the constructor) restores the JSON-only behavior exactly. Anyone relying on
the previous divergence was relying on a bug: the `--swr` and default layouts now agree by
construction rather than by coincidence.

A new `--swr` + `transport rpc` snapshot fixture (`tiny_rpc_swr_native_default`) closes the gap that
let this ship unnoticed in #746/#752 — no such fixture existed before this ticket.

### Schema validation reports every independent error, not just the first

`cratestack-parser` gains `parse_schema_diagnostics`, which returns all independent
problems in a schema instead of stopping at the first. `cratestack-lsp` uses it, so an
editor now shows three squiggles for three unknown field types rather than handing them
over one save at a time.

Validation runs in **stages**, and a stage runs only when every earlier stage was clean.
That is not caution for its own sake: several validators document that they assume an
earlier one passed (`validate_computed` "may assume every `@computed` attribute is already
known to be bare, unique, and on a declaration kind that supports it"), and
`collect_type_names` produces the very name set the per-declaration stage checks against.
Running a later stage over already-rejected input produces cascades of nonsense pointing at
the wrong places, which is worse than one real error. Within a stage, declarations are
independent and all of them report.

Two properties are pinned by tests because they are what make this safe:

* **The first collected error is exactly the error `parse_schema_named` returns.** Both go
  through one set of checks in one order — the fail-fast entry point is now literally the
  head of the collected list — so the two paths cannot drift into disagreeing about what is
  wrong with a schema. The crate's existing 303 tests are the regression guard for that and
  all still pass unchanged.
* **A syntax error still yields exactly one diagnostic.** Parsing has no recovery, so
  everything after the failure is unparsed rather than valid, and inventing further errors
  from it would be guessing.

**No behaviour change for existing consumers.** `parse_schema`, `parse_schema_named` and
`parse_schema_file` keep their signatures and their first-error semantics; the macros, CLI
and migrate paths are untouched.
### `.cstack` rename (F2)

`cratestack-lsp` now answers `textDocument/rename` and `textDocument/prepareRename`.
Renaming a model, type, enum, mixin, procedure, field or enum variant rewrites its
declaration and every reference in one edit — including `@relation(fields:/references:)`
columns and `@use(Mixin)` directives.

It reuses the reference index that already answers find-all-references rather than growing
a second notion of "everywhere this appears": a rename that disagreed with Shift+F12 would
be a rename that misses call sites.

Rename is the first request here that *writes*, so it is held to a stricter standard than
navigation. A go-to-definition that lands a line off is an annoyance; a rename computed
from the wrong offsets rewrites the wrong text and is easy to miss in a diff. It therefore
refuses rather than guesses:

* **While the file has a syntax error.** This is the one that matters most. Since #767 the
  server retains the last schema that parsed, and navigation happily works from it — but
  its spans describe text the buffer no longer holds, so an edit computed from them would
  land at the wrong positions. `prepareRename` declines too, so no rename box appears.
* **On builtin types.** `String` and `Int` resolve as type references, but nothing declares
  them; rewriting every `String` in a file is not a rename.
* **On names that are not identifiers**, and on keywords or builtin type names — either
  changes how the file parses rather than what it calls something.
* **On a name already taken in that scope.** Scoped the way the language scopes it: field
  names only have to be unique within their owner, so `Post.id` does not block renaming a
  field on `User`.

All four refusals carry a message explaining why, rather than returning an empty edit —
a rename that silently does nothing is worse than one that says no.

### `.cstack` editor features no longer blink off on every syntax error

A failed parse used to drop the schema entirely, and every feature that needs one —
go-to-definition, find-references, hover, document symbols, semantic tokens — returned
nothing until the file was valid again. While someone is typing, a file spends most of its
time invalid, so in practice these features flickered on and off keystroke by keystroke.

The server now retains the last schema that parsed, together with **the exact text it was
parsed from**. That pairing is the correctness argument rather than an implementation
detail: spans index into the text that produced them, so resolving a retained span against
the current buffer would read bytes the parser never saw and silently land in the wrong
place — which looks like working navigation, just wrong. Providers take both halves from
one accessor (`DocumentState::resolved`) so the two can never be mixed.

Measured against the running server, opening a valid file, breaking it, then fixing it:

```text
                       before                        after
1. valid               definition=L0 tokens=8        definition=L0 tokens=8
2. mid-edit (broken)   definition=NONE tokens=0      definition=L0 tokens=8
3. fixed again         definition=L0 tokens=8        definition=L0 tokens=8
```

Two limits are deliberate. Diagnostics always describe the *current* text, so a retained
schema never suppresses a live error. And a document that has never parsed keeps nothing —
there is no schema to fall back to, and inventing one would be worse than staying quiet.

Because results can now legitimately predate what is on screen, hover marks them: a stale
popup carries a one-line note rather than presenting itself as current.

### `.cstack` semantic tokens — identifiers coloured by what they resolve to

`cratestack-lsp` now answers `textDocument/semanticTokens/full`. This is what closes the
gap the TextMate grammar structurally cannot: `String` (a builtin scalar), `User` (a model),
`Role` (an enum) and `Timestamps` (a mixin) are four bare capitalised words to a regex and
four different things to a resolved schema. Models colour as `struct`, enums as `enum`,
mixins as `interface`, builtins as `type`, fields and `@relation` columns as `property`,
enum variants as `enumMember`, procedures as `function` and their arguments as `parameter`.

The tokens **supplement** the grammar rather than replace it. VS Code has no tree-sitter API
for third-party languages, so the grammar keeps doing what regexes do well — keywords,
strings, comments, available instantly before the server starts — and the server re-colours
identifiers on top. Only an attribute's `@name` head is a decorator, so the columns named
inside `@relation(fields: [...], references: [...])` keep colouring as the properties they
are rather than being swallowed into one attribute-coloured run.

One non-obvious case is pinned by a test: `expand_model_mixins` clones each mixin field into
every consuming model *keeping the mixin's spans*, so the same span is collected twice and
would emit a duplicate zero-width-delta token if it were not de-duplicated.

### Fixed: generated RPC clients crashed encoding a `Decimal` under the native `@cratestack/cbor` codec

Every RPC call whose request body carried a `Decimal` field — `create`/`update` model
inputs, procedure arguments, and each frame of a `batch()` payload — threw `JS functions
cannot be represented as a serde_json::Value` before the request was ever sent, once
`@cratestack/cbor` became the default codec (#746). `decimal.js`'s `Decimal` (the class
generated clients represent a `Decimal` field as) assigns `constructor` as an own
enumerable property pointing at a function; `jsonRpcCodec`'s `JSON.stringify` tolerated
this via `Decimal.prototype.toJSON`, but `@cratestack/cbor` walks a value's own
enumerable properties on its way to a `serde_json::Value` and never calls `toJSON`, so it
choked on that property instead.

Generated TypeScript RPC clients now export `encodeDecimalFields` (`src/models.ts`) — the
encode-side counterpart to the existing `reviveDecimalFields`/`reviveDecimalScalar`
decode helpers — and apply it to every outbound request body (`src/runtime.ts`'s
`terminalLink`/`src/stream-terminal.ts`'s `terminalStreamLink`), unconditionally rather
than gated on the codec choice: converting a `Decimal` to its `.toString()` form before
`JSON.stringify` is a byte-identical no-op for the JSON codec, so both codecs now share
one code path. Regenerate any RPC client committed before this fix (`just
regen-examples`, or your own `generate-typescript` invocation) to pick it up.

### `.cstack` navigation: enum/mixin go-to-definition, and find-all-references

`cratestack-lsp` now answers `textDocument/references` and
`textDocument/documentHighlight`, and go-to-definition covers the reference sites it
previously missed.

Go-to-definition already resolved model/type field types and both halves of
`@relation(fields: [...], references: [...])` — verified against the running server, not
just its unit tests. What did not resolve, and now does:

* **`enum` declarations.** A `role Role` field type resolved to nothing, because
  `declaration_span` walked models, types and procedures but never `schema.enums`.
* **`mixin` declarations and their fields**, including field types declared inside a
  `mixin` body.
* **`@use(Timestamps)`**, which needs recovering from source text: `expand_model_mixins`
  inlines a mixin's fields into each consuming model and then drops the `@use(...)`
  attribute from `Model::attributes`, so the reference site does not exist in the IR by
  the time the language server sees the schema.

Find-all-references works from either end of a relation — asking for references of
`User.id` surfaces the `references: [id]` site on `Post` — and treats `@use(Mixin)` as a
reference to the mixin. Field references are qualified by their owning declaration
rather than matched by name, so `User.id` and `Post.id` stay distinct symbols; a
regression test pins that. Mixin fields resolve to the mixin that declares them rather
than to whichever model inlined them, since `expand_model_mixins` clones those fields
into every consumer while keeping the mixin's spans, making both match by position.

Two related limitations are unchanged and now written down in the extension README:
diagnostics stop at the first parse error, and navigation goes quiet entirely while a
file does not parse, because a failed parse drops the schema with no last-known-good
fallback.

### Fixed: the published VS Code extension could not activate at all

Every `.vsix` attached to a GitHub Release failed activation with `Cannot find module
'vscode-languageclient/node'`. `main` pointed at an unbundled `extension.js`, but `.vscodeignore`
excludes `node_modules/**` and the packaging scripts pass `vsce --no-dependencies` (pnpm's symlinked
layout defeats vsce's npm-style dependency discovery), so the extension's only runtime dependency was
never in the package. The declarative contributions still loaded, so installs looked partly healthy:
users got TextMate syntax highlighting and silently no language server — no diagnostics, hover,
completion, go-to-definition or document symbols.

`main` is now `dist/extension.js`, an esbuild bundle built by `scripts/build.mjs` and produced during
packaging via `vscode:prepublish`, so `--no-dependencies` is a true statement. The release workflow
needs no change. Alongside it:

* `activate` no longer pushes `client.start()` into `context.subscriptions`. That returns
  `Promise<void>` in vscode-languageclient 7+, not the `Disposable` it returned in 6.x, so the
  extension registered a Promise for later disposal and left a rejected `start()` unhandled — a
  missing or unexecutable server binary failed with nothing in the UI. The client itself is now the
  registered `Disposable`, and a failed start reports the resolved command path.
* `engines.vscode` moves to `^1.91.0`, the floor `vscode-languageclient@10` actually requires
  (`^1.90.0` was declared).
* The package's stale nested `pnpm-lock.yaml` is deleted. It was git-tracked, unused (the workspace
  root lock governs), and pinned `vscode-languageclient ^9.0.1` against a `^10.1.0` manifest.

### Fixed: the VS Code extension package is now covered by CI

None of the above was caught because `packages/cratestack-vscode` declared no `build`/`test`/`lint`
scripts, so `turbo run build test lint` skipped it entirely — the `js` job's own comment recorded this
as expected. It now defines all three and participates in that job. Its VS Code integration suite was
also dead on arrival independently: it looked up the pre-rename `vaam-store.cratestack-vscode`
publisher ID, so `getExtension` always returned undefined; the ID is now derived from `package.json`.

The new `test/bundle.test.js` reproduces the packaged-VSIX environment without needing vsce or a
network — it loads the built entry point from a directory containing nothing but a `vscode` stub — and
was confirmed to fail with the original `MODULE_NOT_FOUND` when `main` is pointed back at the
unbundled source.

### `.upsert(..).run(..)` no longer reports `Created` for an update it lost a race on (#745)

The `ON CONFLICT ... DO UPDATE` upsert decided Created-vs-Updated from a `SELECT ... FOR UPDATE`
probe taken *before* the statement ran, and never reconciled that decision against what the database
actually did. When the probe found no row and a concurrent transaction committed a conflicting row in
the gap, Postgres serialized on the unique index and performed a genuine **UPDATE** — but the runtime
still enqueued a `Created` model event, wrote `AuditOperation::Create` with a `null` before-snapshot,
and skipped the update-policy gate entirely. The row handed back was correct; the audit trail and the
event stream described something that never happened. On the money-flow call sites this primitive
exists for, that is the record of what the service did.

The insert branch now runs `INSERT ... ON CONFLICT (<target>) DO NOTHING RETURNING ...` — the same
statement `.do_nothing()` already relies on — so the database itself answers "did I insert?". A
returned row means a genuine insert (unchanged: `Created`, `AuditOperation::Create`, no
before-snapshot, one statement, no extra round trip). No returned row means the race was lost *and the
winning row has not been touched yet*, so the runtime re-enters the update branch properly: it locks
the winner, runs the update policy gate, captures a real before-snapshot, and only then issues the
`DO UPDATE`. A lost race now emits `Updated` / `AuditOperation::Update` with the winner's row as its
`before`.

Nothing changes off the race path: the uncontended insert and the probe-predicted update emit exactly
the events, audit operations and snapshots they emitted before. `.upsert(..).do_nothing()` is
untouched — it already resolved its outcome from the database — and `UpsertOutcome`'s public shape is
unchanged. Deliberately **not** implemented with `RETURNING (xmax = 0)`: that classifies correctly but
only *after* the prior row has already been overwritten and is unrecoverable, and it is a
storage-layer implementation detail with no counterpart in any other engine, where
`ON CONFLICT DO NOTHING ... RETURNING` is documented behaviour that SQLite mirrors verbatim.

Known adjacent gap, unchanged and out of scope here: with `@@soft_delete`, a tombstone sitting at the
conflict target is invisible to the probe, so a `DO UPDATE` upsert still revives it and reports a
create. `upsert_resolve.rs` records this at the branch where it surfaces.

Regression coverage is `crates/cratestack-pg/tests/upsert_do_update_race.rs`, which reproduces the
race deterministically — a second session holds an uncommitted conflicting row (invisible to the
probe, but something the loser's `INSERT` provably *must* block on), and the harness only commits it
once that block is observed in `pg_stat_activity`, failing loudly rather than passing if the ordering
never happens.

### The generated-TypeScript smoke tests no longer race on npm's shared `_npx` cache (#738)

Five test files in `cratestack-client-typescript` ran their Node smoke scripts through
`npx --yes tsx@4.23.12 <script>`. npm derives the `~/.npm/_npx/<hash>` directory from the package spec
alone, so all seven of those call sites resolved to one directory,
`~/.npm/_npx/95c8da6ffd4052b6`, and each one installed into it and (on any failure) rolled its install
back out of it. `etag_if_match.rs`'s two smoke tests run as concurrent libtest *threads in the same
process*, so they contend on that directory directly; the other four files add the same exposure
against anything else on the machine resolving the same spec. One shared mutable directory, three CI
signatures from a single cause: `ERR_MODULE_NOT_FOUND` on `tsx/dist/loader.mjs`,
`npm warn cleanup ENOTEMPTY`, and `npm error code ENOENT / syscall spawn sh`. It turned `main` red on
`e0f92cc4` and cost four manual reruns in one session.

(Correcting a claim made in the issue's own comments and repeated in an earlier draft of this entry:
`cargo test` runs test *binaries* **sequentially**, not in parallel — visible in any CI log's ordering.
The concurrency that caused this is between threads inside one binary. The fix does not depend on
which it was, but the record should be right.)

`tsx` is now resolved **once**, by `tests/support`, into an immutable tree published under
`CARGO_TARGET_TMPDIR` by an atomic `rename` of a fully-installed staging directory; tests invoke
`node <cli.mjs> <script>` — exactly what npm's own `.bin/tsx` shim execs. This takes the issue's
second Expected Behavior direction (remove `npx` from the concurrent path) rather than the first
(give each test its own cache), because a per-test cache leaves N racers racing more politely while
paying a cold download each, whereas nothing here writes to a shared directory at all any more. A
reader now only ever sees the published path absent or complete, never half-written and never being
rolled back. Verified structurally rather than by repetition: a full-suite run against a wiped,
private npm cache creates **no `_npx` directory whatsoever** (it previously created two —
`95c8da6ffd4052b6` for `tsx@4.23.12`, plus `fd45a72a545557e9` for a second, *unpinned* `npx --yes tsx`
call site in `rest_list_query_wire_format.rs` that the issue had not catalogued; it now uses the pin
like the rest).

Independently, a failed smoke script is now attributable. The panic used to read `smoke script failed:`
followed by two empty streams — on a red `main` run, one of the two failing tests printed nothing at
all, making an npm tooling death indistinguishable from a genuine assertion failure in generated
TypeScript. Every subprocess assertion in these tests now reports the command line, its working
directory, and its exit status (naming a signal death rather than rendering it as a bare `-1`)
alongside the streams.

Publishing tolerates a destination that already exists in **any** state — absent, empty, complete,
gutted, or concurrently written. This is not defensive padding: on CI a gutted destination is the
*expected* input, and assuming otherwise turned `main` red on `248fc7ee`.
`Swatinem/rust-cache`'s `cleanTargetDir` (`src/cleanup.ts` at the pinned `6323deb`) treats any
directory under `target/` with no `build`/`.fingerprint`/`deps` child as a nested target directory and
recurses into it, deleting every non-directory entry it meets — so the cache-save step walks
`target/tmp/tsx-4.23.12/node_modules/tsx/dist/` and unlinks `cli.mjs` along with every other regular
file, keeping the directory skeleton. That skeleton is saved and restored by the *next* run, which is
why the first CI run after this landed was green and the one after it was not. A tree is now
considered usable only if the artifact actually executed is present **and non-empty** (rejecting both
the skeleton and a zero-byte file from a truncated restore); an unusable destination is swapped out
under a private name and re-checked in private before being destroyed, so a concurrent publisher's
good tree can never be deleted out from under a reader about to exec from it. Every mutation is a
`rename`, which is what makes "absent or complete" a property rather than an aspiration.

No production code changed — this is test-harness only. Both smoke tests still exercise a real HTTP
stub round trip, `#726`'s exit-status assertion is untouched, and the Node-absent skip path still
fires (it now probes `node`/`npm`, the two binaries the harness actually invokes, rather than
`node`/`npm`/`npx`).

### `CRATESTACK_REQUIRE_DB` now fails when *no* database backend is configured (#747)

`CRATESTACK_REQUIRE_DB` exists to turn a silent skip into a loud failure, so that a green run can be
trusted as evidence. It did not do that in the case that matters most. `cratestack-pg`'s
`connect_or_skip()` threaded `require` into every *connection failure* but ignored it entirely on the
fall-through where neither `CRATESTACK_TEST_DATABASE_URL` nor `CRATESTACK_USE_TESTCONTAINERS` is set —
the single most likely CI misconfiguration. The result: the whole `cratestack-pg` PG-backed suite
(`banking_*`, `policy_db_*`, `generated_client_rust*`, `upsert_*`, `internal_suppression`, …) printed
`ok` in 0.00s having touched no database, *with the guard explicitly enabled*, and three separate
reviews accepted that green as proof that DB coverage had run.

Both affected crates now panic on that path, naming both variables. **Auditing the family found a
second broken copy the issue did not name: `cratestack-outbox`**, whose five transactional-outbox tests
(atomic persist/rollback, cursor-ordered drain, GC sweep) were skippable in exactly the same silence.

The decision is now a pure `pick_backend(has_url, use_testcontainers, require) -> Backend` in
`tests/support/require_db.rs` in each of those two crates, adopting the shape
`crates/cratestack-redis/tests/support/redis.rs` already used for `CRATESTACK_REQUIRE_REDIS`. Purity is
the point: it lets `tests/require_guard.rs` prove the guard is *able to fail* with a `#[should_panic]`
test, instead of the guard only ever being observed passing — which is precisely how this defect
survived. Driving `connect_or_skip` with real env vars could not do that without mutating
process-global state shared with every other test thread in the binary.

Behaviour with `CRATESTACK_REQUIRE_DB` **unset** is unchanged: a silent skip remains the deliberate
local-dev default, so a contributor without Docker still gets a quiet pass. No CI job changes state —
all five places that set `CRATESTACK_REQUIRE_DB=1` (`.github/workflows/ci.yml`) either pair it with
`CRATESTACK_USE_TESTCONTAINERS=1` or exclude the affected crates.

The other four copies of the guard (`cratestack-studio`, `cratestack-migrate`, `cratestack-cli`, and
`cratestack-redis`'s two) were audited and are correct; each now carries a comment pointing at
`crates/cratestack-pg/tests/support/require_db.rs`, which holds the registry of all seven.
`examples/db-transaction-verification` reads the variable but has no such fall-through — it always uses
testcontainers.

**A shared helper crate was considered and deliberately not built.** The pure decision is ~15 lines; the
I/O half genuinely differs per site (three different `sqlx` import paths plus Redis) and is not
shareable. Collapsing the decision into one crate would mean adding a workspace member under `crates/`,
which ADR 0014 requires be assigned a layer in `docs/adr/layers.toml` — and test-only scaffolding has no
honest place in the L0–L5 model, `tools`, or `vitrine`. Putting it anywhere else means inventing a new
top-level directory. Both are architecture decisions larger than this bug and are left to the
maintainer; the `#[should_panic]` regression tests are what actually stop the copies from diverging
again silently.
### Documented: Studio's `[target.db]` write path enforces no schema-declared write constraint (#744)

**No behaviour change** — this records a maintainer decision (#744, option 3) about what
`mode = "rw"` already grants, because an operator granting it needs to know which of Studio's two
channels they are granting. A `[target.db]` target (`PostgresSource`/`SqliteSource`) is a direct SQL
connection that sits *beneath* the schema the way `psql` does: it enforces **no** schema-declared
write constraint — not `@@allow`/`@@deny` (on reads or writes, and never has), and not
`@@internal(...)` route suppression (#743). A model whose `create` is suppressed with
`@@internal("create")`, or denied by an `@@allow` rule, is still creatable through
`POST /api/targets/{key}/models/{model}/records` on an `rw` `[target.db]` target. The only pre-flight
checks remain `TargetMode::Rw` and `@version`/`@@emit` write routability plus the `allow_unsafe_writes`
opt-in (#507, #516). Making Studio enforce `@@internal` was considered and rejected as the arbitrary
half of the change while `@@allow` stayed unenforced (#744's option 1).

A **`[target.api]`-only** target is the opposite and gets both for free: `ApiSource` issues ordinary
HTTP requests against the deployed service's macro-generated REST routes — the same surface the
TypeScript and Dart clients consume — so a suppressed verb has no route to call (`405`, or `404` when
every verb on the path is suppressed) and policies are evaluated server-side against the identity in
`[target.api].auth`. Note the precedence, newly written down: the workspace loader takes `[target.db]`
whenever the target declares one, so a target declaring **both** blocks is a `[target.db]` target for
every read and write — adding `[target.api]` alongside a `[target.db]` buys no enforcement.

Written down in `cratestack-studio`'s crate rustdoc (new "Granting `rw`" section), `TargetMode`'s doc
comment, `require_writable`'s doc comment in `api/records/guards.rs`, `cratestack-studio`'s README (new
"What `mode = \"rw\"` grants" table), both starter `studio.toml` templates, and
`docs/design/route-suppression.md` §8b. A new drift-guard test pins the warning in both starter
templates, matching the one that already pins the #507 unsafe-write warning.

### `@@internal("action")` route suppression — REST, RPC and every generated client (#743, implementing #514's accepted design)

A model action can now be marked `@@internal("list" | "detail" | "read" | "create" | "update" |
"delete" | "all")` to declare it must never be reachable from the wire — no REST route, no RPC dispatch
arm, and no client stub in any generated SDK, on either transport. Suppression is implemented as
*emitting nothing*: a suppressed verb on a REST path with surviving verbs gets axum's own `405 Method
Not Allowed`; a model that suppresses every verb on a path never registers that path at all (axum's own
`404`); a suppressed RPC op id falls into the pre-existing unknown-op-id arm and returns the exact same
`CratestackError::NotFound` a genuinely unknown op id gets, including per-frame inside `/rpc/batch`
(a suppressed op in one frame does not poison sibling frames). The canonical case this unblocks: a
schema declaring `@@allow("create", auth().isSystem())` — fail-closed and correct, but until now still
generated a `POST` route and a `.create()` client method that could only ever 403. `@@internal("create")`
now removes both.

**Breaking, per the pre-1.0 lockstep convention, and opt-in per action**: adding `@@internal` to an
action a generated client already calls removes that client method (`Widget.create()` in Rust, Dart and
TypeScript; the corresponding REST/RPC/riverpod/`--swr` hook/controller in Dart and TypeScript) — a
compile error at the call site on regeneration, not a runtime `403` discovered later. It is opt-in per
action, so nothing breaks until a schema author adds it. `Create<Model>Input`/`Update<Model>Input` are
also omitted from every generated **client** SDK when the corresponding verb is suppressed (the
server's own ORM-facing input types are unaffected — a suppressed action's policy still compiles and
still gates any in-process caller, e.g. a custom procedure calling `db.create()` directly). A model with
no `@@internal` attribute at all generates byte-identical output to before this change.

The shared source of truth is `cratestack_core::model_internal_actions(&Model) -> BTreeSet<&str>`,
consulted once per surface: `cratestack-macros`'s REST route assembly
(`axum/model/routes.rs::generate_model_axum_routes`, now emitting per-verb `MethodRouter`s merged with
`.merge()` rather than one fused `.get(..).post(..)` chain), RPC dispatch-arm/op-descriptor collection
(`transport/rpc.rs`, `transport/op_descriptors.rs`), the generated Rust client
(`client/rest/model.rs`, `client/rpc/model.rs`), `cratestack-client-dart` (both presets, REST and RPC),
and `cratestack-client-typescript` (default, `--swr`, REST and RPC — extending the pre-existing,
`create`-only, presence-based `model_allows_create` gate to all five verbs). An invalid action name in
`@@internal(...)` is a compile error naming the model and the bad action
(`cratestack-parser`'s `validate_model_attributes`).

**Follow-up fixes from post-merge review (#743):**

- **`generate-wiremock` now suppresses stub mappings too.** `cratestack-mock-wiremock`'s
  `model_mapping::build_model_mappings` (both the stateful REST path and the static RPC path) consults
  `model_internal_actions` before emitting a mapping — previously a suppressed verb still got a stub
  advertising a working response (e.g. a stateful `201 Created` for a `create` the real server
  suppresses), handing a mock consumer a contract the real server doesn't honor.
- **`cratestack diff` now gates on `@@internal`.** Adding `@@internal(...)` to a model action is
  classified `Severity::Breaking` (previously fell to the generic "no tracked wire-shape effect"
  branch) — a PR that suppresses an action with live consumers now fails the diff gate. Removing
  `@@internal(...)` is `Severity::Additive` for what a schema-only diff can observe (it cannot see a
  consumer's hand-written replacement handler colliding with a regenerated route at the same path).
  Each `@@internal("action")` declaration is now keyed independently in the diff (mirroring `@@unique`'s
  existing per-instance keying) — a model suppressing more than one action used to collapse every
  declaration but the last onto one `BTreeMap` entry, silently under-reporting (in the worst case,
  reporting *zero* changes for a diff that actually restored a suppressed live action). `@@internal`
  itself takes exactly one action per declaration, enforced by the parser (`@@internal("create",
  "update")` is a compile error) — suppressing more than one action means writing more than one
  `@@internal("action")` line.
- **`ROUTE_TRANSPORTS` now omits suppressed verbs.** `generate_model_transport_constants`/
  `generate_model_transport_entries` (`cratestack-macros/src/transport/rest.rs`) consult
  `model_internal_actions` — this `pub const` registry in the generated crate's public API no longer
  lists a verb the schema author explicitly suppressed, even though its one runtime reader
  (`cratestack-axum`'s rate-limit filter) already failed closed on a miss.
- **`@@internal` added to `cratestack-lsp` completions**, with a detail string distinguishing it from a
  policy attribute.
- **New test**: an in-process `.create()` call against a model carrying both `@@allow("create", ...)`
  and `@@internal("create")` succeeds for an authenticated caller and is still denied for an
  anonymous one — pinning that suppression is purely generation-time and leaves policy evaluation
  untouched (design doc §9's non-goal).
- **Known-incomplete surface documented, not silently left**: the TypeScript `swr` preset's
  `list`/`get`/`update`/`delete` cache-key factories (not `create`'s, which is correctly gated) are
  still emitted for a suppressed verb — confirmed inert (no generated hook ever calls through one) and
  documented in `docs/design/route-suppression.md` §8a rather than fixed, since gating them has no
  caller-visible effect today.
### `@@unique`/`@@index` gain a `where: "<sql predicate>"` argument — partial index DDL — breaking for `cratestack-core` API consumers (#742)

`@@unique([...], where: "...")` and `@@index([...], where: "...")` declare a **partial** index,
following the same keyword-argument shape and verbatim-passthrough posture `using`/`opclass` already
use (#156): the predicate is never parsed or validated, only carried through to a trailing
`WHERE <predicate>` on the emitted `CREATE [UNIQUE] INDEX`, and left for the database to accept or
reject. `@@unique` previously required at least two fields ("use a field-level `@unique` instead");
that rule is relaxed for the single-field case specifically when `where:` is present, since
field-level `@unique` has no room for a keyword argument at all — this is the motivating shape (ADR
0038's deferred B3): a single, genuinely-optional column that must be unique only when present, e.g.
`@@unique([idempotencyKey], where: "idempotency_key IS NOT NULL")`. An empty field list
(`@@unique([], where: "...")`) is still rejected regardless of `where:`, matching `@@index`'s existing
unconditional "at least one field" check — the `where:`-relaxed floor only lowers the minimum from two
to one, it never drops it to zero.

`AddIndex` gains a `where_predicate: Option<String>` field (`#[serde(default)]`, so previously
serialized migration IR keeps deserializing); `None` renders byte-identical DDL to before this field
existed on both backends. SQLite renders the same `WHERE` syntax (it has supported partial indexes
since 3.8.0) — the one real divergence is what a predicate may legally *reference*, not the syntax
(see `emit::sqlite::indexes`'s doc for SQLite's restrictions).

**Breaking for `cratestack-core` API consumers:** `cratestack_core::schema::composite_unique::parse_composite_unique_attribute`
(public, re-exported) changed its return type from `Result<Vec<String>, String>` to
`Result<ParsedCompositeUnique, String>` to carry the new `where_predicate` field alongside the field
list. Both in-repo call sites were updated; any external consumer calling this function directly needs
to switch to `ParsedCompositeUnique.fields`.

The load-bearing part is introspection round-tripping without churn: Postgres exposes a stored
predicate via `pg_get_expr(indpred, indrelid)`, and that text is **normalized** — verified empirically
against a live Postgres 18 rather than assumed — wrapped in exactly one pair of parentheses with
whitespace collapsed, so `idempotency_key IS NOT NULL` reads back as
`(idempotency_key IS NOT NULL)`. A naive comparison against the schema's literal text would make every
`migrate` run diff the index as changed. The diff engine (`crate::diff::indexes`) now compares matched
indexes' predicates through that same normalization before deciding whether to no-op or drop+recreate,
proved against a real database (not a hand-written IR fixture, which can't exhibit the normalization)
in `crates/cratestack-migrate/tests/postgres_introspect.rs`.

Landed initially without also tolerating the explicit `::type` cast Postgres inserts onto *every*
literal comparison — `status = 'active'` reads back as `(status = 'active'::text)`, `amount > 100`
against a floating-point column as `(amount > (100)::double precision)` — which meant any predicate
comparing a column to a literal (i.e. almost any partial index anyone would actually write) never
compared equal to its introspected form and churned a drop+recreate on *every* `migrate` run: the
ticket's load-bearing "no churn" requirement, silently unmet for exactly the shapes that matter. Caught
in post-merge review and fixed in the same PR before release, in two rounds:

Round 1 independently stripped the `::type` cast from each side of the comparison before a plain string
equality check. That closed the churn bug but opened a worse one, caught in a second review round: since
the type name was discarded, two predicates casting the *same* literal to two *genuinely different*
types compared as equal — `email = 'x'::citext` (case-insensitive) vs. `email = 'x'::text`
(case-sensitive) got **no migration**, silently leaving the database enforcing the old, wrong uniqueness
rule. An unnecessary drop+recreate is a noticed operational annoyance; a missed one is a wrong constraint
nobody notices until it lets a duplicate through on a money path — the worse failure direction.

Round 2 replaced independent normalization with a joint, type-aware comparison
(`crate::diff::indexes::predicate` + `predicate::casts`, the latter tokenizing each predicate into
literal-vs-everything-else segments rather than rewriting a string): a literal on one side lacking a
cast the other side has is still forgiven (presumed Postgres-inserted), but when **both** sides carry an
explicit `::type`, the type names must match — mismatched (e.g. changing `citext` to `text`) now
correctly triggers a drop+recreate. The type-name grammar itself was also hardened past a plain
lowercase-letters-only word run (which silently corrupted literals containing digits — `100::int4` lost
its trailing `4` and it leaked back onto the literal being compared, turning it into `1004`) into one
recognizing schema-qualified (`pg_catalog.int4`), double-quoted, and array (`text[]`) type-name shapes
without corruption. Genuinely ambiguous shapes (schema-qualified vs. bare spellings of what might be the
same catalog type, e.g. `public.citext` vs. `citext`; double casts; doubled parens) fail toward churn,
never toward silent equality — this module has no catalog access to confirm two spellings really name
the same type, and guessing risks the exact false-equality class it exists to close. It still doesn't
replicate Postgres's remaining normalization — identifier/keyword case-folding — since that needs a real
SQL expression parser, out of scope per the ticket; a predicate that differs from its stored form only by
identifier case will still show as changed and get dropped/recreated, a documented limitation (pinned by
a test), not a silent gap.

Round 3 closed one more gap in round 2's exact-string type-name comparison: Postgres normalizes a handful
of type-name aliases on deparse — an author-written `::int` reads back as `::integer`, `::int8` as
`::bigint` — and since round 2 requires an exact match once both sides carry an explicit cast, an author
who happened to write an aliased spelling got a spurious drop+recreate on *every* single `migrate` run,
forever: round 1's exact failure, resurfacing for the narrower population that writes explicit casts.
Fixed with `predicate::casts::type_name::alias`, a small, closed table (`int`/`int4` → `integer`,
`int2` → `smallint`, `int8` → `bigint`, `float4` → `real`, `float8` → `double precision`,
`varchar` → `character varying`, `char` → `character`, `bool` → `boolean`, `decimal` → `numeric`,
`timestamptz` → `timestamp with time zone`, `timetz` → `time with time zone`) applied only to a bare,
unqualified, unquoted, undecorated type name — never to a double-quoted user-defined type (`"int"` is a
real, different type named `int`, not a spelling of `integer`), never to a schema-qualified spelling
(still not equated with a bare one, unchanged from round 2), and never guessed for an unrecognized name,
which still fails toward churn on mismatch. `serial`/`bigserial`/`smallserial` are deliberately absent —
they aren't real column types in this sense (see `alias`'s own doc).

**The alias table only fixes the type-*name* mismatch, not every structural shape a cast can deparse
into**: `int8`/`bigint` is proven end-to-end (a genuinely clean single-cast round-trip, see below), but
`varchar` compared against a `text` column deparses with an *additional*, nested implicit cast
(`pg_get_expr` — verified empirically — returns `(email = ('x'::character varying)::text)` for a schema's
`email = 'x'::varchar`), a structural difference no alias table can resolve; an author writing that
spelling still gets churn, not corruption or a silent wrong result (the safe direction), and it's pinned
as a known limitation rather than left to be rediscovered — see `alias`'s own doc and
`tests::alias::varchar_on_a_text_column_still_churns_due_to_the_extra_implicit_cast`.

Proved against a live database: `partial_index_with_text_literal_predicate_round_trips_without_churn`,
`partial_index_with_numeric_literal_predicate_round_trips_without_churn`,
`partial_index_cast_type_change_is_detected_as_drop_and_recreate` (using the real `citext` extension to
reproduce the money-relevant case end-to-end), and
`partial_index_with_aliased_cast_type_round_trips_without_churn` (an author-written `::int8` against a
`bigint` column, round 3's decisive case) in `crates/cratestack-migrate/tests/postgres_introspect.rs` —
not just the `IS NOT NULL` shape that needs no cast and can't exercise any of this.

**Adoption note — widened blast radius:** introspecting partial indexes at all required dropping the
prior `AND i.indpred IS NULL` exclusion in `introspect::postgres::indexes`, which used to make every
partial index invisible to `migrate` regardless of origin. A hand-made partial index that no `.cstack`
schema declares — including one created outside Cratestack entirely, this ticket's own motivating
scenario — is now visible to introspection like any other index, and an index present in the database
but absent from the schema is a `DROP INDEX` candidate on the very next `migrate` run (no `CASCADE`,
same as any other unmanaged index — not a new rule, just a newly-reachable one for partial indexes
specifically). **If you're upgrading and have a hand-made partial index no schema declares, the next
`migrate` run will drop it** — declare it via `@@unique`/`@@index([...], where: "...")` first to keep
it. Pinned by `undeclared_partial_index_is_dropped_by_diff` in
`crates/cratestack-migrate/tests/postgres_introspect.rs`.
### `ConflictTarget` can target a partial unique index, and the upsert conflict probe honors it — breaking for exhaustive external matches (#741)

An upsert can now target a **partial** unique index (`CREATE UNIQUE INDEX ... WHERE <predicate>`),
which Postgres refuses to infer from an unpredicated `ON CONFLICT (<cols>)` — motivated by an
optional-idempotency-key shape (`UNIQUE (key) WHERE key IS NOT NULL`) that previously had no route
onto the framework's upsert primitive at all.

`ConflictTarget` (`cratestack-sql`) stays the enum it always was: `ConflictTarget::PrimaryKey` and
`ConflictTarget::Columns(&'static [&'static str])` are unchanged, and a new
`ConflictTarget::columns(&[...]).where_index("<predicate>")` attaches the partial-index predicate as a
compile-time `&'static str` — the same no-runtime-value-path precedent `@@index`'s `using`/`opclass`
already set — riding along on two purely additive variants
(`ColumnsWithPredicate`/`PrimaryKeyWithPredicate`) that `.where_index` produces rather than being
constructed directly. An earlier draft of this change collapsed the two original variants into a
`{ kind, predicate }` struct, which broke every direct enum-variant construction/match in the process;
a repo-wide grep found that in-repo usage is 100% construction, zero pattern matches, so that break
bought nothing and was reworked additively before landing — every known construction site (in-repo,
across both backends and all tests) is unaffected and needed no changes. **Still breaking**, but only
for external code that pattern-matches `ConflictTarget` **exhaustively without a wildcard arm**: the
variant count grows from two to four, so such a match stops compiling (adding enum variants is
semver-breaking in Rust regardless of how additive the rest of the change is). Pairing a predicate with
`ConflictTarget::PrimaryKey`/`ConflictTarget::PRIMARY_KEY` is a clear
`CratestackError::Validation`/`RusqliteError::Validation` (the PK index is never partial), not a
silently dropped predicate — the invalid combination is deliberately kept representable
(`PrimaryKeyWithPredicate`) so this is a runtime rejection, not something the type system prevents you
from writing at all.

`ConflictTarget` is also now `#[non_exhaustive]`. Construction is unaffected — every existing variant,
including the two additive predicate-carrying ones, stays constructible from outside `cratestack-sql`
exactly as before; only external *exhaustive* `match`es (already broken by the two-to-four variant
growth above) additionally need a wildcard arm going forward. This costs nothing on top of the break
those callers are already absorbing this release, and it makes every *future* variant addition
non-breaking instead of requiring a second, separate break later.

Both backends emit `ON CONFLICT (<cols>) WHERE <predicate> DO UPDATE|DO NOTHING`; SQLite accepts the
identical inference syntax (confirmed against the vendored libsqlite3-sys 0.37.0 / SQLite 3.51.3).
Unpredicated targets emit byte-identical SQL to before this change.

The non-obvious half: `cratestack-sqlx`'s conflict probe (`SELECT ... FOR UPDATE`, used to decide
`Inserted`/`Existing`/`Created` vs `Updated` ahead of the real `ON CONFLICT` statement) now applies the
same predicate two ways — filtering candidate existing rows by it (so a row outside the partial index
isn't mistaken for a conflict), and short-circuiting to "no possible conflict" when the *incoming* row
itself doesn't satisfy the predicate (mirroring Postgres's own partial-index semantics: a row is only
ever added to a partial index's B-tree, hence only ever able to conflict via it, if that row itself
satisfies the predicate). Skipping either half lets the emitted SQL be correct while the caller is
still handed the wrong `Inserted`/`Existing` verdict — the acceptance test for this
(`crates/cratestack-pg/tests/upsert_partial_index.rs`) uses a predicate that is deliberately not a
`col IS NOT NULL` test, since that shape happens to "work" even against a predicate-unaware probe.
`cratestack-rusqlite` needs no equivalent probe fix — the embedded backend has no probe at all; SQLite
resolves the conflict natively in the same statement.

Two correctness fixes to the probe, found in review before this shipped:

- SQL predicates are three-valued, not boolean — `status = 'active'` evaluates to `NULL`, not `false`,
  whenever `status` is `NULL`. The incoming-row predicate check now decodes `Option<bool>` and treats
  `NULL` the same as `false` (outside the index's domain), instead of failing the whole upsert with an
  opaque 500 (`sqlx::Error::ColumnDecode`) the moment the predicate touched a `NULL` column.
- A predicate referencing a column excluded from the insert set by `@default(...)` (the database's own
  column `DEFAULT` fills it, so this crate never learns its value client-side) made the incoming-row
  check's synthetic one-row `SELECT` fail with Postgres `42703 column "..." does not exist` —
  unconditionally 500ing every `.do_nothing()` upsert on that conflict target, no matter what the
  caller passed. `.do_nothing()` now falls back to skipping the pre-probe when the incoming-row check
  can't be evaluated for that specific reason (Postgres `42703`, and only `42703` — every other probe
  failure, e.g. a connection loss or a genuinely malformed predicate, still propagates rather than being
  silently absorbed and possibly re-raised later as a different, more confusing error from a different
  statement; see `upsert_predicate_probe_error.rs`'s module doc comment), going straight to the
  authoritative `ON CONFLICT ... DO NOTHING RETURNING` statement, which is always correct there (see
  `upsert_do_nothing_probe.rs`'s doc comment) — the plain `.upsert(...).run(...)` (`DO UPDATE`) path
  cannot safely use the same fallback (its
  Created-vs-Updated classification and audit before-snapshot have no equivalent authoritative source)
  and still surfaces this as an error; closing that gap for real needs either backfilling literal
  `@default(...)` values into the insert set at codegen time or basing Created-vs-Updated on the real
  statement's own result, both larger than this fix. That remaining `DO UPDATE` error is now
  actionable rather than an opaque 500, though: the incoming-row probe narrowly maps Postgres `42703`
  from its own query into a `CratestackError::Validation` naming the offending predicate and
  explaining the likely cause (a `@default(...)` column) and the workaround — every other SQLSTATE,
  and every other call site, still gets the ordinary `cratestack_error_from_sqlx` mapping unchanged.

### `@cratestack/cbor` is now the default codec for generated TypeScript RPC clients — breaking (#746)

`generate-typescript` on an RPC-transport schema now emits a client whose `CratestackRpcRuntime`
resolves `@cratestack/cbor`'s `createCborCodec()` by default, instead of the pure-TypeScript
`jsonRpcCodec` — closing a cross-language asymmetry `cratestack-client-dart` closed for its own native
codec back in #563. `--no-native-cbor` (`TypeScriptGeneratorConfig::native_cbor: false`) falls back to
today's `jsonRpcCodec` behavior. **REST-transport schemas are unaffected either way** —
`rest-runtime.ts.j2` has no codec seam at all; this is a deliberate, documented scope boundary, not an
oversight (see the `CratestackRpcClientOptions`/`TypeScriptGeneratorConfig::native_cbor` doc comments).

**Breaking at the wire level, not at the construction API:** the constructor stays synchronous — every
existing consumer (swr/tanstack/refine layers, examples) keeps constructing a client the same way. But
the default codec's `contentType` changes from `application/json` to whatever `@cratestack/cbor`
reports (`application/cbor`), which is sent as both `Content-Type` and `Accept` on every request. **A
server built against a `CodecSet` that only understands JSON will now reject a regenerated default
client's requests with `406 Not Acceptable` / `415 Unsupported Media Type`** — regenerating this
client without also either updating the server's `CodecSet` to serve CBOR or passing
`--no-native-cbor` is a functional break, not just a type-level one. `--no-native-cbor` (or an explicit
`codec: jsonRpcCodec` passed to the constructor) restores today's JSON-only behavior exactly.

What also changes on the native-cbor path: `CratestackRpcRuntime`'s public `readonly codec:
CratestackRpcCodec` field is **removed** — it cannot stay synchronous once the default codec requires
an async `createCborCodec()` resolution (true on both Node and the browser — see `@cratestack/cbor`'s
own doc comment on why Node's is `async` too, purely for call-site parity). It is replaced by a
private, lazily-created, memoized `Promise<CratestackRpcCodec>` and a `resolveCodec()` accessor that
every already-`async` call site (`call()`, `batch()`, `stream()`, `readUnaryResponse()`) awaits —
`createCborCodec()` itself runs at most once per runtime instance, never once per request, and (fixed
during review) a *rejected* resolution is never memoized, so a transient failure gets retried on the
next call rather than bricking the runtime instance forever. Nothing outside this file read the public
`codec` field directly (verified against `packages/cratestack-link-batch`, the zod/yup validators, and
`rpc-stream-terminal.ts.j2`, all of which only touch the per-request `RpcLinkRequest.codec`, whose
synchronous shape is unchanged), so this has no other call sites to update. On the `--no-native-cbor`
path, the field survives, but `call()`/`batch()`/`stream()`/`readUnaryResponse()` now read it into a
local `codec` binding first (a review-driven de-duplication of what used to be near-identical logic
duplicated per flag) rather than referencing `this.codec` inline — a mechanical rename with no
behavioral effect on that path.

The generated `package.json`'s `dependencies` block (previously a hardcoded `decimal.js`-only stanza)
is now a `{% for %}` loop over a new `dependencies_for()` builder (`cratestack-client-typescript`'s
`package_deps.rs`), matching the `peerDependencies`/`devDependencies` loops issue #617 already
introduced; `@cratestack/cbor` is added there when the flag is on and the schema is RPC transport,
pinned to `^{major}.{minor}.0` of this crate's own version — a *floor*, not the exact
`CARGO_PKG_VERSION` `refine_version_requirement` uses, specifically so a version-bump PR (which moves
the workspace version before the corresponding npm packages publish) doesn't ship a caret range that
resolves to nothing on the registry — the same incident already recorded on the Dart side for the
v0.8.9 release (#707). This narrows but does not close that class of gap: a *minor* bump still has a
window between the version moving and the npm packages publishing.

**Known platform gap** (documented on `TypeScriptGeneratorConfig::native_cbor`'s doc comment, the
`--no-native-cbor` CLI flag, and `packages/cratestack-cbor-node/README.md`'s "Scope" section, which
previously — and as of this default flip, incorrectly — said `jsonRpcCodec` remains the default):
`@cratestack/cbor-node` ships prebuilt napi binaries for macOS (x86_64/aarch64), glibc Linux
(x86_64/aarch64), and Windows x64 only. There is no musl (Alpine) build and no `win32-arm64`; on
either, the napi loader fails with a generic "Cannot find native binding…" error. `--no-native-cbor`
is the escape hatch for both, falling back to the dependency-free `jsonRpcCodec`.

### Generated Dart builders move to `package:cratestack_builder` — breaking for build tooling (#668, phase 2/3)

`cratestack-client-dart` no longer emits `{Class}Builder` classes inline. Every generated data class
(models, `Create{Model}Input`, `Update{Model}Input`, `{Model}Where`/`{Model}OrderByClause`/
`{Model}FindMany`, `type` blocks, per-procedure argument classes) instead carries a runtime-only
`@CratestackBuilder(...)` annotation from `package:cratestack_annotations`, and its containing file
gains a `part '<stem>.builder.dart';` directive that `package:cratestack_builder`'s `build_runner` step
expands. #668 phase 1 (0.8.6) added the two packages without touching generated output; this closes
that gap — supersedes the 0.8.6 entry below's "the Rust generator still emits builder classes inline".

**Breaking for the build step, not the generated API surface**: `{Class}Builder`'s public shape
(setters, `add{Field}`, `build()`) is unchanged, but every regenerated client now needs
`dart run build_runner build` (or `cratestack generate-dart --run-build-runner`) before it analyzes —
including the **default** preset, which previously needed no build step at all. The generated
`pubspec.yaml` gains `cratestack_annotations` (`dependencies:`) and `cratestack_builder` +
`build_runner` (`dev_dependencies:`) accordingly; the riverpod preset already depended on
`build_runner` for its own `@riverpod`/`dart_mappable` codegen, so this is additive there.

Builder generation exits `cratestack generate-dart --check`'s coverage (it only sees the annotation +
`part` directive now, not the expanded builder itself) — replaced by `just verify-dart` running a real
`build_runner build` + `flutter analyze --fatal-warnings` pass for both presets, plus
`dart-packages/cratestack_builder`'s own generator-level test suite.

### `lib/src/models/shared_types.dart` under riverpod's `--preset riverpod` was missing its builder import/part (related to #668)

The phase 2/3 rollout above missed one call site: a `type` block the partition assigns to
`Owner::Shared` (most commonly an orphan `type` referenced by nothing else — see
`tests/fixtures/riverpod_shared_type_orphan.cstack`) rendered into `shared_types.dart` with a real
`@CratestackBuilder(...)` annotation on it, but that file never gained the
`cratestack_annotations` import or the `part 'shared_types.builder.dart';` directive every other
data-class-carrying riverpod file gets — `flutter analyze --fatal-warnings` failed on the undefined
annotation, and `build_runner` produced no `{Type}Builder` at all, a real regression against
`origin/main`'s previous inline emission. Both are now gated on `data_classes | length > 0`
(mirroring `rest_procedures.dart.j2`/`rpc_procedures.dart.j2`'s identical gate), not unconditional —
this file also hand-declares the `StringFilter`/`NumberFilter`/etc. filter classes, which carry
`@MappableClass()` but never `@CratestackBuilder()`, so the common case of a schema with nothing
partitioned to `Owner::Shared` must stay builder-part-free.
`just verify-dart`'s riverpod fixture loop now includes `riverpod_shared_type_orphan`, closing the
gap that let this regression ship without a real `flutter analyze`/`build_runner` run ever exercising
this file with a genuine shared data class in it.

## 0.8.13 (2026-08-26)

### The changelog no-op scope keeps its shape, but its stated reason was wrong

`.ci/changelog-files.sh` widened `cratestack_cbor`'s no-op scope beyond its own directory in
cratestack#713, and justified it with v0.8.6 as a "load-bearing counter-example, not a hypothetical
one": a real CBOR fix (cratestack#675) landed in `crates/cratestack-codec-cbor` in `v0.8.5..v0.8.6`
while `dart-packages/cratestack_cbor/` carried zero commits, so — the argument went — the vendored
binaries changed and a directory-only proxy would have written "No functional changes" onto a release
whose bytes moved.

The git facts were right. The conclusion was not, because it stopped one step short of the call site.
That fix was **encode-only**, and both vendoring sources wrap values in `EncodableValue` before
encoding — which maps `Value::Null` through `serialize_none()` at every position in the tree and had
already shipped in v0.8.5 (`52b50cea`, cratestack#580). The wrapper bypassed the fixed branch, so the
bytes did not change. cratestack#675's own commit message says as much: the wrappers are "kept as
intentional defense-in-depth ... not as the only thing preventing the bug". Its edits to
`crates/cratestack-cbor-wasm` in the same range were module-doc and test-only.

So v0.8.6 was a genuine no-op for that package, and the "No functional changes" wording on `main` for
that section is correct — the correction originally proposed here would have replaced a true statement
with a false one.

**The scope itself is unchanged and stays.** What justifies including `crates/cratestack-codec-cbor`
is the *decode* path, which is a mechanism rather than an incident: both
`crates/cratestack-client-flutter/src/cbor/mod.rs` and `crates/cratestack-cbor-wasm/src/wasm.rs` call
`CborCodec.decode(bytes)` bare, with nothing in between, so a decode-side change reaches both vendored
binaries directly. cratestack#675 merely happened to be encode-only; the next one need not be.

Comment-only: `CHANGELOG_NOOP_SCOPES` is byte-identical, Test 28's body is untouched (only its
narrative header cited the false example), and the seed suite passes 73/73 as before. Test 28 was
re-confirmed decisive — narrowing the fixture scope back to the package directory fails three of its
assertions.

The generalisable trap, now recorded in the comment itself: **a dependency edge is not a behaviour
path.** `cratestack-client-flutter` depends on `cratestack-codec-cbor` — true, trivial to verify, and
insufficient. Whether a dependency change is observable depends on how the consumer *calls* it.

## 0.8.12 (2026-08-24)

### RPC `get` gains the selection surface REST already had

0.8.11 shipped `@computed` resolver params over both transports, but left RPC `get` deliberately
narrower than REST's: it carried `computedParams` and nothing else. The 0.8.11 entry below calls that
"an intentional scope limit, not a gap". This release closes it, and `docs/design/rpc-transport.md`
§3.1a — which is where that limit was written down — is rewritten accordingly.

`RpcGetInput` now carries `fields`, `include`, and `include_fields` alongside `computedParams`, and
`synthesize_get_query` routes all four through REST's `parse_model_fetch_query` byte-for-byte, so both
transports run the same parse, validation, and projection path rather than two implementations that
have to be kept in agreement. `include_fields` is snake_case on the wire, matching `RpcListInput`.
`RpcGetInput` also gained `#[derive(Default)]`, so callers can use `..Default::default()`.

Every new field is `#[serde(default)]` and additive: an old `{"id": 1}` frame decodes unchanged, and a
client that sets no selection emits byte-identical frames — so no RPC snapshot-format-version bump was
needed.

**The pre-fix behaviour is worth knowing if you have RPC `get` calls in flight: a `fields` key on a get
frame was silently dropped by serde and the server returned the full record.** No error, no signal —
a request that looked like it was projecting simply wasn't. Two consequences of the fix follow from
that. The "`computedParams` for a `?fields=`-excluded field" 422, previously unreachable over RPC, now
fires. And `/rpc/batch` applies selection per frame, resolved and projected independently, with
in-frame selection signed by construction since the frame bytes are the canonical request body.

The `unexpected =>` arm of `parse_model_fetch_query` still rejects unknown keys on both transports.
`crates/cratestack-pg/tests/rpc_get_projection.rs` is the parity proof.

### Client projection surfaces

Rust RPC clients gain `get_view<P: ProjectionDecoder>(id, projection)`, the twin of REST's. Plain
`get` is byte-identical and still decodes into the full model type.

TypeScript's per-model RPC `get` options bag now carries `fields`, `include`, and `includeFields`,
emitted for every model.

Dart RPC clients are unchanged, deliberately: Dart has no projection surface for `list` either, so
adding one for `get` alone would trade a cross-transport asymmetry for an intra-client one. Tracked as
a follow-up rather than treated as done.

### `<Model>ComputedParams` gains the standard builder

It was the one generated object still without the builder that every other generated object has had
since cratestack#656. Rust gets the typestate builder —
`<Model>ComputedParams::builder().<field>(Some(..)).build()` — non-generic, because every field is
optional, which is the same shape `{Model}Where` gets. Dart gets the standard fluent
`<Model>ComputedParamsBuilder`.

TypeScript is excluded because no builder convention exists anywhere in its generated output. The
hand-written `RpcGetInput`/`RpcListInput` are excluded too: `generate_builder` is codegen-only, and
`..Default::default()` is those structs' idiom.

### A caveat before you add your first parameterized computed field (Rust clients)

The Rust client's `computed_params` parameter is **positional**. Adding a model's first parameterized
computed field turns `get(id, headers)` into `get(id, computed_params, headers)` and breaks existing
call sites. Dart (named optional) and TypeScript (options bag) are additive here and unaffected.

The builder above does **not** fix this — it changes how the argument is constructed, not the parameter
list. A Rust options-bag entry point is the real fix and is a tracked follow-up. This is the first time
that caveat has been written down.

### New convention: transport parity — REST and RPC ship together, never REST first

Recorded in `CLAUDE.md` and `AGENTS.md`. Any feature touching the request/response surface — query
parameters, projections, per-request arguments, new response shapes, client call surfaces — lands on
both transports in the same PR: server dispatch, the `RpcListInput`/`RpcGetInput` frame slots, and
every generated client.

The rule exists because the `@computed` params surface shipped REST-only and took three follow-up PRs
to close, this release included. What makes it cheap to follow is that RPC dispatch synthesizes a real
URL query string and re-enters the REST parsing path, so the server side is usually one frame field and
one `pairs.push`. A genuinely excluded transport is now a design-doc'd, changelog'd decision rather
than an omission discovered later.

## 0.8.11 (2026-08-24)

### A failing TypeScript smoke test now fails in a second instead of hanging for hours

Four tests in `cratestack-client-typescript` run generated client code under `npx tsx` against a real
TCP stub server. Each asserted the script's exit status **after** joining the server thread — and that
thread parks in a blocking `accept()`. So when the script died before issuing its request, nothing
ever connected, `join()` never returned, and the stderr saying why sat unread in `output`.

On 2026-08-24 three CI runs sat in exactly that state for over three hours each (main `afdcd9ce`,
jobs `97452966528` and `97485030107`) before being cancelled by hand, consuming roughly seven runner
hours between them. The trigger is still unknown, because the message that would have named it was
never printed: the same test binary (`etag_if_match-2c9818e999eb07df`) passed in five seconds at
12:12 and hung at 13:44 with no code change in between, and the tests pass locally.

Four changes, none of which alters what the tests assert:

- The status assert moves **above** the join, at all four sites. A broken client now fails in ~1s with
  its stderr, verified by pointing the runner at a nonexistent version.
- `accept()` is bounded (120s) rather than blocking forever, so a script that exits 0 without
  connecting also cannot hang.
- `npx --yes tsx` is pinned to `tsx@4.23.12`. An unpinned tool inside CI changes version without a
  commit here.
- Every job in `ci.yml` gains `timeout-minutes: 45`. There were none, so a hang ran to GitHub's 6h
  default.

### The iOS CBOR job's stream-readiness probe: `logger` emitter, and a counter that was lying

Two corrections to cratestack#720's probe.

**The readiness counter was counting `log stream`'s own header.** That header is
`Filtering the log data using "<predicate>"`, and the predicate contains the probe tag, so a plain
`grep -c` matched it as though it were a delivered record. Jobs `97436514543` and `97456642501` both
reported exactly 1, and in both it was the header. The conclusion drawn from the first of those — that
the stream had delivered its own invocation record, and that delivery therefore worked — was wrong and
is retracted. With the header excluded both runs read **0**, and nothing has yet been established about
delivery in either direction.

**The emitter is now `logger`, with `log show` as the fallback.** `logger` writes an ordinary log event
as itself, which a live subscription should carry, where `log show`'s self-record demonstrably does not
reach one. Job `97456642501` then reported that `logger` is not present in the simulator runtime at
all, so on current runner images the fallback is what actually runs — the recipe is no worse than
before, and the attempt is there for any image where that changes.

The stream's predicate constrains the probe clause to `process == "logger"`, which closes the
self-match trap structurally rather than by convention: `log stream`'s own record is process `log` and
cannot match. The nonce stays, now guarding against a probe from an earlier attach in the same booted
simulator counting as this attach's proof.

An unproven probe still degrades to the same fixed wait and never fails the job.

Part of cratestack#704, which stays open.

### A scheduled job now watches for the iOS capture defect, which no longer fails a build

Review found the watch had already gone stale before it ran once: its `PROBE DEAD` signal matched the
literal `0 tag-bearing`, and cratestack#722 had reworded that line to `0 probe record(s) delivered`
hours earlier. So the workflow now **asserts its own signal literals against `justfile` and fails its
own job** when one has moved — a monitoring job going red, never a build gate. Cancelled jobs are also
no longer reported as failures (`= failure`, not `!= success`); this repo's concurrency group cancels
superseded runs constantly, which would have put a false red on the ticket most days.


`cratestack#718` made a dropped `log stream` subscription survivable — the marker is recovered from
the log store and the run goes green with a `WARNING`. Right for the build, wrong for visibility: the
defect stopped producing a red job, and the WARNING existed only to be found by someone who already
knew to look. `cratestack#720`'s readiness probe has the same property, reporting a tag-bearing line
count on every run whether or not anything is wrong.

`.github/workflows/watch-ios-capture-defect.yml` runs daily and reports to `cratestack#723` when a
recent iOS job carries one of three signals: the marker was recovered from the store, the job went
red, or the readiness probe delivered zero tag-bearing lines. It reports each job once, reopens the
ticket if a signal arrives after it was closed, and changes nothing about CI itself — it only makes an
already-emitted line reach a human.


### flutter_rust_bridge moves to 2.13.0 (breaking for consumers on 2.12.0)

Every flutter_rust_bridge pin in the workspace moves from `2.12.0` to `2.13.0`:
`cratestack-client-flutter` and `examples/embedded-flutter/native` (Cargo), `cratestack_cbor`,
`cratestack-client-flutter/dart` and `examples/embedded-flutter` (pub), plus the pinned
`flutter_rust_bridge_codegen` installs in the `justfile` and both workflows.

This matters because the pub-side pin decides who can use `cratestack_cbor` **at all**. A bare
version is an exact pin in pub's grammar, so a Flutter app already depending on a different
flutter_rust_bridge version — for unrelated native functionality of its own — cannot add the package;
`pub get` fails during version solving. Since #702 made native CBOR the `generate-dart` default, an
app hits this simply by upgrading the CLI and regenerating. Reported as #716.

**Anyone on 2.12.0 is now blocked instead**, which is the unavoidable shape of this change: the
constraint cannot be widened, so the pin can only ever point at one release. Apps pinned to a 2.13.0
*prerelease* (`2.13.0-beta.6`) are still blocked and must move to stable — pub excludes prereleases
from ranges, so no constraint admits both.

Verified end to end rather than by editing version strings: glue regenerated with codegen 2.13.0,
`cargo build --features frb-glue`, `just frb-verify-client-flutter`'s Dart round-trip harness, and
`cratestack_cbor`'s own `dart test` (7 tests) all pass, with the cross-binding CBOR fixtures matching
byte for byte — the wire format is unchanged. Upstream's Windows codegen bug is **not** fixed in
2.13.0, so the Linux-only `cbor-vendor-glue` arrangement and its comments stand.

### The pin is documented as install-blocking, and one earlier claim is retracted

The constraint is now stated where someone hits it: a README section ahead of the quickstart, and a
pubspec comment aimed at the next maintainer tempted to widen it. flutter_rust_bridge requires
codegen, Dart runtime, and Rust runtime to be exactly equal, enforces that with `==` on a `String` in
generated code, and closed
[the request to make minor versions compatible](https://github.com/fzyzcjy/flutter_rust_bridge/issues/2694)
without acting on it. A range is not an option for a different reason than first documented: it
resolves to the *newest* match while the shipped glue is fixed at one version, so it would work today
and start handing consumers 2.14.0 against 2.13.0 glue the day upstream publishes it — breaking on
upstream's release schedule, with our CI still green.

**Correction.** The first draft claimed flutter_rust_bridge's codegen "rejects a ranged constraint
outright". That was wrong. The `bail!("unexpected version range")` cited applies to `ffigen`, and
reaches `flutter_rust_bridge` only through an `.is_ok()` in `auto_upgrade.rs` that discards it —
measured: `just cbor-vendor-glue` completes with a ranged constraint in `pubspec.yaml`. The claim was
written from a code search without confirming the call path, and is retracted here, in #717, and on
#716 where it was first stated.

An affected app's option that needs no version negotiation remains `cratestack generate-dart
--no-native-cbor`, which selects the pure-Dart codec and drops the flutter_rust_bridge dependency
entirely.

Also fixed a stale claim in `docs/tooling/dart-publishing.md`, spotted in the same report: a
narrative about the 0.8.0 first-publish rejection described the package as shipping no `ios/` folder
in the present tense. It has shipped one since 0.8.7.

### The iOS CBOR job can finish its pre-launch wait early, and reports what its log subscription did

`just cbor-example-verify-ios` attached a `log stream` subscription, slept 2 seconds, then launched the
app. Spawning `log stream` returns as soon as the *process* exists; delivery begins some unbounded time
later. On a contended runner that gap exceeds two seconds, and the app prints its marker into a window
nothing is listening to — which is what job `97199199670` recorded: 13 captured lines, every one of
them from the last ~15% of a launch, and none of the ~900 before them.

The sleep becomes an 8-second ceiling that ends early if a probe proves delivery. `log show` writes its
own invocation — command line included — into the unified log, so invoking it with the probe string as
its predicate both emits the probe and needs no extra binary in the simulator runtime. When that
message comes back out of the live capture, the subscription is demonstrably delivering.

The stream's predicate carries only a fixed *tag* while readiness requires tag + pid + timestamp. That
split is the whole trick: `log stream` logs its own invocation too, and its command line contains this
recipe's predicate verbatim, so a probe that greps for the same string the predicate contains reports
"live" instantly while delivering nothing. Verified by running both forms against a capture holding
only the stream's self-record — the shipped form rejects it, the naive form accepts it.

**The probe does not yet work on a real runner, and this is deliberately shipped anyway.** On job
`97423719675` it never round-tripped in 20 seconds, and the capture then took 1044 Runner-attributed
lines normally. So the ceiling is 8 seconds rather than 20 — a fixed wait with a chance of finishing
early, not a guarantee — and both paths now report how many tag-bearing lines reached the capture. That
count separates the two possible causes: above zero means the stream delivers such records and the
emitter or nonce is at fault; zero means nothing from that predicate clause ever arrived and the
mechanism needs replacing rather than tuning. A failed probe never fails the job, and cratestack#718's
log-store fallback still covers a marker the live capture misses.

Part of cratestack#704, which stays open.

### `@computed` — resolver-backed response-time fields, replacing `@custom` (`docs/design/computed-fields.md`)

A schema author can now declare a field that is derived at response time by hand-written Rust rather
than stored — a signed `proxyUrl` on an `Image`, computed while the framework composes the response:

```
model Image {
  id Int @id
  storageKey String
  proxyUrl String @computed
}

type Thumbnail {
  url String @computed(params: ProxyParams?)
}
```

`@computed` (bare) and `@computed(params: <Type>?)` (parameterized — `<Type>` a declared `type`, the
trailing `?` required in v1) are accepted on `type` and `model` fields only; resolvers are invoked on
every model HTTP response (get, list, create, update, delete, relation includes) and on any procedure
output that reaches a computed-bearing `type`/`model`, over both REST and RPC transport.
`include_embedded_schema!` rejects any schema declaring a computed field at macro-expansion time — the
embedded backend has no response-composition boundary to run a resolver in. Model reads gain a
`?computedParams=<url-encoded JSON object>` query parameter (root model only) to pass per-field
resolver arguments — on REST this is the URL query string; on RPC, `RpcListInput` gains a
`computedParams` field (raw JSON-object text, so `serde_json::Value` round-tripping through `/rpc/batch`
can't corrupt an `Option::None` inside a params payload) and `model.<X>.get` gets a new `RpcGetInput`
input type carrying the same field (kept separate from `RpcPkInput`, which `delete` still uses
unmodified, so `delete` never gains a silently-ignored field). Both are additive and
`#[serde(default)]`: an old `{"id": 1}` get frame decodes unchanged and a client that never sets
`computedParams` emits byte-identical frames, so no RPC snapshot-format-version bump was needed.
`/rpc/batch` frames carry per-frame `computedParams` inside each frame's `input`, and in-frame params
are signed by construction (the frame bytes are the canonical request body). RPC `get` has no
`fields`/`include` slot (an intentional scope limit, not a gap — see `docs/design/rpc-transport.md`
§3.1a): it always decodes into the full model type, which can't represent a partial payload.
*(That limit was lifted in 0.8.12 — see above. This paragraph describes 0.8.11 as released; §3.1a now
documents the closed state.)*

**BREAKING:** the generated `router()`, `rpc_router()`, `model_router()`, and `procedure_router()`
functions gain a new `resolvers` parameter: `router(db, registry, resolvers, codec, auth_provider,
body_limit_bytes)`. Pass `()` for any schema with no computed fields — a generated
`impl ComputedFieldResolver for ()` covers that case with no extra caller-side wiring.

**BREAKING:** `@custom` is removed. It generated a `CustomFieldResolver` trait that nothing ever
invoked (the field stayed a plain struct member the caller had to fill by hand) — `@computed` replaces
it with a trait the framework actually calls. A schema still carrying `@custom` now fails to parse,
pointing at `@computed` as the replacement.

Downstream generators: `cratestack-migrate` excludes computed fields from DDL/diff; the wiremock
generator fabricates them like ordinary response fields; the LSP adds `@computed` to attribute
completion. All three generated clients (Rust, Dart, TypeScript) emit computed fields in response
classes only (excluded from create/update inputs, filters, and sorts) and, over both REST and RPC, a
**typed** per-model `<Model>ComputedParams` surface on `get`/`list`, gated the same way in every
language: offered only when the model has at least one *parameterized* `@computed(params: <Type>?)`
field, never for a bare-`@computed`-only model. Rust's `<Model>ComputedParams` struct
(`include_client_schema!` and the server's own embedded self-client) is new — there was no
`computedParams` surface at all before this feature.

**BREAKING vs. `main`:** Dart's and TypeScript's `computedParams` parameters were already present as
untyped v1 escape hatches and are now typed, which is a breaking shape change for existing callers.
Dart's untyped `Map<String, Object?>?` parameter is now a generated `<Model>ComputedParams` class
(const constructor, one declared-type field per parameterized computed field, `toWire()`, value
`==`/`hashCode` for riverpod family-provider cache safety). TypeScript's untyped
`Record<string, unknown>` is now a generic `CratestackFetchQuery<TComputedParams = never>` /
`CratestackRpcListQuery<TComputedParams = never>`, with a generated `<Model>ComputedParams` interface
substituted in on a gated model and `never` (unassignable, `tsc`-enforced) everywhere else.

TypeScript's swr RPC `get` cache keys now incorporate `computedParams` too, fixing a collision where
two reads of the same id with different resolver params shared one cache entry; known pre-existing
limitation, unchanged by this fix: `update`/`delete` invalidation still only targets the params-less
`get` cache key (mirrors REST's own `get`-invalidation behavior, which has never threaded
`computedParams` through either).

Two bugs surfaced and fixed alongside this feature: the parser silently dropped a
parenthesized/bracketed attribute-argument group separated from its attribute by whitespace — so
`@computed (params: ProxyParams?)` parsed as bare `@computed` with no diagnostic — and now raises a
spanned parse error naming the attribute instead. And the server's own embedded self/peer-calling
client used to decode model and procedure responses into the server-side struct shape (computed fields
excluded by design), so a server calling its own or a peer's API silently lost every resolved computed
value; it now decodes computed-bearing responses into a dedicated wire-shape struct set instead, so
computed fields are visible there too.

### `just cbor-example-verify-ios` no longer fails when the live log capture drops the marker

Marker detection depended on a **live** `log stream` subscription having been listening at the moment
the app printed. It now falls back to `log show` — a retrospective query against the log store, which
does not care whether anything was subscribed — before declaring a failure.

This is the mechanism cratestack#704 points at. In job `97199199670` every one of the 13 captured
lines maps to the last ~15% of a normal launch (`nw_activity` at line 899 of 1069 in a healthy
capture, `BSBlockSentinel:FBSScene` at 911, `KeyboardArbiter` at 927): the tail of a launch with none
of the ~900 lines before it, which is the shape of a subscription that started delivering late, not of
an app that failed to start. A recovered marker still has to pass the payload check, and the run says
loudly that the live capture missed it — a flake that stops failing without being counted is
indistinguishable from one that was fixed.

The `--console-pty` channel could never have covered this. Flutter's `print` does not reach fd 1: it
goes through `Logger_PrintString` → `UIDartState::LogMessage` → `syslog(LOG_ALERT)` into the unified
log, while the branch of that function named "Stdout" emits a VM-service event for DevTools. Verified
on a real simulator with a probe printing the same string four ways — `print` reached the unified log
only, `stdout.writeln`/`stderr.writeln` reached the pty only. The two "independent" channels were
never independent for this marker.

The query excludes the `log` process, which is not cosmetic: `log show` logs its own invocation
including its command line, and the command line contains the marker, so the query matches itself.
Without the exclusion, a run where the app printed nothing would recover that self-match, fail the
payload check, and report a "genuine round-trip failure" about an app that never printed at all.

The `--console-pty` capture is no longer searched for the marker. It is still captured and still
printed on failure — it carries native `NSLog`, dyld and crash output, and anything the app writes to
stderr on its way down, none of which the unified log shows — but it is labelled as diagnostics, and
the recipe no longer implies a marker could appear there. The comment claiming two independent
channels "so the marker is found if EITHER works" is corrected in place: that claim is what made the
cratestack#704 failure read as "the app printed nothing" on the strength of the marker being absent
from "both".

### The `cratestack_cbor` example's verification marker no longer depends on a widget building

Every headless verification of that example — `just cbor-example-verify` and its `-android`,
`-windows`, `-macos`, `-ios` siblings — greps process or console output for a marker the app prints.
That marker was produced by a round trip hanging off `late final _future = runRoundTrip()` on a
`State` object whose only read was inside `build()`, making the assertion everything downstream
depends on a side effect of the app constructing its widget tree.

It now starts in `main()`, before `runApp`, and the widget is handed the already-running future.

Scope, stated precisely: `runApp` schedules `attachRootWidget` on a bare `Timer.run` and
`attachToBuildOwner` inflates the tree synchronously, so the old code ran one event-loop turn after
`runApp` — no frame and no platform scene required. This change removes a dependency on the widget
tree building, **not** on rendering. It is not a fix for cratestack#704, which stays open: on iOS the
engine is launched from `FlutterViewController.viewDidLoad`, upstream of any Dart code, in both the
old and new shape.

Also in `just cbor-example-verify-ios`: the failure path printed `--- device state ---` and `--- is
the app installed? ---` twice (cratestack#705 added a second copy rather than moving the first), and a
passing run now reports what it previously kept to itself — the poll margin, the install duration and
launch time, and how much the app actually logged (capture bytes plus Runner-attributed line count).

That last pair is the point. A green iOS job used to print one tick and nothing else, with 281 seconds
of silence before it (job 97215919059), so a failure had no healthy run to be compared against: when
job 97199199670 captured 2335 bytes holding 13 Runner-attributed lines and then went quiet for 94
seconds, nothing on record said whether 13 was low, normal or high for this app. The same two summary
lines are now printed on both the passing and failing paths, in the same order, so the two can be
diffed directly. They also settle a question that had to be reconstructed by hand from GitHub's line
timestamps: that failing run's install took 111s, *less* than the green run's, so install contention
alone does not predict the flake.

### `just cbor-example-verify` now runs the example's `flutter test`

`dart-packages/cratestack_cbor/example/test/widget_test.dart` existed but ran nowhere in CI and failed
on a clean checkout with `Unsupported operation: Isolate.resolvePackageUriSync` — `flutter test`'s test
VM does not support the synchronous package-URI resolution the native backend's dev-mode fallback
tries when no built app bundle exists yet at that point in the recipe. The pre-existing
`CRATESTACK_CBOR_NATIVE_LIB` override (checked before either resolution strategy) sidesteps this
entirely by pointing straight at the vendored Linux blob, so the recipe now runs the test with that set
rather than leaving it permanently unexercised.

Investigated for cratestack#704 but out of scope for that issue: it does not address the iOS flake.
No test on this repo's Linux-only toolchain could be made to discriminate that failure mode — see
cratestack#715 for the attempts and why they were discarded rather than shipped green.

### The changelog seeder writes its own "no functional changes" no-op for Dart packages (cratestack#713)

Three of the last four `cratestack_cbor` releases needed a hand-written, byte-identical two-line entry
in `dart-packages/cratestack_cbor/CHANGELOG.md` — `changelog-seed.sh` correctly fell back to its
placeholder (nothing under that package's own `## Unreleased` to carry forward), the
`changelog (no unedited seeds)` gate correctly failed on the release PR, and a human rewrote it into
the same wording every time. The seeder wasn't wrong; for this package "nothing to carry" is the normal
case, not the rare one.

`changelog-seed.sh` now writes the standard wording itself — `- No functional changes. Version kept in
lockstep with the CrateStack workspace, which every published CrateStack artifact shares.` — instead of
the marker+commit-list placeholder, whenever a declared package's no-op scope (`.ci/changelog-files.sh`'s
new `CHANGELOG_NOOP_SCOPES`) has zero non-bump commits since the last release tag. No manual edit is
needed, and the gate passes without a human ever touching the file.

The scope checked for `cratestack_cbor` is deliberately **not** just `dart-packages/cratestack_cbor/`.
That package vendors prebuilt binaries built at release time from Rust crates that live outside its own
directory (`crates/cratestack-client-flutter`, `crates/cratestack-cbor-wasm`) — and v0.8.6 is the
load-bearing proof that scoping to the package directory alone is unsafe: `crates/cratestack-codec-cbor`
(depended on directly by both vendoring crates) carried a real CBOR-encoding fix (cratestack#675) in
that release's commit range, confirmed shipped in its vendored binaries (`git merge-base
--is-ancestor` says the fix commit is an ancestor of the `v0.8.6` tag), while
`dart-packages/cratestack_cbor/` itself carried zero commits in that same range. What `v0.8.6` actually
shipped to pub.dev was the raw, unedited seed placeholder — TODO marker and all — because `main` had no
required status checks to block the merge; the "No functional changes" wording seen for that section
today was written afterward, in cratestack#687, using exactly the directory-only proxy this scope
replaces, and per the finding above that retroactive claim is itself wrong. The declared scope now also
covers `crates/cratestack-client-flutter`, `crates/cratestack-cbor-wasm`, and
`crates/cratestack-codec-cbor` — verified against all four of the last four releases' real history,
including the v0.8.6 case, which the widened scope now correctly flags as needing a real entry rather
than auto-filling one.

`dart-packages/cratestack_annotations` and `dart-packages/cratestack_builder` are covered too, scoped to
their own directory each — checked, not assumed: `release-cli.yml`'s publish jobs for both are pure
`dart pub publish` from each package's own checkout with no build step and nothing vendored, and neither
directory contains any binary artifact, so unlike `cratestack_cbor` their own directory is the complete
scope. Both have genuine non-bump history in-directory too (cratestack#699, cratestack#710), so the
inverse (placeholder still fires) matters for them exactly as much as it does for `cratestack_cbor`.

A package that genuinely changed is still caught: any non-bump commit anywhere in a declared scope still
writes the ordinary placeholder, and the gate still fails until a human writes prose — unchanged, and
covered by a decisive test (`.ci/changelog-seed-tests.sh` Test 28) that seeds a range with a real change
reaching the scope only through one of the extra directories, never the package's own, and asserts the
gate still goes red. The root `CHANGELOG.md` is unaffected — it's named in the new
`CHANGELOG_NOOP_EXEMPT` list rather than given a scope, and always takes the existing "carry forward
`## Unreleased` prose" path.

`changelog-seed.sh` now also refuses to run (before writing anything) if any file declared in
`CHANGELOG_FILES_DEFAULT` has neither a `CHANGELOG_NOOP_SCOPES` entry nor a `CHANGELOG_NOOP_EXEMPT` name
— the coverage gap that silently affected `cratestack_annotations` and `cratestack_builder` after they
were added to the declared set in cratestack#714 (no failure, just no benefit from this mechanism until
someone noticed). Proven by a decisive test (Test 31) that adds an uncovered fourth fixture file, confirms
the guard refuses and names it, then confirms the same declaration with the gap closed does not.

## 0.8.10 (2026-08-23)

### `just bump` no longer silently skips a Dart package that has drifted

The bump's `dart-packages/*/pubspec.yaml` rewrite was anchored to the *old* workspace version, so it
only touched a package whose version already matched. Any package that had diverged was skipped
without a word — and skipped again on every later bump, because the thing that was broken was the
match itself.

That is what broke the 0.8.9 release. `cratestack_annotations` and `cratestack_builder` were
deliberately at 0.8.8 while the workspace was 0.8.7 (they needed an annotation-surface release of
their own), so the 0.8.7 → 0.8.9 bump matched only `cratestack_cbor` and left the other two behind.
pub.dev's automated publishing rejects a tag that disagrees with the pubspec:

```
this token has 'refs/tags/v0.8.9' ref for which publishing is not allowed.
Expected tag 'v0.8.8'.
```

crates.io and npm had already published by that point, so the release was half-out and 0.8.9 could
not be re-cut.

The rewrite is now unconditional, and a post-condition asserts every `dart-packages/*/pubspec.yaml`
ended at the new version, failing the bump loudly if one did not. A failed bump costs a re-run; a
silent skip costs a burned version.

`cratestack_annotations` and `cratestack_builder` are brought back to the workspace version here.
`cratestack_builder`'s `cratestack_annotations: ^0.8.8` constraint is deliberately untouched — for
`0.x` releases pub's caret already spans the whole `0.8.x` series, and that floor states an API
requirement (the first release carrying `touchFlagFields`/`nonDefaultingListFields`), not a version
relationship.

## 0.8.9 (2026-08-23)

### `changelog-seed-tests.sh` Test 5 now exercises a self-contained git fixture instead of the ambient repo's tags/HEAD (#670)

Test 5 asserted "at least one `#### ` conventional-commit type grouping appears in the seed" against
`changelog-seed.sh`'s real, ambient `git log "${last_tag}..HEAD"` range — so what it actually measured
depended entirely on the checkout it ran in. Locally, on a full clone with `HEAD` exactly at the newest
release tag (immediately after a release-bump merge), that range is empty, so the assertion went red. In
CI, `actions/checkout`'s default shallow, tagless clone finds no tags at all, so `last_tag` resolves empty
and `range` silently degrades to plain `HEAD` — the assertion passed against a one-commit log for a reason
that had nothing to do with the range logic being correct, and would have kept passing even if that logic
were completely broken. `.github/workflows/prepare-release.yml` deliberately checks out with
`fetch-depth: 0` because the production seeder genuinely depends on the tag-range computation being right;
this test is what is supposed to guard it, and in CI it guarded nothing.

Test 5 now builds a disposable git repository of its own — a known commit before a known `v*` tag, and
known commits after it — and points `changelog-seed.sh`'s git calls at that fixture via
`GIT_DIR`/`GIT_WORK_TREE` (the script always `cd`s to the real project root itself, so the existing
`CHANGELOG_FILE` sandbox seam alone can't relocate which repository `git log`/`git tag`/`git rev-parse`
read from). The decisive assertion is negative: a commit made *before* the fixture's tag must not appear
in the seed, which is what actually exercises the `last_tag`/range computation rather than merely "some
grouping appeared." The test now passes deterministically regardless of the ambient repo's tags, history,
clone depth, or `HEAD` position, and fails if the range computation regresses.

### `` ```ignore `` doctest fences converted to `` ```text ``; `tests-ignored-report`'s doctest blind spot documented and guarded (#683)

On edition-2024 crates, `cargo test --doc -- --ignored` merges doctests and reports every
`` ```ignore ``-fenced block as passing **without compiling it**, so `test-ci-ignored-report`
(and the non-blocking `tests-ignored-report` CI job that runs it) was structurally blind to
anything fenced `` ```ignore ``. #683 proposed forcing `--merge-doctests=no` to make them
actually compile; that was rejected after triage — every `` ```ignore `` doctest in `crates/`
(10 of them, across `cratestack-sql`, `cratestack-pg`'s test suite, `cratestack-api`,
`cratestack-core`, `cratestack-axum` x2, `cratestack-auth` x2, and `cratestack-client`) turned
out to be illustrative pseudocode never meant to compile — elided struct bodies, free variables
with no scope, a JSON environment-variable value, a reference to a schema file that doesn't
exist. Forcing compilation would make the job permanently red for zero real defects.

Instead, every one of those 10 is now fenced `` ```text `` — rustdoc never schedules a `text`
block as a doctest under any flag or merge mode, so the ignored-sweep has nothing left to be
blind about for them. This generalizes #611's fix (`8fb373d`) for the single macro-generated
`invoke_with_db` example to every hand-written one. One `` ```ignore `` fence remains, in
`cratestack-rusqlite/src/opfs.rs`: it is genuine, would-compile Rust, but only under
`--target wasm32-unknown-unknown`, which no doctest sweep in this repo's CI runs against — a
real gap, tracked rather than silently converted or force-fixed.

`.ci/ignore-doctest-fence-check.sh` (`just verify-ignore-doctest-fences`, wired as CI's
`ignore-doctest-fence` job) is the regression guard: a newly reintroduced `` ```ignore `` fence
around illustrative content fails the check, with an explicit, maintained exception list for
the one documented real-but-skipped case.

### `cratestack-client-rust`'s RPC batch client silently dropped explicit nullable-column clears (#677)

`BatchableCall::new` (the constructor every macro-generated batched CRUD/procedure call goes through)
stripped `null`-valued object entries out of the input before handing it to the codec, recursing into
nested objects. That strip was a workaround for a CBOR mis-encoding bug fixed at the root by #657/#675
(`CborCodec::encode` now sets `serialize_unit_as_null`, so `serde_json::Value::Null` correctly encodes
as RFC 8949 CBOR null `0xf6` instead of the empty-array marker `0x80`).

While the strip remained, it recursed into a batched `model.<Model>.update`'s nested `patch` object and
removed an explicit `null` there exactly like an untouched field — indistinguishable from "the caller
never mentioned this field" by the time the server decoded it. Since absent means "leave the column
alone" and explicit null means "clear it" for nullable-column patch inputs, **a batched update that
explicitly cleared a nullable column silently left it unchanged**, with no error surfaced anywhere.
Non-batched (`.await`ed) RPC calls and the REST client were never affected — only calls queued via
`.queue(&mut batch)` went through this code path.

The strip is removed; the Rust batch client now puts explicit `null` on the wire as CBOR null (`0xf6`),
matching every other client (Dart, TypeScript, the server's own encoder) and the root-cause codec fix.
An untouched field continues to stay off the wire entirely (`skip_serializing_if`, #663) — that contract
is unaffected and is covered by a decode-level regression test asserting on raw encoded bytes, not
decoded values, decisive against a re-introduced strip.

### `transport grpc`/`@pb` rejection messages and docs now say 0.8.5, not v0.9 (#654)

Protobuf/gRPC removal (#655) was planned as a v0.9 breaking change and every reference said so, but it
actually shipped in 0.8.5 — there was never a v0.9 release, and the workspace has since moved past
0.8.7. A schema author on a current release who writes `transport grpc` or `@pb(N)` was told the
feature "was removed in v0.9", a version that does not exist.

The two user-facing parser error strings (`transport grpc` rejection, `@pb` field-attribute rejection)
now name 0.8.5, along with the tests that pin them and the internal comments/design docs that stated
the same wrong version as fact. ADR 0017 (the removal decision itself) keeps its original "effective
v0.9" decision-time wording intact, with a short dated correction note added under Status pointing at
the real 0.8.5 release — the decision record isn't rewritten, just annotated.

### `generate-dart` defaults to the native `cratestack_cbor` codec; `--native-cbor` is replaced by `--no-native-cbor` — breaking (cratestack#563 follow-up)

`cratestack_cbor` 0.8.7 is published on pub.dev with Windows, macOS and iOS support verified there, so
the two reasons the codec choice was opt-in — a platform-support gap, and the published package lagging
the repo — are both closed. Linux arm64 is the one remaining unsupported target.

`generate-dart`'s `--native-cbor` flag is **removed**, not merely defaulted differently: a bare
`bool` flag cannot express "on by default", so the flag is replaced by `--no-native-cbor`, which
defaults to off (native on). **Any existing `--native-cbor` invocation — CLI, script, or CI job — is
now an unknown-argument error**, not a no-op; update call sites to drop the flag (native is now the
default) or, for Linux arm64 / any consumer that wants the dependency-free pure-Dart codec, to pass
`--no-native-cbor` instead. `DartGeneratorConfig::DEFAULT_NATIVE_CBOR` (the library-level default for
callers who construct `DartGeneratorConfig` directly rather than going through the CLI) flips from
`false` to `true` for the same reason.

Every other emitted file is unaffected — this only changes which of `pubspec.yaml`'s CBOR dependency
and `lib/src/runtime.dart`'s codec import a freshly generated (or regenerated, unflagged) client picks
by default.

## 0.8.7 (2026-08-23)

### `changelog-seed.sh` re-seeds a fresh `## Unreleased` heading after every release (#688)

`changelog-seed.sh`'s conversion branch turned `## Unreleased` into the new dated `## X.Y.Z (date)`
section without leaving a fresh, empty `## Unreleased` behind. Every release therefore reset the file
to a state with no obvious place for the next contributor to file an entry, and three PRs in one day
(#672, #680, #686) ended up misfiled under an already-released section as a result — which in turn
meant the following bump found nothing under `## Unreleased` and fell through to the placeholder-seed
fallback, merged unedited into v0.8.6.

The seed script now emits a fresh, empty `## Unreleased` heading immediately above the newest dated
section on all three paths (prose present, present-but-empty, absent entirely), for every changelog in
`.ci/changelog-files.sh`, not just the root one. See `CONTRIBUTING.md` for the contributor-facing
convention this cements.

### Field-level `@allow`/`@deny` is rejected at parse time — breaking (#679)

A field-level `@allow(...)` parsed, reported `schema OK`, was retained in the IR, and was then read by
nothing. It is an annotation that reads as access control and enforces none: the field reached every
caller the model-level read policy admitted, exactly as if the annotation were absent.

It now fails to parse, on all five field-bearing declaration kinds — `model`, `view`, `mixin`, `type`
and the `auth` block — naming the offending field and pointing at what does work: model/view-level
`@@allow`/`@@deny` for row visibility, `@readonly` to keep a field out of generated inputs, and
`@server_only` to keep it out of client responses.

Breaking for any schema currently carrying one, though only in the sense that a line which never did
anything now says so. Procedure-level `@allow`/`@deny` and model/view-level `@@allow`/`@@deny` are
untouched — this targets the field-position, single-`@` case only.

This is half of #679. The other half — that unknown field attributes are accepted generally, so a
misspelled `@raedonly` silently drops `@readonly` and leaves a field writable — is deliberately not
addressed, because catching it needs the generic unknown-attribute pass that
`validate/removed_attributes.rs` documents as an intentional non-choice. #679 stays open for it.

### `cratestack_cbor` gains macOS, Windows and iOS (#563, via #685 and #690)

The pub.dev package shipped Linux x64, web and Android; it now also ships **macOS** (arm64 + x86_64
as one universal xcframework), **Windows** x64, and **iOS** (device `ios-arm64` plus a universal
simulator slice). Every one of them is a prebuilt vendored artifact — the maintainer decision that no
consumer needs a Rust toolchain or a network fetch at build time still holds, and no consumer build
invokes cargo or cargokit. CI builds a real app on each platform, asserts the artifact is inside the
built bundle, and runs the binary: the same CBOR fixture now round-trips byte-identically on six
targets. iOS and Linux arm64 were the remaining gap; only Linux arm64 is left.

The macOS artifact ships **zipped**, and that is load-bearing rather than a packaging preference.
`dart pub publish` dereferences symlinks when it builds its archive, and a macOS framework is a
versioned bundle whose three symlinks are structural — so shipping the directory delivered a
framework that failed `codesign` outright, taking a consumer's `flutter build macos` down with
`Command CodeSign failed with a nonzero exit code`. That was measured on real hardware, not inferred,
and no symlink-free layout avoids it (each alternative fails elsewhere: `bundle format is ambiguous`,
`unsealed contents present in the root directory`, `did not contain an Info.plist`, `does not use
shallow bundles`). So `just cbor-vendor-macos` also emits an `.xcframework.zip`, the package's
`.pubignore` keeps the unpacked directory out of the archive, and the podspec's `prepare_command`
unpacks it at pod-install time. No broken artifact was ever published — the defect was found and
fixed before any release carried macOS at all.

iOS needs none of that: shallow bundles have no symlinks to lose, so it ships unpacked. That is
asserted rather than assumed — `just cbor-vendor-ios` counts symlinks and fails loudly, naming the
macOS zip mechanism as the remedy, if the assumption ever breaks.

The verification recipes now exercise the **published** shape, not the built one:
`just cbor-example-verify-macos` deletes the unpacked xcframework before building, forcing
`prepare_command` to reconstruct it. The original defect passed a fully green CI run precisely
because nothing tested what a consumer actually receives.


## 0.8.6 (2026-08-21)

### `cratestack_annotations` + `cratestack_builder` Dart packages (#668, phase 1)

Two new hand-written Dart packages, groundwork for moving builder emission out of the Rust generator
and into the Dart ecosystem. Nothing generated changes yet — no `.cstack` schema, generated client,
or example is affected, and the Rust generator still emits builder classes inline.

`cratestack_annotations` carries `@CratestackBuilder` and has **no dependencies at all**.
`cratestack_builder` is the `source_gen`/`build_runner` generator that turns an annotated class into
a `part '<file>.builder.dart'`, and is a **dev** dependency. The split is deliberate: a generated
client lists the annotation package under `dependencies:`, and pub resolves a package's own
dependencies transitively into the consumer's graph — folding the two together would put `analyzer`,
`build` and `source_gen` into the runtime graph of every Flutter app consuming a generated client.
Same split as `json_annotation`/`json_serializable`.

Emitted builders match today's inline ones: required-field `StateError` (with required-ness read from
`isRequiredNamed`, so a required *nullable* field is still enforced), the `build` -> `setBuild` shim,
a copy-not-mutate `add{Field}` append setter, and no static `Class.builder()` factory.

`@CratestackBuilder(listDefaults: false)` is the one piece of information the generator cannot derive
for itself. A projection model's list field and a patch input's list field emit byte-identical Dart,
yet must build differently — `[]` versus `null` — so the distinction has to be supplied by whoever
applies the annotation. Inferring it from nullability, the obvious shortcut, produces builders that
are self-consistent and quietly disagree with the schema.

`cratestack_builder` pins `analyzer >=12.0.0 <13.0.0`. The upper bound is load-bearing rather than
defensive: under the riverpod preset this builder will share a `build_runner` pass with
`riverpod_generator`, whose own constraint is `analyzer ^12.0.0`, and allowing 13.x makes `pub get`
fail there before codegen is reached.

Verified on Dart 3.12.1 and 3.13.1 — testing a single SDK is exactly what let the previously
evaluated `lean_builder` through (it passes on 3.12.1 and dies on 3.13.1; see
https://github.com/Milad-Akarie/lean_builder/issues/25).

Three follow-ups landed alongside: both packages were brought into version lockstep with the rest of
the workspace (#674), `cratestack_builder` now resolves against the published `cratestack_annotations`
rather than a path dependency (#678), and the release workflow publishes both to pub.dev on tag push
(#682).

### Untouched update-input fields no longer reach the wire, at any arity — breaking for Dart consumers (#663)

An update input built without touching a field used to serialize that field as an explicit `null` for
`Required`-arity (non-nullable-column) fields, because only the `Optional` arity carried
`skip_serializing_if`. A server cannot distinguish that from a deliberate write, so an untouched field
silently clobbered its column. `PATCH {"name": "x"}` against a model with a second non-nullable field
wrote `null` over it.

Both clients now omit an untouched field at every arity. The Rust side gains the missing
`TypeArity::Required` arm in `struct_only.rs`.

**Dart consumers: the generated API changed.** Dart data classes are flat, with no analogue of Rust's
`Option<Option<T>>`, so a nullable-column patch field now carries a sibling boolean —
`weight` gains `weightIsSet` as a constructor parameter, public field, and builder flag. `false`
means untouched (omitted), `true` with a null value means an explicit clear (serialized as `null`),
and a non-null value is always sent. Existing named-argument call sites still compile, since the new
parameter is optional with a default.

The explicit-clear guarantee from 0.7.x is unchanged: clearing a nullable column still puts `null`
on the wire, verified at the raw CBOR byte level rather than through decoded values.

A schema that declares both a nullable `foo` and a field literally named `fooIsSet` would generate
uncompilable Dart, so that collision is now rejected at parse time with a specific error, alongside
the existing `build`/`set_build` and `add_{field}` guards. A schema with `fooIsSet` and no nullable
`foo` still parses.

TypeScript is unaffected — its plain object-literal model never had this bug.

### `POST /rpc/batch` encodes `null` as CBOR null, not an empty array — wire-format change (#657)

Every `null` crossing `/rpc/batch` was silently corrupted into the CBOR empty-array marker (`0x80`)
instead of RFC 8949 null (`0xf6`), in both directions and for every type, whenever the CBOR codec was
in use. A server decoding the corresponding `Option<T>` failed with "expected text, got array".

The cause is that batch envelope frames are deliberately opaque `serde_json::Value`, and
`serde_json::Value::Null` serializes through `serialize_unit()` rather than `serialize_none()` —
which `minicbor-serde` encoded as an empty array. `CborCodec::encode` now enables
`serialize_unit_as_null`, fixing every shape at once rather than per-call-site.

Bytes on this path change. Decoders were never the broken half — `0xf6` always decoded correctly
across the Rust, napi, wasm and JS paths — so old-client/new-server and new-client/old-server both
remain safe. `cratestack-client-rust`'s batch path still strips nulls before the codec, a workaround
predating this fix, so the Rust batch client does not yet exercise the corrected encoding; removing
that strip is tracked in #677.

### Read policies can compare a required enum field against a literal variant (#666)

`@@allow`/`@@deny` literal comparisons were limited to required `Boolean`, `Int` and `String` fields,
so a model discriminated by an enum column — the common shape where a table mixes public and
sensitive rows — could not express its own visibility rule declaratively. The two workarounds were a
parallel boolean discriminator that can drift out of sync, or moving the rule into hand-written Rust
and giving up the generic CRUD surface entirely.

A required enum field can now appear in a literal comparison on both model and view descriptors. The
variant name is validated against the declared enum and lowers to the existing `PolicyLiteral::String`
(enum columns are stored as `TEXT`). Optional- and list-arity enum fields are rejected with a specific
error rather than mis-compiling.

`in` against a set of variants is not implemented; `purpose == a || purpose == b` expresses the same
policy through the existing `Or` path. Field-level `@allow` remains a no-op — see #679.

### Typed TypeScript clients can read `ETag` and send `If-Match` (#610)

Generated TypeScript model methods gained `getWithResponse`, returning both the decoded value and the
`Response` so callers can read `ETag`, plus an optional `ifMatch` on `update` and `delete`. Previously
the runtime's `request()` discarded the `Response`, making the ETag unreachable from generated code
even though the server had been emitting it since 0.7.x.

Additive: `ifMatch` is an optional field on the existing options object, not a positional parameter,
so existing call sites keep compiling. Both the default and `--swr` presets are covered, and the swr
variant routes through the same decimal revival as its `get`, so a `Decimal` field comes back as a
`Decimal` rather than a string.

REST transport only. RPC has no per-route `If-Match` concept, and the generated README documents the
round trip only for REST schemas that actually declare a `@version` model.

### Release changelog seeding covers every declared changelog (#650)

`prepare-release.yml` seeded and verified only the root `CHANGELOG.md`, so the Dart package changelog
was silently skipped — a release could ship with it unseeded and no gate would notice. Both files are
now declared in one list, `.ci/changelog-files.sh`, consumed by the seed script, the check script and
the workflow, so the three cannot drift apart.

The workflow also now stages both files. Previously the seed wrote the second changelog and the commit
step never added it, which would have left the fix inert in production while every local test passed.
An empty or renamed declared set is rejected with a named error in all three consumers instead of
passing vacuously.

### `invoke_with_db`'s generated doc example can no longer be force-compiled (#611)

The illustrative example in every procedure's generated `invoke_with_db` doc comment was fenced
```` ```ignore ````. That is correct for plain `cargo test`, which skips it — but `cargo test --
--ignored` force-runs doctests in the ignored bucket, and this example was never meant to compile:
it references a `procedures::` module, free `db`/`registry` variables and an `await` outside an async
context. Any consumer whose CI runs `-- --ignored` in the crate hosting `include_server_schema!` got
one hard failure per procedure, unfixable from their side because the failing code is generated. One
downstream project worked around it with `[lib] doctest = false`.

The example is now fenced ```` ```text ````. Rustdoc only schedules a fenced block as a doctest when
it believes the block is Rust, so a `text` block is never a candidate in any mode and no flag can
force it. The example still renders verbatim.

Note the symptom was edition-dependent, which is worth knowing if you tried to reproduce it and
could not. On edition 2024 with merged doctests — the default on recent toolchains — `--ignored`
doctests are reported as passing *without being compiled at all*, so the failure never surfaced.
Edition 2021 consumers, including the original reporter, did hit it. The fix does not depend on
which mode is active.


## 0.8.5 (2026-08-21)

### Protobuf/gRPC support removed — breaking (ADR 0017)

`transport grpc` — the third transport a `.cstack` schema could declare, generating
`.proto` messages with a field-number lockfile, a tonic service, and Rust/Dart/
TypeScript(gRPC-Web) clients — is gone. The maintainer decided on 2026-08-13 to drop the
surface entirely rather than continue investing in it: it competed directly with REST and
RPC, the two transports every other part of the framework (policy, idempotency, rate
limiting, audit, the RPC batch envelope) is designed and tested against, while requiring
its own router construction, its own client codegen per language, and its own
presence-based route-suppression logic that turned out not to even solve its own
motivating case (see `docs/design/route-suppression.md` spike's §1, and its 2026-08-18
re-scoping to REST/RPC/clients only — the file itself was not deleted, only narrowed).

Removed: the `cratestack-grpc` and `cratestack-proto` crates; the `grpc` Cargo feature
from `cratestack-pg`, `cratestack-client-rust`, and `cratestack-macros`; three codegen
directories inside `cratestack-macros` (`include/server/grpc/`, `include/grpc_pb/`,
`include/client/grpc/`); the grpc-specific client generator modules in
`cratestack-client-dart` and `cratestack-client-typescript`, and the grpc-specific
runtime module (`src/grpc/`, the hand-written `tonic` client SDK) in
`cratestack-client-rust`; the `transport grpc` schema keyword; the `@pb(N)`
field-number attribute; the `generate-proto` CLI subcommand; `examples/grpc-widgets/`;
and `docs/design/protobuf.md` (the feature's design document, 566 lines) and
`docs/design/grpc-codegen-deduplication.md` (an unimplemented proposal for the removed
surface, now moot).

Also removed, all breaking for consumers of the published crates: the
`cratestack_axum::bridge_grpc_response` re-export (`cratestack-axum/src/rpc/mod.rs`);
the `TransportStyle::Grpc` enum variant in `cratestack-core` (breaking for any
exhaustive `match` over `TransportStyle`); and the `cratestack_client_rust::grpc` module
(feature-gated on `grpc`, off by default).

A schema that declares `transport grpc` or uses `@pb(N)` no longer parses. There is no
compatibility shim and no deprecation window, matching this framework's pre-1.0 lockstep
versioning — the same reasoning `docs/design/route-suppression.md` §5 applies to a
smaller-scoped removal. REST and RPC are unaffected: nothing in this change touches
either transport's grammar, dispatch, or generated clients. See
`docs/adr/0017-remove-grpc-protobuf.md` for the full decision record, including what it
supersedes and the alternatives considered (feature-flagging it off by default; a
deprecation cycle; narrowing scope instead of removing it — all rejected on the same
"fixed cost, not variable cost" ground).

### Typestate builders on every generated struct-shaped type — Rust and Dart, TypeScript excluded

Every struct-shaped type `include_*_schema!` emits now gets a companion builder alongside it: a
model struct, `Create{Model}Input`, `Update{Model}Input`, `{Model}Where`, `{Model}OrderByClause`,
`{Model}FindManyInput`, `view` structs, `type` structs, and per-procedure `Args` all do. Rust reaches
it as `{Type}::builder()`, on both the server and generated client; Dart reaches it as
`{Type}Builder()`. TypeScript is deliberately not covered by this change.

In Rust the builder is a typestate: each required field claims one type parameter, starting at a
`cratestack_core::builder::Unset` marker and flipping to `Set` the moment its setter is called, and
`build()` is only defined on the builder instantiation where every required field's parameter is
`Set`. Forgetting a field is therefore a compile error ("no method named `build` found for struct
`...Builder<Set, Unset>`"), not a `Result` the caller has to remember to check. `Option<T>` and
`Vec<T>` fields — the two shapes whose `Default` already means "the caller said nothing" — get no
type parameter at all, so an all-optional type like `{Model}Where` ends up with a plain, non-generic
builder. The value holder behind the setters is an anonymous tuple rather than a named
`{Type}BuilderFields` struct, specifically so it claims no identifier of its own in the generated
module — one fewer name a schema could ever collide with. On an update input, a setter's parameter
type is the field's type with one `Option` layer peeled off, so the outer `Option` becomes "did the
caller touch this field": `.title("x")` sets the column, `.email(None)` clears a nullable one, and a
field nobody called the setter for stays absent from the wire, exactly like today's struct-literal
update inputs.

Dart's builder is additive only — every existing named constructor and `fromWire` is unchanged, and
nothing is deprecated. Dart has no typestate to borrow, so the required-field check moves to runtime:
`build()` throws a `StateError` naming both the class and the specific field that was never set,
rather than constructing a struct with a bogus default.

**Breaking:** a schema that declares a `type`, `model`, `view`, or `enum` named `{X}Builder`, where
`X` is any name a `model`, `type`, or `view` declaration in that schema causes to be generated — for
a `model M` that means `M`, `Create{M}Input`, `Update{M}Input`, `{M}Where`, `{M}OrderByClause`, and
`{M}FindManyInput`, not just `M` itself — is now rejected at parse time and must rename the
colliding declaration. Likewise, a field set (a model's fields, a `type`'s fields, a `view`'s fields,
or a procedure's args) that declares both a `build` field and a `set_build`/`setBuild` field is
rejected: the Rust builder renames a field literally named `build` to a `set_build` setter so the
terminal `build()` method stays callable, and the same collision exists in the Dart setter names.
Both were previously silent — the schema parsed, and the generated code either failed to compile with
an error pointing at macro-expansion output instead of the schema, or (the Dart setter case) quietly
emitted two identically-named setters.

Dart consumers of a model named `Widget` should note that the newly-emitted `class WidgetBuilder` is
ambiguous against Flutter's own `WidgetBuilder` typedef if both are imported unprefixed — resolve
with `import '...' as prefix`. This is one more instance of an existing hazard rather than a new one:
`model Widget` already emitted `class Widget`, which collides with Flutter's own `Widget` the same
way, and callers of generated Dart clients already need to manage that.

### Builder list fields: `[]` default and an append setter, matched across Rust and Dart (#661)

Two follow-on fixes to the typestate/fluent builders added above, both scoped to list-arity
(`Field[]`) fields.

**Breaking (Dart):** an unset list field no longer makes `build()` throw. Dart previously marked
list fields "required" the same as scalars, so e.g. `PostStatusFilterBuilder().build()` threw
`StateError: PostStatusFilterBuilder.statuses is required but was not set` if `.statuses(...)` was
never called. It now builds with `statuses: []`, matching Rust, where an unset list field has always
defaulted to `Vec::new()` (`crates/cratestack-macros/src/builder/fields.rs::is_required` already
returned `false` for `TypeArity::List`). The generated constructor itself is unchanged — this only
affects the builder's own required-field bookkeeping.

**Added:** a `.add_{field}(item)` (Rust) / `.add{Field}(item)` (Dart) append setter next to every
list field's existing bulk setter. The bulk setter is unchanged and still replaces the whole list;
append pushes one element onto whatever is already there (allocating an empty list on first use).
The name is derived mechanically from the field name with no singularization (`children` stays
`add_children`/`addChildren`) — a schema field that would collide with the setter this generates
(e.g. a list field `tags` alongside a field literally named `add_tags`/`addTags`) is now rejected at
parse time with a message naming both fields, the same treatment as the existing `build`/`set_build`
collision check.

Covers every builder that carries a list field: model structs, `Create{Model}Input`,
`Update{Model}Input` (where `.add_{field}` on an untouched patch field implies "touched", same as
the bulk setter), `type` blocks, and per-procedure `Args` (Rust and Dart both — an earlier draft of
this change only wired the append setter into Dart's procedure-args builder).

One deliberate exclusion: a *relation*-valued list on a model class gets no append setter. Rust
builds model builders from `scalar_model_fields`, which drops relation fields outright, so a Dart
`addPosts` there would have no counterpart — reintroducing the very divergence this change removes.
The exclusion is scoped to the model class specifically, not to "any field naming a model": a `type`
block's fields go through `scoped_builder_fields`, which does not filter relations, so a model-typed
list inside a `type` keeps its append setter on both sides. The relation field's *bulk* setter is
untouched — Dart's model class genuinely carries relation fields (it is what included relations
decode into) and its builder mirrors its own constructor.

Note the practical reach of all of the above: a scalar list field is rejected outright on a
database-backed model (there is no SQL bind representation for one yet), so list builders apply to
`type` blocks, procedure arguments, and models in schemas consumed only via
`include_client_schema!`.

Also fixed in passing, surfaced by the same scalar-list-field builder work: a generated `{Model}Where`
struct no longer offers `.contains()`/`.starts_with()` on a `String[]`/`Cuid[]` field — those two
`FieldRef` methods were never implemented for `Vec<String>`, so a schema with a filterable scalar
list field failed to compile. `.equals()`/ordering ops are unaffected.

## 0.8.4 (2026-08-18)

### `/rpc/batch` authenticates the envelope once, not once per frame

A correctly-signed batch request to `POST /rpc/batch` could be rejected even though the identical
signing implementation was accepted on the unary `POST /rpc/{op_id}` route. `rpc_batch_dispatch`
re-entered the same per-op dispatch functions unary calls use, and each of those independently
calls `AuthProvider::authenticate` — but against a *fabricated* per-op identity (`/rpc/<op_id>`
plus that one frame's re-encoded input), never the real `POST /rpc/batch` request with its raw,
untouched body that a batch client actually sends and signs. For any `AuthProvider` whose verdict
is bound to the real request bytes (a body-hash-bound request-signing scheme, say), the fabricated
identity can never match. Independently, re-running `authenticate()` once per frame is also
incompatible with a provider that treats a successful authentication as consuming a single-use
nonce, since one client-issued nonce would be claimed once per frame instead of once per request.

`rpc_batch_dispatch` now authenticates the real envelope — method, `RPC_BATCH_PATH`, and the raw
body it received — exactly once, and threads the resulting `CratestackContext` through every
frame's dispatch via a new `CachedAuthProvider` instead of letting each frame re-derive (and
re-verify) its own. The per-op dispatch functions themselves are unchanged; `rpc_dispatch_inner`
is generic over its `Auth` parameter independently of the router's own, so only the concrete
provider batch dispatch hands them for the lifetime of one HTTP request changes. See
`docs/design/rpc-transport.md` §5 and `crates/cratestack-macros/src/include/server/rpc_module/
batch.rs`'s module doc for the full mechanism.

## 0.8.3 (2026-08-17)

Two fixes, both to things that reported success while doing nothing.

### The pub.dev publish could report success without publishing

`dart pub publish` exits 0 even when authentication fails. On 0.8.2 the release job printed
`Authentication failed!`, uploaded nothing, exited 0, and the run went green — every other channel
had already published irreversibly by then. A green release meant nothing about whether pub.dev
had received the package.

The publish step now asks pub.dev what it actually serves, polling for the documented ten-minute
indexing window, and fails the release if the version never appears. This is deliberately
cause-independent: an expired token, a rejected credential and a silent upload failure all land in
the same check.

The underlying credential failure is fixed too. `dart-lang/setup-dart` now sits immediately before
the publish rather than nine minutes earlier, because the OIDC token it mints is short-lived and
pub.dev was rejecting it as `Invalid JWT token: invalid timestamps` after the intervening Rust and
Android builds. Publishing invokes `$FLUTTER_ROOT/bin/dart` explicitly, since this package declares
`environment.flutter` and a standalone Dart SDK fails version solving outright.

### Riverpod clients emitted imports and a `part` directive for procedures they did not have

The generated `procedures.dart` import and its matching `part` directive were emitted
unconditionally, so a schema with no procedures produced a client referencing a file that was never
written. Both are now gated on actual use.

## 0.8.2 (2026-08-17)

Release-pipeline fixes only. No changes to the framework, the generators or any published API.

Three defects, each of which stopped a real release partway through:

- **`just release` staged only the root `Cargo.lock`**, leaving the five standalone workspace
  lockfiles — the four `examples/` verification workspaces and `crates/cratestack-studio-ui` — at
  the previous version. That turned `main` red on `facade disjointness`, whose job is
  `cargo metadata --locked` in exactly those directories. It now stages every lockfile via a glob,
  so a future standalone workspace is covered without another hand-listed path.
- **The pub.dev publish could hang indefinitely.** With no OIDC credential configured,
  `dart pub publish` falls back to interactive OAuth and waits on a browser redirect that never
  comes; no job in the release workflow set `timeout-minutes`, so it held a runner for GitHub's
  six-hour default. Bounded now, with a diagnostic naming the likely causes.
- **`dart-lang/setup-dart` was missing entirely** from the pub.dev job. It is the step that creates
  and configures the OIDC token — `permissions: id-token: write` only grants the ability to mint
  one. Without it, authentication could never succeed.

## 0.8.1 (2026-08-16)

The `cratestack_cbor` pub.dev package, plus generator and release fixes.

### New: `cratestack_cbor` on pub.dev

A native CBOR codec for Dart and Flutter, exposing one `CratestackCborCodec` API over two backends
chosen by conditional export: flutter_rust_bridge over a vendored prebuilt library natively, and
the existing `cratestack-cbor-wasm` artifact loaded via `dart:js_interop` on the web. It mirrors
`@cratestack/cbor`'s umbrella shape for JavaScript rather than introducing a third binding of the
same codec.

Supported platforms are **Linux desktop, web, and Android** (arm64-v8a, x86_64, armeabi-v7a), each
proven by a real build and a real run rather than a compile check — including an APK installed and
executed on an emulator. iOS, macOS and Windows are deliberately unsupported for now and throw a
clear `UnsupportedError`.

Measured speedup over pure-Dart `package:cbor` is **~3x**. `#[frb(sync)]` is mandatory to get it:
flutter_rust_bridge's default async dispatch measured *slower* than pure Dart.

### Breaking: TanStack Query emission is now opt-in

`generate-typescript` no longer emits `src/react-query.ts` unless `--tanstack` is passed, matching
how `--swr` and `--refine` already behave. TanStack was the only framework binding emitted
unconditionally, and because `src/index.ts` re-exported it, a Vue, Svelte or plain-Node consumer had
no supported way to avoid resolving `@tanstack/react-query` — the hooks are value imports, not types.

**Upgrading:** add `--tanstack` to keep the hooks. The break is loud (a module-resolution or type
error), never silent. Note that regeneration does not delete files it no longer produces, so remove
the stale `src/react-query.ts` by hand.

### Fixes

- Paged list routes computed `total_count` by re-running the filtered query with paging disabled and
  calling `.len()` on the decoded rows — transferring and decoding every matching row on every list
  request. It is now a real `COUNT(*)` aggregate built from the same `FindMany`, so the count's
  `WHERE` and policy scope are identical to the page query by construction.
- `install-cratestack-cli` retries transient network failures (`curl` 52/56) instead of failing
  unrelated PRs, while a genuine 404 still fails on the first attempt rather than burning the retry
  budget.
- Three Dart generator import defects, and `Bytes`/`Decimal` imports missing at some riverpod loci.

## 0.8.0 (2026-08-14)

Two breaking changes, both requiring a deliberate edit on upgrade. Read the migration section
first — neither is silent, but neither fixes itself.

### Breaking: `Cool*` types are now `Cratestack*`

The framework was originally called CoolStack, and the old name survived in the most-used part of
the public API — `CratestackError` and `CratestackContext` appear in essentially every
consumer-written `AuthProvider` impl, procedure signature, and policy call site.

All 11 types are renamed: `CoolError`, `CoolContext`, `CoolCodec`, `CoolErrorResponse`,
`CoolEventBus`, `CoolEventEnvelope`, `CoolAuthIdentity`, `CoolEventFuture`, `CoolEnvelope`,
`CoolPrincipal`, `CoolBody`. Public functions carrying the old name went with them —
`auth_error_to_cratestack_error`, `principal_to_cratestack_context`, `cratestack_error_to_status`,
`RpcErrorBody::from_cratestack`, and others.

**There are no `#[deprecated]` aliases.** This is a hard break in one release rather than a
deprecation cycle, which is defensible pre-1.0 with lockstep versioning and avoids shipping a
second vocabulary that has to be removed later anyway.

Note `CratestackContext` (the auth/principal result) is a different type from `RequestContext` (the
inbound request view), which is unchanged.

**Generated client SDKs are unaffected.** Only two `Cool*` occurrences existed across the Dart and
TypeScript client crates, so nothing published to npm or pub.dev changes shape.

### Breaking: decimal backends are additive, and the backend is now declared

`decimal-rust-decimal` and `decimal-bigdecimal` were mutually exclusive, enforced by a
`compile_error!`. That made them **non-additive**, violating Cargo's core contract: two independent
crates in one dependency graph, each making a legitimate backend choice, produced a build neither
author could fix.

```toml
# crate-a
cratestack = { package = "cratestack-pg", default-features = false, features = ["decimal-rust-decimal"] }
# crate-b
cratestack = { package = "cratestack-pg", default-features = false, features = ["decimal-bigdecimal"] }
```

Each compiled alone; together they could not compile at all. Both features may now be enabled
simultaneously, and each dependent gets the type it asked for.

The consequence you must act on: **the entry macros now take a required `decimal = RustDecimal |
BigDecimal` argument whenever a schema declares a `Decimal` field**, because the backend can no
longer be inferred from features alone.

```rust
include_server_schema!("schema.cstack", db = Postgres, decimal = RustDecimal);
```

Schemas with no `Decimal` field are unaffected. Reported by the ADORSYS-GIS/webank-services
maintainers with a two-manifest reproduction, which is what made it straightforward to confirm
fixed at both ends.

### Migrating from 0.7.x

1. Rename `Cool*` → `Cratestack*` throughout. A find-and-replace over the 11 type names and the
   renamed helper functions covers it; there is no behavioural change hiding in the rename.
2. If any schema declares a `Decimal` field, add `decimal = RustDecimal` (or `BigDecimal`) to its
   `include_server_schema!` / `include_embedded_schema!` / `include_client_schema!` call.

Nothing else in 0.8.0 requires action.

## 0.7.17 (2026-08-14)

A maintenance release cut from the 0.7.x line, before the breaking changes now on `main` for
0.8.0. Its main purpose is to verify that the VS Code extension's `.vsix` actually attaches to a
GitHub Release — that has never worked, and could only be proved by a real tag.

### The vsix is attached for the first time

`release-vscode.yml`'s five build legs had failed on every release. The extension packaged fine
(`Packaged: … 11 files, 2.01 MB`); the *upload* was rejected, because the step composed its path
from `find . -print`, which emits a leading `./`:

```
Invalid pattern 'packages/cratestack-vscode/./cratestack-vscode-linux-x64-0.7.16.vsix'.
Relative pathing '.' and '..' is not allowed.
```

Two earlier repairs each uncovered the next failure in the same chain rather than finishing it:
#584 fixed a `--` separator that broke packaging, and the first attempt at this fix used
`find -printf`, a GNU extension that would have passed on the three Linux/Windows legs and failed
on the two macOS ones. The step now uses a bash glob — no pipe, no `find`, no GNU extension.

### Stateful WireMock stubs enforce `If-Match`

`generate-wiremock`'s stubs for a `@version` model now mirror the real server's optimistic-locking
contract exactly: a missing `If-Match` is a 412, `If-Match: *` and an unquoted value are 400s, a
stale value is a 412, and a correct one succeeds with the version bumped and returned as a quoted
`ETag`. `DELETE` enforces it too. Models without `@version` are byte-for-byte unaffected.

### `examples/react-vite-refine`

A refine.dev admin app over a generated WireMock backend — schema to typed client to
`@cratestack/refine`'s dataProvider to a working UI, with no database and no hand-written server.
Live CRUD and optimistic locking are verified against a real container in CI. Note the stubs
implement no list filtering, sorting or pagination, so the example deliberately offers no such
controls rather than shipping ones that silently do nothing.

## 0.7.16 (2026-08-13)

### Breaking

#### `--preset swr` is replaced by an additive `--swr` flag (#589)

`cratestack generate-typescript --preset <default|swr>` produced *either* layout, so teams
wanting both ran the generator twice into two directories and depended on two packages. `--swr`
now **adds** the file-per-model + SWR-hooks layout under `src/swr/`, alongside the default one, in
the same package — reachable as `<package-name>/swr` (plus `/swr/models/*`, `/swr/procedures`,
`/swr/procedures.hooks`) through `exports` subpaths. One run, both layouts. `--preset` is gone
from `generate-typescript`; Dart's `--preset riverpod` is unchanged.

Note that the root and `/swr` `CratestackRuntime` are structurally identical but *nominally
distinct* classes, so a runtime built from the package root cannot be passed to a `/swr` hook.
Import it from `/swr` when using the hooks — the generated README says so too.

#### Composite `@@id([...])` is a clean error rather than a panic (#590)

`generate-typescript` and `generate-dart` aborted with `thread 'main' panicked … validated
schemas always have an id field` on any schema containing a composite primary key. That message
was also untrue: the parser accepts such schemas. `include_*_schema!` had rejected them properly
since #136; the CLI generators simply never went through that guard. Both now return the same
message the macros emit, naming the model and the tracking issue. The shared predicate lives in
`cratestack_core::composite_id` so the paths cannot drift apart again.

Colliding pluralized route segments (`model Bus` + `model Buse`, both `/buses`) are now rejected
at parse time (#596). The real server already panicked at startup on such schemas; every codegen
target now refuses them up front instead.

### Content negotiation honours the client's `Accept` preference (#593)

`select_response_content_type` walked the *server's* `response_types` list and returned the first
entry the client merely tolerated, discarding `Accept` ordering and `q=` weights. The generated
Rust client sends `Accept: application/cbor-seq, application/cbor` to prefer streaming and degrade
gracefully — and always got buffered cbor, then died in the frame decoder:

```
codec error: decode cbor-seq item: unexpected type array at position 0: expected map
```

Following `examples/README.md`'s streaming walkthrough verbatim crashed. Negotiation now
implements RFC 9110 §12.5.1 — preference order, `q=` weights, `q=0` exclusion, wildcard
specificity — and the streaming client checks `Content-Type` before framing bytes rather than
assuming. The example's own test previously ran against a mock that ignored negotiation entirely;
it now drives the real server.

### refine.dev support covers RPC schemas (#583, #586, #587)

`@cratestack/refine` gained `createCratestackRpcDataProvider` and `RpcResourceMap` alongside the
REST provider, and `generate-typescript --refine` emits the resource manifest for REST *and* RPC
schemas — same function name, transport-appropriate type, so consumer code is identical either
way. Only `transport grpc` is rejected. Optimistic locking works identically across transports:
both dispatch paths read `If-Match` from the same shared handler.

### WireMock stubs are stateful, and correct (#588, #591, #596)

`generate-wiremock` now emits stateful model CRUD for REST schemas — a created record appears in
the next list, an update is visible on the next get, a deleted record 404s — via
`wiremock-state-extension`, built by `crates/cratestack-mock-wiremock/docker/Dockerfile` (the
published jar is unusable against any `wiremock/wiremock` image; see the design doc). RPC stubs
and procedure stubs remain static, and list filtering/sorting/pagination are not implemented.

Three correctness defects found and fixed before this shipped: falsy values (`false`, `0`, `""`)
were silently dropped so a mock consumer could never toggle a boolean off or zero a counter;
concurrent updates to one record corrupted shared list state; and colliding route segments served
one model's data under another's shape. The image runs as a non-root user.

### Five test suites that had never executed now run (#597)

Suites that printed `ok` while doing nothing, all now wired into CI with `CRATESTACK_REQUIRE_DB=1`
turning a missing database into a failure rather than a skip:

- `cratestack-outbox`'s transactional guarantees — atomic persist, cursor-ordered drain, GC sweep.
  Previously "5 passed; finished in 0.00s" with no database touched; now 7.59s of real I/O.
- `cratestack-migrate`'s Postgres introspection (7 tests, behind a feature no job enabled).
- The CLI's `migrate baseline` tests (5 tests, gated on a variable CI never set).
- The `rate_limit` and `pgvector` feature-gated tests, which compiled to empty binaries.
- The generated RPC refine manifest, which CI never typechecked.

### Release pipeline

`just release` staged only two of the sixteen `packages/*/package.json` files, silently leaving
fourteen version bumps uncommitted and setting up an `EPUBLISHCONFLICT` on the next publish — the
same defect fixed in `prepare-release.yml` in #581 and never backported (#592). Trunk's unpinned
mid-build download of `wasm-bindgen` — which killed the v0.7.15 crates.io publish partway and
blocked three merges — is now pinned to the version derived from the studio-ui lockfile, so it
cannot drift back silently (#601). `@cratestack/refine` publishes from CI (#581), and the VS Code
extension's vsix build works again (#584).

`cratestack-studio` and `cratestack-cli` rejoin at this release; they were stranded at 0.7.12 by
the publish failures above.

### Documentation and examples

Several examples failed when their documented steps were followed verbatim — `pnpm install`
silently installing nothing in four browser examples, a command wrong in two ways, a bootstrap
step that would clobber tracked source (#595). In-repo prose contradicting shipped code was swept:
gRPC procedures described as unsupported after they shipped, `Value`'s wire format described as
tagged since #506 made it untagged, and three design docs claiming nothing had shipped (#594).
The npm bootstrap's build-and-verify steps are no longer optional (#585).

## 0.7.15 (2026-08-13)

### `@length` on a `Bytes` field now compiles instead of failing `cargo check` with E0308 (#572)

`cratestack check` accepted `@length(min: ..., max: ...)` on a `Bytes` field — the parser's
`check_length` deliberately permits `String` and `Bytes` alike — but the codegen for `@length`
called `::cratestack::validate_length` unconditionally, and that helper is hard-typed to `&str`
while `Bytes` fields generate as `Vec<u8>`; the emitted `validate()` then failed a schema author's
own `cargo check` with a type error inside macro-expanded code they never wrote. `crates/cratestack-macros/src/validators/emit.rs`
now dispatches `@length` on the field's scalar the same way `@range` already dispatches `Int`
versus `Decimal`, and `Bytes` gets a new sibling helper, `validate_length_bytes`, that counts raw
byte length rather than reusing `validate_length`'s `char`-count semantics — a `Vec<u8>` has no
character encoding to count against, so byte length is the only sensible reading, unlike `String`
where "length" is already ambiguous between chars and UTF-8 code units. `@range`, `@regex`,
`@email`, `@uri`, and `@iso4217` were audited against every scalar the parser permits them on and
found not to share this bug — `@length`/`Bytes` was the only parser-accepted, codegen-broken pair.

### JSON/CBOR `null` in a PATCH body now actually clears a nullable field, instead of silently doing nothing (#567)

**Behavior change for existing callers:** sending an explicit `null` for a nullable field in a
`PATCH` body previously left that column completely unchanged (a silent no-op indistinguishable
from omitting the key); it now sets the column to SQL `NULL`, matching what `Update{Model}Input`'s
own `Option<Option<T>>` shape always implied. `Update{Model}Input`'s generated `Deserialize` had no
`deserialize_with` for its nullable fields, so serde-derive's blanket `Option<T>: Deserialize`
collapsed both "key absent" and "key present with `null`" to the same outer `None`, and
`update_sql_value` reads a `None` field as untouched and skips the column — so "clear this field"
was unreachable over the wire on every transport (REST JSON, CBOR, and RPC all share the same
generated `Deserialize` impl, since `CoolCodec::decode` is generic over the target type). Fixing
only that inbound side would have been a worse regression on its own: every generated client
(Rust/Dart/TypeScript) builds a full `Update{Model}Input` with `..Default::default()` for untouched
fields and serializes the whole struct, so it was already sending `"field": null` for fields it
never touched — harmless only because the deserialize bug treated that the same as an absent key.
`crates/cratestack-macros/src/model/struct_only.rs::struct_field_definition` now emits
`#[serde(default, deserialize_with = "::cratestack::deserialize_double_option", skip_serializing_if
= "Option::is_none")]` on nullable update-input fields specifically (non-nullable fields, and every
`Create{Model}Input` field, are untouched by this change): the new `cratestack_core::patch::deserialize_double_option`
helper recurses into the inner `Option` on decode, and `skip_serializing_if` keeps an untouched
field off the wire entirely on encode, so the three states — field omitted, explicitly cleared,
explicitly set — stay distinguishable in both directions. #537's "an explicit `Some(None)` is a
validation no-op" design decision (`crates/cratestack-macros/src/validators/emit.rs`) still holds:
that state is now actually reachable over the wire for the first time, and the validator correctly
still skips it.
### `cratestack-studio`'s crate rustdoc, README, and starter `studio.toml` comments no longer contradict #553's shipped behavior (#507)

#553 routed `[target.db]` `@version` bumping onto every backend and `@@emit(...)` outbox writes onto
Postgres, but left the crate-level rustdoc, `README.md`, both starter `studio.toml` templates, and
`TargetDb::allow_unsafe_writes`'s own doc comment saying the pre-#553 thing: that `@version` is
"never bumped" and `@@emit(...)` "never writes" an outbox row, unconditionally, with routing
"remain[ing] an open, unimplemented option". All five now state the real, per-backend picture and
why it's permanent rather than a to-do: `include_embedded_schema!` treats `@@emit(...)` as a no-op
on the framework's own generated embedded backend (no design exists for a SQLite outbox anywhere in
the framework, embedded or Studio), so Studio refusing an `@@emit(...)` write on a non-Postgres
`[target.db]` target without `allow_unsafe_writes` mirrors a real framework capability boundary, not
an invented Studio-only guarantee — closing cratestack#507's SQLite half by leaving the refusal in
place and documenting it prominently (option "b"), not by giving SQLite an outbox nothing else in
the framework has. No code path changed; `crates/cratestack-studio/src/api/records/guards/tests.rs`
and `crates/cratestack-studio/tests/unsafe_db_writes.rs` already pinned the exact refusal shape
(refused for `@@emit(...)` alone or combined with `@version`, never for `@version` alone, never for
an unrelated model) and both still pass unchanged, alongside `tests/postgres_routed_writes.rs` and
`tests/postgres_unsafe_writes.rs` confirming #553's Postgres behavior is unaffected. Separately, a
post-merge review of #553 raised a P2 — Studio's own `build_update_sql` bumps `version` off only a PK
predicate, with no expected-version check, so two concurrent Studio writes can lose an update, distinct
from #553's proof that a *third party's* later CAS sees the bump — left open as a maintainer decision
(Studio is an admin surface; a raw overwrite there may be intended) rather than changed here.
### `@cratestack/refine` — a refine.dev `DataProvider` over the generated TypeScript REST client (#571)

New package `packages/cratestack-refine`, the safe end-user admin-UI surface `cratestack-studio`
deliberately isn't: Studio talks to `[target.db]` directly and bypasses `@@allow`, while a refine app
built on `@cratestack/refine` goes through the generated API and inherits policy, validation,
`@version` concurrency, and audit. Ships as a hand-written runtime package plus a small per-resource
manifest (`createCratestackDataProvider({ resource: { api, primaryKey, paged, versionField } })`),
not a code generator — the generated client carries no runtime metadata (primary-key name, `@@paged`,
`@version`) to discover, so a generator would only ever emit the same few-line object literal a
developer can write directly against their own schema. Implements `getList`/`getOne`/`getMany`/
`create`/`update`/`deleteOne`, plus `createMany`/`updateMany`/`deleteMany` as N sequential
single-record round trips (the generated REST client exposes no batch endpoint to back a real atomic
bulk operation). refine's filter operators map onto the generated list route's `field__operator=value`
query convention; an operator with no cratestack equivalent (`endswith`, `between`, `nin`, `containss`,
refine's `or`/`and` groups) throws rather than silently dropping the filter. `@version` models get
`If-Match` threaded automatically through both update and delete (cratestack#493/#519/#538), with a
stale write surfaced as a distinguishable `412` conflict rather than a generic failure — proven by a
test that drives a real generated client against a fake server enforcing the contract, not a mock that
always says yes. `liveProvider` and `authProvider` remain out of scope, tracked as follow-ups.
### `run_in_tx`/`db.transaction(...)` `AuditSink` gap: option (b) investigated and found not cleanly achievable, so option (c) is now documented prominently (#534)

#554 shipped option (a) for #534 (`run_in_tx` hands back a `RunInTxOutcome` carrying its
`AuditEvent`s; `dispatch_audit_sink` is `pub`), but left options (b) ("the runtime takes
ownership via a commit hook") and (c) ("accept and document permanently") as open maintainer
decisions. This closes that: #539's `db.transaction(...)` combinator, cited in #554's PR body
as a plausible host for (b), does not give the framework the reliable commit hook (b) needs —
its closure returns an arbitrary, caller-chosen `T`, so `transaction()` cannot discover which
`RunInTxOutcome`s the body produced, and `SqlxRuntime::pool()` staying public means a caller can
always bypass the combinator entirely via `db.pool().begin()` anyway, so any hook attached only
to `transaction()` would be incomplete by construction. **This PR takes option (c)**, documented
where a caller will actually meet it rather than in a `pub(crate)` doc comment: the
`SqlxRuntime::transaction`/generated `Cratestack::transaction` rustdoc, `cratestack_core::AuditSink`'s
trait doc, `run_in_isolated_tx`'s module doc, and the `cratestack-docs` audit-log guide (which
described the pre-#554 state and needed updating regardless). A new decisive test,
`chained_db_transaction_writes_do_not_auto_dispatch_to_sink` in `banking_chained_audit_tx.rs`,
locks in the documented claim against real Postgres — sabotaged (temporary auto-dispatch call
inserted) to confirm it actually fails before the fix, restored to confirm green — so a future
`db.transaction()` change that accidentally starts auto-dispatching gets caught rather than
silently making the docs false. Independently re-verified #554's claim that the identical
`run_in_tx` asymmetry on the `@@emit` event outbox needed no code change: `drain_event_outbox`
queries `cratestack_event_outbox WHERE delivered_at IS NULL` directly against the pool, with no
dependency on which transaction wrote a row, so it holds.
### `cratestack-client-flutter` gains a native CBOR<->JSON bridge for `flutter_rust_bridge` (#563)

`crates/cratestack-client-flutter`'s new `cbor` module wraps `cratestack-codec-cbor`'s `CborCodec`
for `flutter_rust_bridge`, laying the Rust-side groundwork for a `cratestack_cbor` pub.dev package
(publishing infrastructure is a separate follow-up). It composes with the existing
`FlutterCborSeqDecoder` rather than duplicating it: that type finds item boundaries in a streamed
`application/cbor-seq` body, `cbor::decode_json` decodes the bytes of each item once found. Because
flutter_rust_bridge has no dynamic "any JSON value" wire type, the boundary is JSON text — a Dart
caller runs `jsonEncode`/`jsonDecode` on its side. Round-trip tests cover the scalar matrix
generated clients use, including `Decimal` (round-trips byte-identical to `CborCodec`'s direct
encoding, matching Dart's existing `Decimal` -> `String` convention) and a documented, deliberate
non-match for `Uuid` (a JSON-shaped boundary can't carry `CborCodec`'s compact binary encoding for
it). A real benchmark against pure-Dart `package:cbor` (`benches/cbor_bridge/README.md`) measured
~3-4.4x, not the ~55x/~1000x originally estimated on a different stack — reported honestly rather
than carried over. flutter_rust_bridge glue generation follows the same permanent,
generate-don't-commit pattern `embedded_flutter_native` already established, now backed by a
`just frb-generate <dir>` recipe for local codegen.

## 0.7.14 (2026-08-12)

### The crates.io publish order no longer mistakes a dev-dependency for a cycle (#564)

`just release-publish` decides the order it uploads crates by topo-sorting the `cratestack-*`
workspace packages out of `cargo metadata`, and it counted every dependency edge regardless of
kind. That is wrong for dev-dependencies: `cargo publish` never needs one to already exist on the
registry in order to package a crate, so a dev-dependency edge places no constraint on publish
order and may legally point "backwards". #540 added `cratestack-api` as a dev-dependency of
`cratestack-macros` — for the `Authorized`-witness expansion tests — while `cratestack-api` already
depended on `cratestack-macros` normally, and the sort read that legitimate pair as a hard cycle
and aborted the whole publish. The sort now excludes `kind == "dev"` edges while still counting
build dependencies, which genuinely do constrain ordering. Two supporting changes: cycle detection
is unchanged and still aborts on a real cycle, and the recipe no longer discards `cargo metadata`'s
stderr, which previously reduced any underlying metadata failure to a single generic "failed to
compute publish order" line with the actual cause thrown away.

### `just bump` discovers standalone example workspaces instead of relying on a hand-maintained list (#565)

Several crates under `examples/` are their own `[workspace]` roots, deliberately excluded from the
root workspace so that a real `cargo tree` in each one proves facade disjointness for an external
consumer. Each therefore carries its own `Cargo.lock` that the root `cargo check` never touches, and
`just bump` has to refresh them explicitly or their locked path-dependency versions silently drift
behind the workspace version — breaking every `--locked` build and `cargo metadata` call in that
directory. The refresh step listed three such directories by hand, and carried a comment warning
that "every standalone workspace under examples/ must be listed here; adding one without a line
below is a latent CI break that only fires on the next bump". `examples/db-transaction-verification`
arrived with #539 and was never added, so the warning came true exactly as written. The step now
globs `examples/*/Cargo.toml` for a `[workspace]` table and refreshes whatever it finds, and asserts
it found at least one so that a future layout change breaks the bump loudly rather than silently
refreshing nothing — the same silent-skip failure the block exists to prevent.

### Every `AuditSink` dispatch site is now covered by a test bound to it (#473)

`@@audit` fan-out to an installed `AuditSink` is wired identically into eleven write paths — `create`,
`update`, `delete`, `upsert`, `upsert_do_nothing`, `update_many` and `delete_many`, plus the four
`batch_*` variants — but only two of them (`create` and `batch_create`) had a test asserting the sink
actually received the event. The other nine were structurally identical and entirely unverified, so a
copy/paste omission in any one of them would have passed CI silently. That matters more than an
ordinary coverage gap, because the whole value of an audit sink is that it fires unconditionally: one
that observes nine write kinds out of eleven is a weaker guarantee than one that observes none,
since the hole is invisible. `banking_audit.rs` now asserts sink receipt for all eleven, each test
checking an exact event count so that a double-dispatch regression fails too, and each was verified
by removing its own dispatch call and confirming that precisely the matching test — and no other —
turned red. No defect was found: all eleven already dispatched correctly. What changed is that this
is now demonstrated rather than assumed.

### The generated gRPC CRUD surface is now exercised by CI (#524)

`crates/cratestack-pg`'s gRPC integration tests are gated behind `#![cfg(feature = "grpc")]`, and
`grpc` is not one of the crate's default features. The CI test recipe never passed `--features grpc`,
so every one of those files — `transport_grpc.rs`, `grpc_auth_provider_extensions.rs` and
`trusted_proxy_client_ip_grpc.rs` — compiled to an empty zero-test binary and reported `ok` on every
run. Cargo builds every file under `tests/` regardless of an inner `#![cfg(...)]`, so nothing about
the output distinguished "these tests passed" from "these tests do not exist"; `--list` printed
`0 tests` where it now prints five. The recipe now enables the feature, which switches that entire
pre-existing gRPC suite on. Alongside it, a new test drives create/get/list/update/delete through the
real generated `into_router()` against a live Postgres, giving the five deduplicated CRUD arm
builders a regression test that fails when an arm is mis-wired — verified by swapping two arms'
dispatch functions and confirming the corresponding tests go red. That refactor previously rested on
a one-time manual `cargo expand` comparison with nothing checked in to catch a later mistake.

### The decimal-backend feature exclusivity is documented as a graph-wide invariant (#505)

`decimal-rust-decimal` and `decimal-bigdecimal` are mutually exclusive, and because Cargo unifies
features across a dependency graph, that exclusivity is a property of the whole build rather than of
any one crate's manifest. Two independent libraries that each legitimately select a different backend
therefore cannot coexist in one binary, and neither author can resolve it alone. The `cratestack-core`
and `cratestack-pg` READMEs now state this explicitly rather than leaving it to be discovered by
hitting the `compile_error!`.

## 0.7.13 (2026-08-12)

### Fixed a validator attribute on a nullable field breaking `Update{Model}Input::validate()` (#537)

`@length`, `@range`, and every other validator attribute on a nullable field (`String?`, `Int?`, …)
made the generated `Update{Model}Input::validate()` fail to compile, because update inputs wrap
every field in an extra `Option<T>` ("field omitted") that is independent of the column's own
nullability ("set this column to NULL") — `cratestack-macros/src/validators/emit.rs` OR'd the two
conditions into a single boolean and only unwrapped one `Option` level instead of counting them
separately, leaving a `&Option<T>` where the validator helper expected `&T`. `Create{Model}Input`
was unaffected (a nullable field there is only ever a single `Option<T>`). The fix counts the two
levels independently and unwraps twice when both apply; an explicit "set to NULL" on update
(`Some(None)`) is treated as a no-op for validation purposes, matching how a nullable field is
already allowed to be null on create.
### Release-bump PRs now run CI, and `prepare-release` no longer strands already-written changelog prose (#531)

`v0.7.12` tagged and shipped with an unedited `CHANGELOG.md` seed — the placeholder text telling a
human to rewrite it into prose, including the sentence "Do not commit with this placeholder text,"
was itself committed, tagged, and published. Two independent defects combined to let that happen.
First, the "Prepare Release" workflow opened its bump PR (#528) using the default `GITHUB_TOKEN`;
GitHub's anti-recursion protection means an event raised by that token never triggers further
workflow runs, so the PR's head commit had zero check-runs — no changelog gate, no governance
check, no build or test, nothing. `prepare-release.yml` now opens that PR (and pushes its branch)
using the same `RELEASE_PAT` secret `cut-release-tag.yml` already relies on for its tag push,
falling back to `github.token` with a loud warning if the secret is unset, so the PR is raised as an
ordinary external event and the normal required checks run against it like any other PR. Second,
`changelog-seed.sh` inserted the new dated release heading *above* any existing `## Unreleased`
section instead of converting it — so prose written by the three PRs that had landed since
`v0.7.11` was stranded under a stale, buried `## Unreleased` heading while the release section
itself held only the placeholder seed. The script now converts an existing `## Unreleased` section
into the new dated heading in place, carrying its prose forward untouched, and falls back to the
seed only when there is genuinely nothing to carry (the section absent, or present but empty).
### `AuthProvider::authenticate` can now read the request's `http::Extensions` — breaking (#550)

`RequestContext` gained a new `pub extensions: &'a http::Extensions` field, populated on every
transport (REST, RPC unary/`/rpc/batch`/`/rpc/subscribe`, and gRPC) from the real inbound request, so
an `AuthProvider` implementation can observe whatever a preceding tower/axum layer inserted into
extensions before authentication ran — `ConnectInfo<SocketAddr>`, an mTLS peer identity, a tenant
already resolved upstream, a trace/session handle, and so on. Before this change the only way to pass
such data into `authenticate()` was to smuggle it back through a header, which is exactly the spoofable
channel the trusted-proxy work (#415/#416/#526) exists to constrain; extensions are populated
in-process by layers the deployer chose to install, so they are a legitimate trust source distinct from
headers/body, which remain wire-controlled and attacker-influenced. The plumbing reuses
`ClientIpContext` (already threaded through every generated dispatch fn for `ConnectInfo`/
`TrustedProxyConfig`) rather than adding a brand-new parameter, so all three transports pick up the new
field through the same seam gRPC's `into_router()` already used to read `ConnectInfo`/
`TrustedProxyConfig` off `http::Request::extensions()` directly.

**Breaking:** `RequestContext` is a public struct with public fields; any code that constructs one
directly (as opposed to only reading `&RequestContext<'_>` inside an `AuthProvider` impl, which needs
no changes) must add the new `extensions` field. The blanket `impl<F, E> AuthProvider for F where F:
Fn(&HeaderMap) -> Result<CoolContext, E>` is unaffected and needs no migration.

**Performance.** `ClientIpContext::from_extensions` now clones the request's full `http::Extensions`
map on every request, unconditionally, on every transport — measured (`cratestack-axum`'s
`tests_extensions_clone_cost.rs`) at roughly 30-150ns per request against a realistic served-router
extensions map, the same order of magnitude as (and never meaningfully above) the `HeaderMap` clone
every generated dispatch fn already pays unconditionally today; both are noise next to a real
request's network/DB round trip. This can't be avoided by borrowing instead of cloning: axum-core's
`FromRequestParts::from_request_parts` returns an owned value with no lifetime tied to its `&mut
Parts` argument, and by the time a generated dispatch fn runs, the original `Parts` no longer exists
as a distinct value to borrow from — see `ClientIpContext`'s doc comment for the full reasoning.
Consumers who insert a large non-`Arc`-backed value into `http::Extensions` now pay that clone's real
cost on every request, not just when it's read; wrap such values in `Arc` before inserting.
### `cratestack-studio` routes `[target.db]` writes through the generated server's own `@version`/`@@emit` primitives instead of refusing them (#507)

PR #516 made Studio refuse (`403 UNSAFE_DB_WRITE`) a `[target.db]` write to a model declaring
`@version` or `@@emit(...)` unless the target opted into `allow_unsafe_writes`, turning a silent
correctness bug into a choice. This closes the other half: wherever it's structurally possible,
Studio now applies those semantics for real instead of refusing. `@version` bumping is routed on
every backend (Postgres and SQLite alike bump the column server-side, exactly like the generated
server and `cratestack-rusqlite` already do), so a model that only declares `@version` is never
refused anymore. `@@emit(...)` is routed on Postgres targets by writing a `cratestack_event_outbox`
row through the same `cratestack_sqlx::enqueue_event_outbox`/`ensure_event_outbox_table` primitives
the generated server's descriptor path uses (now `pub`, and relaxed to accept `&str` model names
since Studio parses schemas at runtime rather than generating `'static` ones) — inside the same
transaction as the row mutation, so a crash between the two can't commit one without the other.
SQLite has no event-outbox equivalent at all, so a model declaring `@@emit(...)` on a SQLite
`[target.db]` target is still refused unless `allow_unsafe_writes` is set; that refusal, and the
audit-trail/log signal PR #516 added for it, are unchanged. `@@allow` enforcement on `[target.db]`
reads and writes remains deliberately out of scope, per the same maintainer framing PR #516 used.
### `run_in_tx` callers can now opt into `AuditSink` fan-out — breaking (#534)

#473/#517 made `AuditSink` a real installable seam for every `run()` write path, but explicitly
left `run_in_tx` (the caller-managed-transaction escape hatch) unable to fan out at all: dispatch
had no reliable "after commit" point inside the crate, `dispatch_audit_sink` was `pub(crate)`, and
no `run_in_tx` variant returned the `AuditEvent` a caller would have needed even if it had been
public. `crates/cratestack-pg/tests/banking_chained_audit_tx.rs` — two `run_in_tx` writes to
`@@audit` models chained in one caller-managed transaction — used to leave a real installed
`AuditSink` observing zero events for that transaction, silently, even though the in-database
`cratestack_audit` rows committed correctly.

Every `run_in_tx` variant (`create`, `update`, `delete`, `upsert` and `.do_nothing()`,
`update_many`, `delete_many` — seven call sites, plus their `Scoped*`/`.bind(ctx)` wrappers) now
returns a `RunInTxOutcome<T>` carrying the `AuditEvent`(s) it already built and persisted inside
`tx`, and `cratestack_sqlx::dispatch_audit_sink` is `pub` instead of `pub(crate)`. The generated
`Cratestack::dispatch_audit_sink(&self, events)` (and the `.bind(ctx)`-bound equivalent) is the
ergonomic surface: a caller who owns the transaction collects `audit_events` from each
`RunInTxOutcome` and calls it once, after their own `tx.commit()` succeeds — dispatch remains
caller-driven, not automatic, and still never runs from inside a transaction or for a rolled-back
one. The in-transaction `cratestack_audit` row write is unchanged (still the sole write, still the
source of truth), and `run()`'s existing single dispatch-after-its-own-commit is unaffected — a
sabotage-and-restore guard test (`banking_audit.rs::custom_audit_sink_receives_the_create_event`)
confirms `run()` still dispatches exactly once, not twice.

The identical `@@emit` event-outbox asymmetry needed no code change: `Cratestack::events().drain()`
(added by #390) already re-scans `cratestack_event_outbox` for undelivered rows rather than needing
a specific event handed back from `run_in_tx`, so it was already a working caller-driven opt-in —
just undocumented and untested for this shape until now. Both halves are covered by new tests in
`banking_chained_audit_tx.rs`, run against real Postgres.

**Breaking:** the seven `run_in_tx` methods (and their `Scoped*` wrappers) now return
`Result<RunInTxOutcome<T>, CoolError>` instead of `Result<T, CoolError>` — access the previous
return value via `.value` (e.g. `outcome.value.id`). Acceptable pre-1.0 under lockstep versioning;
see the PR body for the two documented alternatives (a runtime-owned commit hook, or leaving the
gap as permanently-documented behavior) the maintainer may still prefer instead.

### `IdempotencyLayer`/`RateLimitLayer` refuse requests they cannot fingerprint, instead of pooling them into a shared `"anonymous"` namespace — breaking (#416)

The default `IdempotencyLayer`/`RateLimitLayer` fingerprint hashes the `Authorization` header when
present and otherwise falls back to the verified TCP peer address via axum's
`ConnectInfo<SocketAddr>` (that fallback shipped in #459). But `ConnectInfo` is only populated when
the server is served through `.into_make_service_with_connect_info::<SocketAddr>()` — and nothing
in this repository does that by default; every shipped example uses plain `.into_make_service()`.
So in the real, documented, un-overridden default, every request without an `Authorization` header
silently collapsed onto a single shared `"anonymous"` idempotency namespace / rate-limit bucket:
two distinct unauthenticated callers reusing an `Idempotency-Key` could replay each other's
response, and any two such callers could exhaust each other's rate-limit budget. #526 fixed a
related hole (#415, `Forwarded`/`X-Forwarded-For` spoofing the fallback) but explicitly left this
one open per its own closing comment; #416 was nonetheless closed alongside it, which was a
mistake — the acceptance criteria ("default configuration cannot place distinct callers in a
shared namespace") were still unmet.

`default_principal_fingerprint`/`default_key_fn` now refuse the request (`412 Precondition
Failed`) instead of falling back to `"anonymous"` when neither an `Authorization` header nor a
`ConnectInfo<SocketAddr>` peer is available — there is no unforgeable value left to key on at that
point, so the fix does not manufacture one. `Forwarded`/`X-Forwarded-For` are still never
consulted (unchanged from #459/#526) — an attacker still cannot pick their own bucket. A `Once`
(process-lifetime, not per-request) `tracing::warn!` names the fix and the two ways to resolve it,
mirroring the identical pattern #526 introduced for the missing-`ConnectInfo` misconfiguration
warning.

**Breaking:** any deployment that (a) uses the default fingerprint/key function, (b) serves
without `into_make_service_with_connect_info`, and (c) receives requests without an `Authorization`
header now gets `412` on those requests instead of silent (and unsafe) success. `with_key_fn`/
`with_principal_fingerprint` overrides are unaffected — their closures remain infallible; opting
out of the default is the caller's explicit choice, including any deliberate shared bucket.

**Migration.** Either wire `.into_make_service_with_connect_info::<SocketAddr>()` (the socket peer
becomes the fallback identity, exactly as #459 intended), or supply
`IdempotencyLayer::with_principal_fingerprint(...)`/`RateLimitLayer::with_key_fn(...)` explicitly
for deployments that authenticate via cookies/mTLS rather than `Authorization` and cannot serve
through `into_make_service_with_connect_info`.

### `@status(<code>)` generated-client verification: Dart confirmed (#407)

Closes the last open acceptance criterion on cratestack#407. `@status(<code>)` itself shipped in
#511 (see the "Per-procedure `@status(<code>)`" entry below, now under the 0.7.11 section); its
AC5 required at least one generated client to be *proven*, not just inspected, to treat a
declared non-200 2xx as success. The Rust client was already proven end-to-end against a mock
returning a bare `202`. The Dart client had only been inspected — no explicit `validateStatus`
override was found in the REST-runtime templates, from which it was *inferred* (never run) that
Dio's own default `validateStatus` (`200 <= status < 300`) applies unmodified.

That inference now has real evidence: a new `just verify-dart` step generates a client from a
`@status(202)` fixture for both the `default` and `riverpod` presets (both talk HTTP directly via
`dio`, no Rust FFI bridge) and runs it against a real `dart:io HttpServer` answering with a bare
`202` — no `200` anywhere in the exchange — asserting the decoded reply. A `5xx` negative control
in the same test proves the client still surfaces real errors, so the positive assertion isn't
just "accepts everything." Both presets pass. RPC transport is out of scope, since `@status` is
already rejected at schema-compile time under `transport rpc`.

### `ProcedureRegistry` methods now require a witness only policy enforcement can produce — breaking (#512)

The most natural-looking way to call a procedure from non-HTTP code — `registry.my_procedure(&db,
&ctx, args).await` — silently skipped every `@allow`/`@deny` check. Policy enforcement lived only
in the generated `invoke_with_db`/`invoke` wrappers the axum/RPC/gRPC dispatch handlers call;
the `ProcedureRegistry` trait method a schema's implementor actually writes had no policy code at
all, and no example anywhere showed the (undocumented, closure-wrapping) shape that did. This was
the last remaining silent-bypass shape from epic #488 — severity isn't "policy can be bypassed"
(anyone with the database can do that already); it's that the bypass was the *default* outcome of
writing the most readable code, with nothing in the type system, no lint, and no example pointing
the other way.

Fixed at the type level, not by convention: every generated `ProcedureRegistry` method now takes a
trailing `Authorized` witness — a zero-sized marker type, private tuple field, defined in the same
generated module as `authorize_with_db`/`invoke_with_db`. Nothing outside that module — not this
same generated crate's `axum`/`rpc`/`grpc` dispatch code, not a `ProcedureRegistry` implementor's
own code, not any other procedure's module — can construct one; the only way to obtain one is to
call `authorize_with_db` (which runs `@allow`/`@deny` and any `@authorize` model checks) and get
back `Ok`. `registry.my_procedure(&db, &ctx, args)` is therefore now an ordinary Rust arity
mismatch, not a policy check that happens to run and pass — confirmed with a `trybuild`
compile-fail fixture (`crates/cratestack-macros/tests/ui_procedure_registry_witness.rs`) that
fails if the witness parameter is ever removed from codegen.

The HTTP/RPC/gRPC dispatch paths are unchanged: they already called `invoke_with_db`, which is now
also the sanctioned way to invoke a procedure from non-HTTP code (a cron job, background worker, or
admin tool) — see `examples/rpc-procedures/src/internal_worker.rs` for a worked example, including
using `auth().isSystem()` (#486)'s `SystemContext` as the caller identity.

**Migration.** Every existing `ProcedureRegistry` implementation gains a new, unused-by-default
last parameter on every method: add `_authorized: <procedure>::Authorized` (any name; the value has
no API surface — it exists only to be received, not read) to each method signature. Mechanical, no
behavior to reason about. If you were calling a `ProcedureRegistry` method directly rather than
through the generated router (the exact bypass this fixes), replace that call with
`<procedure>::invoke_with_db(&db, &args, &ctx, |authorized| async move { registry.<method>(&db,
&ctx, args, authorized).await }).await` — the same call the generated dispatch handlers make.
### `DELETE` on an `@version` model now enforces `If-Match`, matching `PATCH` — breaking (#519)

`DELETE` on a model declaring `@version` silently ignored optimistic concurrency: `PATCH`
required `If-Match` and returned `412` on a stale or missing value, but `DELETE` proceeded
regardless of whether the caller sent one, sent a stale one, or sent none at all. #493 assumed the
two verbs already behaved the same way, and PR #510 nearly shipped a client SDK documenting an
`If-Match`-on-`DELETE` round trip the server didn't actually support — the gap was caught in
review and filed as #519 for a maintainer decision instead. The decision: close the asymmetry
rather than document it. `DELETE` on an `@version` model now requires `If-Match` and returns `412`
on a stale or missing value, exactly like `PATCH`. The gate gates purely on the model declaring
`@version`, independent of whether it also declares `@@soft_delete` — a soft-deleted row is still
a real mutation (an `UPDATE ... SET deleted_at = NOW()` under the hood) and gets the same
protection a hard delete does, with no separate soft-delete carve-out.

Server-side: `cratestack-macros/src/axum/model/prep/etag.rs` emits a `delete_if_match_decl`/
`delete_if_match_apply` pair mirroring the existing `update_if_match_*` tokens, wired into
`build_delete_handler` in `handlers_crud.rs`. `cratestack-sqlx`'s `DeleteRecord`/
`ScopedDeleteRecord` gain an `if_match(expected: i64)` builder step mirroring
`UpdateRecordSet::if_match`; the version-mismatch-vs-policy-denial disambiguation this needs is
now shared between the update and delete paths via `query::support::probe_current_version`
(previously private to the update exec path only).

Client-side: `CratestackClient::delete_with_response` (`cratestack-client-rust`) and the generated
`<Model>Client::delete_with_response`/`delete` (`cratestack-macros`'s REST client codegen) had
their rustdoc corrected — both previously stated the server does *not* enforce `If-Match` on
`DELETE`; that claim is no longer true.

**Breaking:** any deployed client issuing a bare `DELETE` against a versioned model's REST route,
or calling the typed delegate's `.delete(id).run(...)` without `.if_match(expected)`, now gets
`412 Precondition Failed` instead of a successful delete.

**Migration.** Before upgrading, audit every caller that deletes an `@version` model:

1. **Generated REST/RPC clients:** read the current `ETag` first (`get_with_response`, or the
   `ETag` returned by a prior mutation) and pass it as `If-Match` on the delete call —
   `delete_with_response(id, &[("if-match", etag)])` instead of `delete_with_response(id, &[])`.
2. **Direct `cratestack-sqlx` delegate callers:** add `.if_match(expected_version)` to
   `cool.<model>().delete(id)` calls, the same way versioned `.update(id).set(input)` calls already
   need `.if_match(...)`.
3. **Hand-rolled HTTP clients:** send an `If-Match: "<version>"` header on `DELETE` requests
   against `@version` models, same as is already required on `PATCH`.

A model with no `@version` field is unaffected — the gate is a no-op when `version_column` is
`None`, exactly as it already is for `PATCH`.

### New crate: `cratestack-auth` — signed-request + identity-token auth (absorption 3 of 3)

SigV4-style canonical-request construction/signing/verification over Ed25519, SD-JWT id-token
issuance and verification, multi-issuer JWKS resolution, per-service signing identities, and
COSE-signed enrolment challenges — absorbed from a downstream project's `auth-kit`, by far the
largest of the three absorptions (~4,100 lines against `cratestack-service`'s and
`cratestack-outbox`'s few hundred each).

**Security verification (the reason this absorption existed at all).** The source crate's
`challenge_signing_key()` previously returned a hardcoded Ed25519 seed literal, permanently
compromised by having been committed to that repository's git history. That was already fixed
upstream before this absorption began: the function loads the seed from an env var
(`CHALLENGE_SIGNING_KEY_ENV`, renamed here to `CRATESTACK_AUTH_CHALLENGE_SIGNING_KEY`) and fails
closed — absent, empty, or whitespace-only is a hard `AuthError::MissingSigningKeyEnv`, never a
default or a silently-generated ephemeral key. This absorption re-verified that fix by grepping
the entire absorbed surface for byte-array literals that could be key material: every hit is
either a small-integer synthetic test fixture (`[7u8; 32]`, `[9u8; 32]`, `[11u8; 32]`, ...,
clearly distinct from the burned seed and never used as a production default) or
`ServiceSigningKey::ephemeral`'s `OsRng.fill_bytes` (test/local-dev only, explicitly documented as
such). No hardcoded key material was found anywhere in the absorbed code. The fail-closed
contract is preserved and given two new dedicated unit tests
(`challenge_signing_key_fails_closed_when_env_var_is_absent` /
`..._is_whitespace_only`) that exercise it directly against an injected lookup function, rather
than through a real env var.

**Why an injected lookup function, not `std::env::set_var` in tests:** this workspace `forbid`s
`unsafe_code`, and `std::env::set_var`/`remove_var` require an `unsafe` block as of the 2024
edition — the source crate's two `challenge_signing_key` tests wrapped exactly that in `unsafe`
blocks guarded by a process-wide `Mutex`. Ported here as `challenge_signing_key_from(lookup_env:
impl Fn(&str) -> Result<String, VarError>)`, the same injectable env-lookup seam
`cratestack-service`'s `ServiceConfig::from_env_with` established (#529) — no process environment
is touched, and the COSE build/parse round-trip test now exercises the COSE logic directly against
a freshly-generated test-only key (`build_cose_enroll_response_with_key`/
`parse_cose_enroll_response_with_key`) rather than through env-var loading, which is a strictly
better test of both concerns in isolation.

**Placement:** `cratestack-auth = 1` in `docs/adr/layers.toml` (ADR 0014) — verified via `cargo
tree -p cratestack-auth -e normal` (with and without `--no-default-features`): both report exactly
one `cratestack-*` line, `cratestack-core`. The types the source crate reached through a
`cratestack::{AuthProvider, CoolContext, RequestContext, CoolError}` facade re-export
(`cratestack = { package = "cratestack-pg" }` downstream) all turn out to live in
`cratestack-core` itself (`context.rs`), not in `cratestack-axum` — and the `cratestack::axum::
http::{HeaderMap, Method, Uri}` types it also reached through that facade are themselves just the
plain `http` crate, which `cratestack-axum` only re-exports (`pub use axum;` → `pub use http`
transitively). So the real graph never needed `cratestack-axum` at all; this crate depends on the
external `http` crate directly for those types, the same way `cratestack-core` itself already
does. Same "lowest layer the real graph supports" rule `cratestack-macros`/`cratestack-proto` use
in `layers.toml` for the identical reason (depends only on L0).

**Feature gating:** a default-on `axum` Cargo feature gates the three items that genuinely need
the `axum` crate (not just `http`): `require_signed_request` (the tower auth middleware),
`jwks_router` (the mountable `axum::Router` serving `/jwks.json`), and the `FromRequestParts`
extractor impls on `CurrentPrincipal`/`AuthenticatedPrincipal`. Everything else — signing and
verifying a canonical request, `SignedRequestAuthProvider`'s `cratestack_core::AuthProvider` impl,
SD-JWT issuance/verification, `ServiceSigningKey`, `MultiIssuerJwksVerifier` (a `reqwest` GET, not
an axum route), and COSE challenge build/parse — needs no axum route or middleware machinery and
stays available with the feature off, so a `cratestack-client`-only consumer that just wants to
*sign* outgoing requests can skip axum (and its own tower/hyper/matchit tree) entirely. Verified
both ways: `cargo check`/`cargo clippy`/`cargo test -p cratestack-auth` all pass with default
features (37 tests) and with `--no-default-features` (34 tests — the three `jwks_router`-dependent
tests are themselves feature-gated).

**Not split into two crates.** The predecessor absorptions raised "does the whole thing belong,
or does it split" as an open question per crate; here the axum-touching surface shrank to three
items once the `http`-vs-`axum` distinction above was drawn, which is small enough that gating
inside one crate (the `cratestack-service` `postgres`-feature shape) reads more like the rest of
this workspace's facade-disjointness pattern than standing up a second crate would.

**`ServiceConfig` overlap:** `cratestack-service` (#529) deliberately dropped `issuer_url`/
`jwks_url` from its own config, flagging them as this crate's concern. This absorption keeps that
split rather than extending `ServiceConfig`: `MultiIssuerJwksVerifier` is inherently
multi-issuer (a `{issuer → jwks_url}` map), which a single `issuer_url`/`jwks_url` field pair on
`ServiceConfig` could not represent, and `ServiceSigningKey::from_env`/`IdTokenVerifier::new`/
`SignedRequestVerifier::from_env` already have their own env-var-driven construction — adding a
third, `ServiceConfig`-shaped path would be a second, weaker way to build the same thing.

**Parameterised away:** every `VAAM_*` env var (`VAAM_AUTH_CHALLENGE_SIGNING_KEY` →
`CRATESTACK_AUTH_CHALLENGE_SIGNING_KEY`, and the four `VAAM_SIGNATURE_*`/`VAAM_ID_TOKEN_AUDIENCE`
equivalents → `CRATESTACK_AUTH_*`), the `urn:vaam:...` id-token grant type → `urn:cratestack:...`,
the `vaam:signature-nonce` Redis key prefix → `cratestack:signature-nonce`, the
`vaam-business-services` default audience → `cratestack-issued-tokens`, and every
`vaam-mobile`/`*.vaam.local`/`@vaam.store` literal in doc comments and test fixtures. Also dropped:
the downstream `error-kit` dependency (a CBOR/JSON/COSE content-negotiation envelope this crate's
`require_signed_request` middleware and principal extractors used only for a plain
`{code, message}` error body) in favor of a small in-crate JSON helper
(`response::error_response`) built on `cratestack_core::CoolErrorResponse`, the framework's own
REST error shape.

**Also fixed in passing:** `IdTokenVerifier::new`/`MultiIssuerJwksVerifier::new` both build a
`reqwest::Client` internally; under this workspace's `rustls-no-provider` reqwest feature that
panics at construction time unless a crypto provider is already installed process-wide. Both now
call the same `ensure_crypto_provider()` courtesy-fallback `cratestack-client-rust` already
established for the identical reason — a real gap the source crate didn't have to worry about
because its own application entrypoint happened to install a provider first.

**Test coverage added:** `middleware::require_signed_request` had no direct test in the source
crate; it now has three (missing `Authorization` header → 401, a validly signed request installs
the principal and reaches the handler, a tampered signature → 401), alongside the pre-existing
coverage this absorption carried over — canonical-request signing/verification (valid and
tampered/reused-nonce), SD-JWT selective-disclosure round-trips, JWKS-based JWT verification
(valid and tampered payload), and the cnf-bound proof-of-possession fallback (including the
revoked-device-resolver-is-authoritative regression).

No existing crate changed; this is purely additive.

### `migrate diff` now refuses a primary-key change on an existing table instead of silently emitting nothing, and two field-level `@id` on one model is rejected at parse time (#536)

Changing an existing table's `@@id([...])` — adding, removing, or reordering primary-key columns —
previously produced a completely empty diff: no operations, no error, no warning, letting the
schema and the database silently drift apart. `migrate diff`/`migrate baseline` now return a
structured `MigrateError::PrimaryKeyChanged` naming the table and the before/after key instead,
deliberately refusing rather than generating a half-designed migration: a correct primary-key
change needs constraint drop/recreate ordering, dependent foreign keys, and a data-safety story
for a populated table that the diff engine does not have. Separately, `@@id([a, b])` has always
been hard-rejected at macro expansion citing #136 (codegen still assumes a single scalar `@id`),
but the equivalent `a String @id` / `b String @id` spelling — two field-level `@id` attributes on
one model — validated cleanly and let `cratestack-migrate` silently emit a real multi-column
`PRIMARY KEY`, bypassing that same guard. `cratestack-parser` now rejects a second field-level
`@id` with the same #136 reasoning, so both spellings are refused consistently. Both changes are
purely additive refusals on constructs that either never reached codegen (`@@id([...])`, #136) or
validated cleanly by accident (two field-level `@id`); no existing valid schema is affected.

**Breaking (internal API):** `cratestack_migrate::diff`/`diff_projections` now return
`Result<Vec<Op>, MigrateError>` instead of an infallible `Vec<Op>`, so the refusal has somewhere
to go. Every in-tree caller (`cratestack-cli`'s `migrate diff`/`migrate baseline`, and every test
across `cratestack-migrate`/`cratestack-pg`) is updated; any out-of-tree direct caller of these two
functions needs the same `?`/`.expect(...)` treatment.

### Fixed a regression: renaming a primary-key column now migrates again instead of being refused as a primary-key change (#536)

A post-merge review of #536/#551 found that its new `PrimaryKeyChanged` refusal (above) compared
raw column *names* without resolving column-level `@rename(from = "...")` first, so renaming an
`@id`/`@@id([...])` column — a previously-working, fully-supported operation that lowers to a plain
`RENAME COLUMN` — was misdiagnosed as a primary-key change and refused outright. `RENAME COLUMN`
preserves whatever constraint already references the column on both backends, so the key's actual
structure (arity, order, logical identity) was never changing; only its name was. `diff::primary_key`
now resolves each previous-side key column through the same rename map `diff::columns` already
builds from `@rename(from = "...")` before comparing, extracted into a shared
`diff::columns::column_rename_map` helper so both call sites stay on one implementation. A genuine
reorder or a change to the key's column set is still refused exactly as before — resolving a rename
only changes a renamed column's *name* in the comparison, never its position.
### `cratestack-studio` no longer emits invalid SQL previewing a `Create`/`Update` on an `@version` model without a payload (#507)

A post-merge review of #553 found that `preview_sql`'s no-payload fallback (`sample_column_names`)
listed every scalar column, including `@version`, and then both the `Create` and `Update` branches
applied the version column a second time on top of that — seeding it to `0` again for `Create`, and
appending the `"version" = "version" + 1` bump again for `Update` — because that logic assumed
`@version` was never already present in the sample set (the way `collect_payload` already excludes it
from a real payload). The result was `INSERT INTO "t" ("id", "version", ..., "version") ...`, which
Postgres rejects with "column ... specified more than once" and SQLite rejects as a duplicate column
name, and two conflicting `SET` assignments to the same column on `Update`. Since Studio's preview
endpoint always calls `preview_sql` with `payload = None`, this broke SQL preview for every request
against every `@version` model on both the Postgres and SQLite backends. `sample_column_names` now
excludes `version_column` from the synthesized sample set, mirroring what the payload collectors
already did, so the version column is applied exactly once regardless of which branch produced it.

### CI now actually runs `cratestack-studio`'s four live-Postgres test files instead of silently skipping them (#507)

`crates/cratestack-studio/tests/{postgres_explain,postgres_routed_writes,postgres_row_keys,postgres_unsafe_writes}.rs`
are the decisive Postgres-backed coverage for Studio's data layer, but a coverage audit found the
`tests-studio` CI job set neither `CRATESTACK_TEST_DATABASE_URL` nor `CRATESTACK_USE_TESTCONTAINERS`,
so all four files skipped silently and reported `ok` on every run without ever touching a real
database — this is exactly how the duplicate-column bug PR #553 fixed shipped in the first place,
since its own regression test never actually executed in CI. Worse, three of the four files
(`postgres_explain`, `postgres_row_keys`, `postgres_unsafe_writes`) had never adopted the
testcontainers/`CRATESTACK_REQUIRE_DB` machinery `postgres_routed_writes` introduced for #507
itself, so turning those CI knobs on alone would have left them skipping forever; a new shared
`tests/support/pg.rs` (mirroring `cratestack-pg`'s and `cratestack-outbox`'s own test-support
modules) now backs all four files, and a dedicated `test-ci-studio-db` recipe runs them under
`CRATESTACK_USE_TESTCONTAINERS=1` as a second step in the `tests-studio` job (not a separate job,
so the Trunk UI build isn't paid for twice), with `CRATESTACK_REQUIRE_DB=1` turning a broken
Docker or a misconfigured run into a hard failure instead of a quiet skip.

## 0.7.12 (2026-08-11)


### New crate: `cratestack-outbox` — transactional outbox (absorption 2 of 3, phase 1b)

The transactional outbox pattern, absorbed from a downstream project's `events-kit`:
`OutboxClient::persist_in_tx` writes an event as an ordinary row inside the *caller's own*
Postgres transaction, so the event exists if and only if the business write that produced it
committed — closing the classic dual-write gap between "save the row" and "publish the event." A
separate snapshotter drains them via `OutboxClient::drain`, paging through events in `id`
(UUIDv7, insertion-order) ascending order via an opaque cursor; `axum_handler::{drain_handler,
gc_handler}` expose that drain, plus a retention sweep (`OutboxClient::gc_older_than`), as two
axum handlers with JSON/CBOR content negotiation.

Unlike the `cratestack-service` pilot, the source crate could not be ported as-is: it declared a
full `.cstack` schema and generated a typed `cratestack::Cratestack` handle via
`include_server_schema!(db = Postgres)`, purely to reach `.pool()` on it — every actual read and
write already ran raw `sqlx` against the table directly, because cratestack's typed
`Json<cratestack::Value>` column serialises a value in its externally-tagged wire form, which
does not match the plain-JSONB shape a downstream lake snapshotter expects. The generated
model's typed accessors and its `@@allow` policy check were never called from anywhere in the
source crate. Reaching for the macro would also have forced this crate to depend on the
`cratestack-pg` L5 facade — `include_server_schema!` is only reachable through it — for logic
that otherwise belongs at L2, and `docs/design/layering.md` §2's L5 rule ("a facade that grows a
function has stopped being a facade") already rules out folding this logic into `cratestack-pg`
directly. So the macro was dropped rather than ported: `cratestack-outbox` hand-writes its one
table directly against `cratestack-sqlx`, the same posture `cratestack-sqlx` itself already takes
for its own internal `cratestack_audit`/`cratestack_migrations` tables — a bare DDL constant
(`OUTBOX_EVENTS_DDL`) a caller copies into their own migration, plus hand-written queries against
it, going through `cratestack-sqlx`'s `run_in_isolated_tx_with_retries` and
`cool_error_from_sqlx` rather than the source crate's manual error-string mapping. The table is
renamed `cratestack_outbox_events` (from the source crate's bare `outbox_events`) to match that
same `cratestack_*` internal-table convention.

Layer assignment: `cratestack-outbox = 2` in `docs/adr/layers.toml` (ADR 0014) — its only normal
`cratestack-*` dependencies are `cratestack-core` (L1, `CoolError`/`TransactionIsolation`) and
`cratestack-sqlx` (L2), both `<= 2`, and nothing in the workspace depends on it. Unlike
`cratestack-service`, the `cratestack-sqlx` dependency here is unconditional rather than behind a
Cargo feature: this crate's only reason to exist is a Postgres transaction
(`OutboxClient::persist_in_tx` takes a `sqlx::Transaction<'_, sqlx::Postgres>` by construction),
so a feature gate would either always be on or produce an empty, non-functional crate when off —
the same posture `cratestack-sqlx`/`cratestack-redis` themselves already take for their own
backend dependency.

Also dropped while absorbing: the sibling `error-kit` dependency (a response-envelope crate with
a `meta`/COSE-body shape this crate's two handlers never used) in favor of a small in-crate
JSON/CBOR content-negotiation module; and the downstream `test-kit`/`VAAM_E2E_DATABASE_ADMIN_URL`
test harness, replaced with this workspace's own `CRATESTACK_TEST_DATABASE_URL` /
`CRATESTACK_USE_TESTCONTAINERS` convention (`tests/support/pg.rs`, copied from
`cratestack-pg`'s). No existing crate changed; this is purely additive.

### New crate: `cratestack-service` — service-bootstrap batteries (pilot absorption, phase 1b)

Every CrateStack-backed service ends up hand-writing the same handful of things that have
nothing to do with its schema: read the port from the environment, expose `/healthz` and
`/healthz/ready` for `kubectl`, install a `tracing_subscriber` before the first log line, and
serve the router. `cratestack-service` is a new, additive facade-adjacent crate that provides
all four, absorbed and generalized from two small internal helper crates (`telemetry-kit`,
`db-kit`) a downstream project had built for exactly this purpose because they are fused to
CrateStack's own trait system and can never be published standalone — they exist to fill a gap
the framework should arguably cover. This is the pilot for a larger absorption effort; two more
downstream crates (`events-kit`, `auth-kit`) are expected to follow the same shape.

`telemetry::init` wraps `tracing_subscriber` (env-driven filter, optional JSON output,
idempotent). `ServiceConfig::from_env` plus the `health` module provide an env-driven config
struct and a `/healthz`/`/healthz/ready` router whose readiness checks are opt-in — Redis and
object storage are only probed when their URL is actually configured, and a degraded dependency
now correctly returns HTTP 503 rather than 200 with a body field a kubelet probe never reads.
`run` installs request tracing and serves. Every environment variable this crate reads is
prefixed with a caller-supplied string (`ServiceConfig::from_env("AUTH", ...)` reads
`AUTH_SERVICE_HOST`, `AUTH_DATABASE_URL`, ...) — unlike the downstream code it was absorbed
from, this crate ships no fixed prefix, no default connection string, and no built-in
service-name-to-database-name table; those are application specifics, not framework surface.

The Postgres-specific pieces (`ServiceConfig::database_url`/`state`, the readiness Postgres
check, and the new `migrations` module — `migrations_from_dir`, loading an
`include_dir!`-embedded migration tree, plus a `run_migrations` convenience wrapper over
`cratestack-sqlx`'s existing `Migration`/`apply_pending`) sit behind a `postgres` Cargo feature,
on by default and named after `cratestack-pg`'s own feature of the same shape. Disabled
(`default-features = false`), this crate has no `cratestack-sqlx` — and therefore no `sqlx` — in
its dependency graph at all (verified via `cargo tree`), so a `cratestack-api` or
`cratestack-sqlite` consumer can use the config/health/telemetry/run surface without inheriting a
database binding their chosen facade deliberately excludes.

Layer assignment: `cratestack-service = 2` in `docs/adr/layers.toml` (ADR 0014) — its only real
`cratestack-*` dependencies are `cratestack-core` (L1) and, feature-gated, `cratestack-sqlx`
(L2), and nothing in the workspace depends on it (it's a leaf, consumed directly by application
binaries, the same posture every facade already has). No existing crate changed; this is purely
additive.

### `Forwarded`/`X-Forwarded-For` are now honored only from a configured trusted proxy — breaking (#415)

`enrich_context_from_headers` — public, re-exported as `cratestack::enrich_context_from_headers`
— trusted `Forwarded`/`X-Forwarded-For` unconditionally when recording the audit `client_ip`,
so a direct client could forge the value that lands in the audit trail. It now takes the
trusted-proxy configuration and the verified socket peer explicitly, and only honors headers
from a peer the consumer has allowlisted.

**Breaking:** `enrich_context_from_headers(ctx, headers)` is now
`enrich_context_from_headers(ctx, headers, trusted_proxy: Option<&TrustedProxyConfig>, peer:
Option<SocketAddr>)`. `parse_client_ip(headers)` is now `parse_client_ip(headers, max_hops:
usize, header: ForwardedHeader)`. `router()`'s own signature is unchanged (Option A′ — see
`docs/design/trusted-proxy-client-ip.md`).

**Migration.** Deployments behind a reverse proxy that rely on `Forwarded`/`X-Forwarded-For`
being recorded as audit `client_ip` must, after upgrading:

1. Serve via `.into_make_service_with_connect_info::<SocketAddr>()`.
2. Apply `.layer(axum::Extension(TrustedProxyConfig::trusting([<proxy IPs/CIDRs>]).max_hops(N)))`
   on **every** router the app serves — including the gRPC router (`into_router()`) for
   `transport grpc` schemas, which is a separate `axum::Router` instance not covered by
   protecting `router()` alone.
3. If the deployment's proxy emits RFC 7239 `Forwarded` rather than the legacy
   `X-Forwarded-For` (uncommon — most proxies emit XFF), additionally call
   `.forwarded_header(ForwardedHeader::Forwarded)` on the config. **Only one of the two headers
   is ever honored**, defaulting to `X-Forwarded-For`; see below.

Without both (1) and (2), `client_ip` is `None` (or the proxy's own address) rather than the
client's — the safe default, never a guess and never a trusted-by-default header. When that
combination is detected — a `TrustedProxyConfig` applied with no `ConnectInfo` peer ever
arriving — a `tracing::warn!` (logged once per process, not per request) now flags it, so the
misconfiguration is discoverable in logs rather than silently degrading `client_ip` to `None`
forever.

`max_hops` counts **right-to-left** — in from the end of the chain nearest the trusted proxy,
not the `max_hops`-th entry from the left. A left-to-right reading re-opens the exact spoofing
gap this change closes for any chain longer than one hop.

**Only `X-Forwarded-For` is honored by default; `Forwarded` requires an explicit opt-in.** RFC
7239 `Forwarded` and the legacy `X-Forwarded-For` are alternatives, not complements — a real
proxy (nginx, an AWS ALB, HAProxy's defaults) emits one or the other, never both meaningfully.
An earlier draft of this change inspected `Forwarded` first, unconditionally, whenever it was
present — since almost no real proxy ever sets that header, an attacker could add an entirely
unvalidated `Forwarded` header and have it silently override a legitimate, hop-counted
`X-Forwarded-For` chain, defeating the trust check outright. `TrustedProxyConfig` now takes a
`forwarded_header: ForwardedHeader` (`XForwardedFor` by default; `.forwarded_header(Forwarded)`
opts a deployment into the RFC 7239 header instead) and only that one header is ever inspected.

**The selected hop is validated as a real IP address before being recorded.** Neither
`parse_client_ip` nor `enrich_context_from_headers` previously checked the resolved value
against `IpAddr::from_str` — a malformed or spoofed string (not even a valid address, e.g.
`666.666.666.666`), or an unstripped port suffix (`10.0.0.5:5678`), could land in the audit
trail verbatim. The selected hop is now parsed as an `IpAddr` (handling a port-suffixed IPv4
address, bracketed IPv6 with or without a port, and RFC 7239's quoted-string `for="..."` syntax)
before being recorded; on failure this falls back to the verified socket peer if trusted, or
`None` otherwise — never an unparseable string.

**Duplicate header occurrences are merged, not first-wins.** RFC 7230 §3.2.2 makes repeated
list-type header lines semantically equivalent to one comma-joined value. `HeaderMap::get` only
returns the first occurrence; a proxy that appends its hop as a *second* `X-Forwarded-For`
header line (rather than extending the first) had that value silently dropped in favor of
whichever line an attacker sent first. Every occurrence of the selected header is now
concatenated, in wire order, before the chain is walked.

This PR enables the idempotency/rate-limit `ConnectInfo<SocketAddr>` fallback (already shipped
for #416) to actually engage in practice, for deployments that apply the migration above — it
does **not** close #416 itself. #416's acceptance criteria require the *default* configuration
(no operator action) to never place distinct callers in a shared namespace, and the default
still collapses unauthenticated callers onto `"anonymous"` unless an operator wires
`into_make_service_with_connect_info`. #416 stays open.

### Generated servers now enforce request/batch/response size bounds (#413) — breaking

The generated Axum surface had three independent missing limits on the same request path: `/rpc/batch`
decoded and dispatched an unbounded number of frames, no layer capped the size of an inbound request
body, and four `axum::body::to_bytes(response.into_body(), usize::MAX)` call sites in the RPC binding
buffered responses without limit. Individually survivable; together, a single oversized batch body could
multiply the per-frame `authenticate()` + policy + dispatch cost (identical to a unary call) by however
many minimal frames fit in an unbounded body, with each frame's response then buffered without limit too.

- **`/rpc/batch` frame cap.** Rejected before the per-frame dispatch loop runs (zero frames dispatch on an
  over-limit batch — not truncated to the first `BATCH_MAX_ITEMS`), matching the same `1000`-frame ceiling
  and `CoolError::Validation` error shape `cratestack-sqlx`'s and `cratestack-rusqlite`'s own batch-size
  guards already use.
- **Request body limit — makes an existing implicit limit explicit, not a new one.** `router()` and
  `rpc_router()` (both generated per schema) now take an explicit `body_limit_bytes: usize` parameter,
  applied once via `axum::extract::DefaultBodyLimit::max(..)`. The new
  `cratestack_core::DEFAULT_BODY_LIMIT_BYTES` constant is **2 MiB — deliberately matching axum's own
  built-in `Bytes` default**, which every generated handler already extracted against (`axum-core`'s
  `Bytes: FromRequest` refuses bodies over 2 MiB with no layer required at all). This makes the change
  **provably a no-op at runtime**: it names, documents, and makes overridable a limit that was already
  there and already enforced, rather than silently tightening what an existing deployment can send. See
  `docs/design/request-response-size-bounds.md` Decision 2 for the full reasoning (an earlier
  implementation pass set this to 1 MiB before that doc was consulted; corrected to 2 MiB once it was).
  **This is a genuine parameter, not a default a consumer re-layers on top of afterward** — re-layering
  `DefaultBodyLimit` on a `Router` that already has one baked in does not work in either direction
  (verified empirically; see the design doc and `crates/cratestack-core/src/limits.rs`'s module doc) — a
  deployment needing a larger limit passes a larger `body_limit_bytes` to `router(...)`/`rpc_router(...)`
  instead. `model_router()`/`procedure_router()` (the lower-level constructors `router()` merges) are
  unchanged and remain unbounded when called directly, matching their existing signatures.
- **Response-rebuffer bound.** The four `to_bytes(.., usize::MAX)` sites in
  `crates/cratestack-axum/src/rpc/{batch,error_encode,grpc_bridge,codec_helpers}.rs` now use
  `cratestack_core::MAX_RESPONSE_REBUFFER_BYTES` (8 MiB — 4× the request default, with headroom for a
  response that legitimately echoes a request payload plus server-added columns). Every site already
  matched on `to_bytes`'s `Result`, so exceeding the bound degrades to the existing synthesized
  `CoolError::Internal`/error-frame path, not a panic.

**Migration:** the *function signature* of `router(db, registry, codec, auth_provider)` and
`rpc_router(db, registry, codec, auth_provider)` is breaking — every call site needs a fifth argument to
compile against the new version, and `cratestack::DEFAULT_BODY_LIMIT_BYTES` is the value that reproduces
today's runtime behavior exactly (no request that succeeds today starts failing at the default). A
deployment that has already worked around axum's implicit 2 MiB `Bytes` cap for a specific large-payload
endpoint should pass a larger `body_limit_bytes` explicitly, now that the limit is named and real rather
than an axum implementation detail.

**Flagged, not changed:** `DEFAULT_BODY_LIMIT_BYTES` and `MAX_BODY_BYTES` (the idempotency middleware's
own request-buffering cap) are now numerically equal — both 2 MiB. Traced through the actual mechanism,
`axum::body::to_bytes(body, limit)` is literally `Limited::new(body, limit).collect()`, the same
`http_body_util::Limited` primitive `DefaultBodyLimit`'s `Bytes` extractor itself builds on — so there is
no body size where the two disagree on accept/reject; they're the identical check running twice for a
request that also carries an `Idempotency-Key`. The only observable difference for that narrow request
class is which layer rejects first and therefore which error shape a client sees (a custom 400 from
`IdempotencyService` vs. axum's raw 413) — not a coverage gap. Full trace in
`docs/design/request-response-size-bounds.md`'s coherence note. `MAX_BODY_BYTES` itself is unchanged.

### `cratestack-macros`: `resolver = "1"` removed — no more workspace-wide cargo warning (#497, #525)

`crates/cratestack-macros/Cargo.toml` carried a `resolver = "1"` that made **every** `cargo`
invocation anywhere in the workspace emit `warning: resolver for the non root package will be
ignored`, for every contributor and every CI job. Cargo genuinely ignores the field for the real
workspace build; its only effect was on the synthetic mini-workspace `trybuild` generates per
fixture, where resolver 1's unified feature pools papered over `cratestack-core` selecting no
decimal backend and tripping the "enable exactly one" `compile_error!`.

Removing the `NEITHER`-selected arm (#505, this release) removed the reason the field was
load-bearing, so it is simply deleted — one manifest, 56 deletions, no replacement mechanism
needed. `cargo test -p cratestack-macros --test ui` and `--test ui_semantic` still pass with
their full fixture counts, and `.ci/feature-matrix.sh` still fails when a `cratestack-core` edge
is deliberately re-pinned, so the guard that made this risky is verified intact rather than
assumed.

## 0.7.11 (2026-08-11)

### `cratestack-core`: selecting no decimal backend is no longer a hard compile error (#505, #521)

`cratestack-core` used to hard-fail with `compile_error!("enable exactly one decimal backend
feature — decimal-rust-decimal or decimal-bigdecimal")` whenever a consumer built it (directly
or transitively) with `default-features = false` and neither `decimal-rust-decimal` nor
`decimal-bigdecimal` selected. That bit a consumer that legitimately narrows its dependency graph
this way and never uses a `Decimal`-typed field at all — e.g. `cratestack-api` (`provider =
"none"`, no `model` blocks) — forcing it to name a decimal backend it never touches. The break
was invisible in a `cargo check --workspace` run (feature unification from other workspace
members hid it) until the affected crate was built alone — exactly what happened in the field
(ADORSYS-GIS/webank-services#279).

Selecting *both* backends at once is still a hard `compile_error!` — that half of the invariant
is unchanged and stays a graph-wide constraint (documented in `cratestack-core`'s crate-level
rustdoc and in `CLAUDE.md`): two independent dependents in the same build, each individually
well-formed and each deliberately choosing a different backend, can still force an unbuildable
combined graph. Making the two backends genuinely additive (or moving the choice off Cargo
features entirely) remains open, unaddressed by this change, and reserved for a future,
maintainer-scoped design decision.

**What actually changed:** `cratestack-core::Decimal` (and everything in this crate and its
downstream SQL layer that references it unconditionally — `cratestack-core::validate_range_decimal`,
`cratestack-sql::SqlValue::Decimal`, `cratestack-sql`'s `IntoSqlValue for Decimal`, and the
matching bind/decode arms in `cratestack-rusqlite` and `cratestack-sqlx`) is now `#[cfg]`-gated on
"a decimal backend is selected", the same pattern throughout. With neither backend selected,
these symbols simply don't exist on the public surface instead of hard-erroring the whole build —
a consumer that never references `Decimal`, directly or via a schema with no `Decimal`-typed
field, now builds cleanly across every facade (`cratestack-pg`, `cratestack-api`,
`cratestack-sqlite`, `cratestack-client`, plus `cratestack-axum`/`cratestack-studio`), even under
`--no-default-features`. A consumer that *does* try to use `Decimal` without picking a backend
now gets a plain rustc "cannot find type/variant `Decimal`" from wherever the reference lives,
instead of the old, single, clearer `compile_error!` naming the missing choice — a diagnostic
regression accepted in exchange for not hard-failing every backend-agnostic consumer.

No consumer-visible signature or behavior change for anyone who already selects a decimal backend
(the default, `decimal-rust-decimal`, or the opt-in `decimal-bigdecimal`) — this only affects
builds that previously hit the removed `compile_error!`.

### `AuditSink` gets a real installation path (#473, #517)

`cratestack_core::AuditSink` (plus `NoopAuditSink`/`MulticastAuditSink`) has existed since
before this release, but had nowhere to be installed: a consumer could construct a sink and had
no way to hand it to the runtime, and `AuditSink::record` was never invoked anywhere in the
workspace — `cratestack-sqlx/src/audit.rs`'s own module doc claimed fan-out "goes through
`AuditSink`" while that was, in fact, dead code.

`SqlxRuntime` now carries an installable `Arc<dyn AuditSink>` (default `NoopAuditSink`, so
existing `SqlxRuntime::new(pool)` callers see no behavior change), installed via
`SqlxRuntime::with_audit_sink` or, for schema consumers, the macro-generated
`CratestackBuilder::with_audit_sink` — the same shape `IdempotencyStore`/`RateLimitStore` use.
Every `@@audit` write path (`create`/`update`/`delete`/`upsert`, their `_many` and batch
variants) now fans the event out to the installed sink *after* its owning transaction commits,
never from inside it: the in-database `cratestack_audit` row remains the sole in-transaction
write and source of truth (unchanged, no double-write), and a sink is never invoked for a
mutation that ultimately rolled back. Sink errors are logged (`tracing::warn!`), not propagated
— by the time the sink runs, the mutation already committed, so failing the caller's request
over a downstream projection hiccup would be strictly worse than a best-effort delivery.
`run_in_tx` variants (caller-managed transaction) do not fan out, mirroring the existing event
outbox, which has never drained from `run_in_tx` either. **This is a real gap, not just a
deferral**: there is currently no way for a `run_in_tx` caller to opt into sink fan-out
themselves — the dispatch helper is crate-private and no `run_in_tx` variant returns the
`AuditEvent` it would need — so a caller chaining `run_in_tx` calls across a caller-managed
transaction (see `crates/cratestack-pg/tests/banking_chained_audit_tx.rs`) gets the
in-transaction `cratestack_audit` row on commit but a real installed `AuditSink` observes
nothing for that transaction, silently. Worth its own follow-up issue; see
`crates/cratestack-sqlx/src/audit/sink.rs`'s doc comment for the full reasoning. Dispatch is
also sequential, not concurrent, so the added latency of a slow sink is per-row on
`update_many`/`delete_many`/batch paths, not per-request.

### `cratestack-studio`: refuse silent `@version`/`@@emit` bypass on `[target.db]` writes — breaking (#516, cratestack#507)

A write through `cratestack studio` against a `[target.db]` target went straight to SQL: it never
bumped a model's `@version` column and never wrote a `cratestack_event_outbox` row for an
`@@emit`-annotated model, and neither omission was reported anywhere — the request returned `200`
with the updated row. Both consequences are silent and outlive the request: a stale `@version`
still satisfies a later `if_match`, so optimistic concurrency does not fail-safe, it silently does
not apply; and `@@emit` side effects (for example customer-facing delivery webhooks) never fire,
with no trace that one was skipped.

Studio now refuses `POST`/`PATCH`/`DELETE` on a `rw` `[target.db]` target against any model that
declares `@version` or `@@emit(...)`, returning `403 UNSAFE_DB_WRITE` and naming the specific
attribute(s) that triggered the refusal, unless the target sets `allow_unsafe_writes = true` in
`studio.toml`. The refusal runs in the HTTP handler (`require_safe_write`,
`crates/cratestack-studio/src/api/records/guards.rs`) before any `DataSource` call, so it applies
identically to Postgres- and SQLite-backed targets, and models with neither annotation are
unaffected either way. A write allowed only because a target opted in is also loud after the fact,
not just at the moment the config flag is set: it logs a `tracing::warn!` naming the target, model,
and skipped annotation(s), and `AuditEntry` gains an `unsafe_write: bool` field (default `false`,
`#[serde(default)]` so a pre-upgrade JSONL audit sidecar still replays cleanly) so `GET /api/audit`
and the sidecar can distinguish a bypass write from an ordinary one.

The `@@allow` half of the original report — an unauthenticated `[target.db]` read returning a
`@sensitive` field in cleartext — is deliberately left alone here; it is arguably intended for a
direct-DB admin tool and is tracked separately for a maintainer decision, not fixed unilaterally in
this change. Likewise, routing `[target.db]` writes through the same descriptor path the generated
server uses (so `@version`/`@@emit` would actually apply, rather than being refused) remains
unimplemented and is left for a future, larger change.

**Migration.** Any existing `rw` `[target.db]` deployment whose schema declares a model with
`@version` or `@@emit(...)` will start getting `403 UNSAFE_DB_WRITE` on `POST`/`PATCH`/`DELETE`
against that model through Studio. Add `allow_unsafe_writes = true` under that target's
`[target.db]` block in `studio.toml` to keep the previous (silent-bypass) behavior, or leave it
unset and route those writes through `[target.api]` instead, where `@version`, `@@emit`, and
`@@allow` all apply exactly as declared in the schema. Reads and `[target.api]`-only targets are
unaffected either way.

### Per-procedure `@status(<code>)` for REST success responses (#407, #511)

`generate_procedure_axum_handler` hardcoded `axum::http::StatusCode::OK` for every procedure's
`Ok(...)` response, with no schema-level way to declare a different 2xx status (e.g. `202
Accepted` for a submit-and-acknowledge procedure whose real verdict arrives later via webhook).
A schema author can now write:

```
procedure submitKycDocument(args: SubmitKycDocumentInput): KycPresignReply
  @status(202)
```

`cratestack-parser` validates the argument is a real `200..=299` status at schema-compile time
(anything outside that range, or on a `transport rpc` schema — see below — is rejected with a
clear diagnostic, not a runtime surprise); `cratestack-macros` threads the declared status into
`result_encoder` for the unary, `TypeArity::List`, and `@stream` branches alike, replacing the
previously-hardcoded literal in all three. Absent the attribute, codegen is byte-identical to
before (the pre-existing cratestack#283 pinned-token regression test is unchanged). Error
responses are untouched either way — `CoolError`'s own status mapping governs `Err(...)`
unconditionally, independent of `@status`.

`@status` is REST-only and is rejected at schema-compile time on `transport rpc` schemas: RPC
unary dispatch shares the exact same generated handler REST uses, so an unrejected `@status`
there would silently become wire-visible on the RPC response too. `transport grpc` is
unaffected either way — tonic's gRPC status model never reads the inner HTTP status this
attribute controls, so the combination is inert, not wrong, and stays allowed.

Known limitation, left for a follow-up rather than silently narrowed here: `@status(204)` is
accepted by the `200..=299` range check, but the REST encoder always serializes and attaches a
response body regardless of declared status, so a declared `204` currently produces a
`204 No Content` response that carries a body — a protocol violation per RFC 9110 §15.3.5.

### Typed Rust client can read response headers — `*_with_response` methods (#493, #510)

`decode_typed_response` (`cratestack-client-rust/src/client/decode.rs`) read `response.headers`
only to find `Content-Type`, then returned the decoded body alone — every typed call built on it
(`get`/`post`/`patch`/`delete`, and the generated `<Model>Client`'s `list`/`get`/`create`/`update`/
`delete`) discarded every response header. For any `@version` model, that made the typed client
structurally unable to do a concurrency-safe `PATCH`: CrateStack's optimistic-locking contract
requires `If-Match` on that verb, with the current version handed back as `ETag` on `GET` — so
the required round trip, `GET` → read `ETag` → `PATCH` with `If-Match`, had no typed path through
its middle step. The same gap hid `Idempotency-Replayed` (on a replayed create) and `Retry-After`
(on a `429`) from a typed caller. **Note:** `DELETE` is not part of that contract — the server
does not currently enforce `If-Match` on `DELETE` for any model, versioned or not (see below).

Added a `TypedResponse<Output> { value, status, headers }` (with a case-insensitive
`.header(name)` accessor, plus `.header_values(name)` for the rare header that legitimately
repeats, e.g. `Set-Cookie`) and a parallel `*_with_response` method next to every existing typed
method: `CratestackClient::{get,post,patch,delete}_with_response`, and on the generated REST
`<Model>Client`, `get_with_response`/`update_with_response`/`delete_with_response`. Purely
additive — `decode_typed_response` is now implemented in terms of a new
`decode_typed_response_with_metadata`, but keeps its exact original signature and behavior, so
every existing call site (including every already-generated client) keeps compiling and behaving
identically with no changes required.

`delete_with_response` ships alongside `get_with_response`/`patch_with_response` for surface
symmetry (status and headers on every write, not just versioned ones — useful for e.g. reading a
`Retry-After` on a `429`), but unlike `patch_with_response`, sending `If-Match` on a `DELETE` has
**no concurrency-safety effect today**: the server accepts and ignores it. Server-side `If-Match`
enforcement on `DELETE` is a real gap in CrateStack's optimistic-locking story — deliberately
*not* implemented here, since it is a separate feature decision outside this issue's scope, and
reported for its own follow-up issue instead.

Scoped to REST transport. RPC transport (`transport rpc`) has no `ETag`/`If-Match` handling
anywhere server-side — a schema-versioned model's concurrency control there, if any, would need
to travel through the request/response body, not an HTTP header — so there is nothing to wire on
the RPC client's `BatchableCall` surface for this issue. Projection reads (`get_view`/`list_view`/
`list_view_paged`) and `create_with_response` on the generated model client are also left
out-of-scope: the acceptance-driving round trip is `GET` → `ETag` → `PATCH` with `If-Match`, which
`get_with_response`/`update_with_response` cover in full; a create-side `Idempotency-Replayed`
reader is still reachable today via the (now also additive) `CratestackClient::post_with_response`
directly, just not yet wrapped by the generated `<Model>Client::create_with_response`.

Verified: `cargo test -p cratestack-client-rust` (unit coverage of
`decode_typed_response_with_metadata` against hand-built responses, including an `ETag`-shaped
header and a case-insensitive lookup; a real-HTTP-server integration test in
`tests/typed_response.rs` proving `get_with_response` → `ETag` → `patch_with_response` with
`If-Match` round-trips end-to-end, a 412-on-stale-`If-Match` case, and that the plain
`get`/`patch` methods are unchanged) and `cargo test -p cratestack-client` (a new
`tests/generated_client_versioning.rs`, using a schema borrowed verbatim from
`cratestack-pg/tests/fixtures/banking_versioning.cstack`, proving the *generated* `<Model>Client`
reaches the same round trip, not just the underlying runtime).

### `Value` serializes untagged on the wire, matching what it already persists — breaking (#506)

`cratestack_core::Value` derived `Serialize`/`Deserialize`, which emits serde's
externally-tagged enum representation. `Value::String("foo")` went on the wire as
`{"String":"foo"}` rather than `"foo"`, and an empty map as `{"Map":{}}` rather than `{}`.
cratestack#162 / #395 fixed that for a schema `Json` **column** by routing persistence through
`Value::to_plain_json`, but only for the column — every other path still carried the tag:
procedure arguments and results typed `Json`, auth claims, audit payloads, RPC error details.

The practical cost landed on consumers. A `Json?` procedure argument rejected `"foo"` and
required `{"String":"foo"}`, so every caller hand-wrote the tag at every call site, and every
generated Dart and TypeScript client inherited a shape no other JSON or CBOR producer emits.
The persisted shape and the wire shape disagreed for the same value.

`Serialize`/`Deserialize` are now hand-written and untagged (`cratestack-core/src/value/codec.rs`).
`serde_json::to_value(&value)` now produces exactly `value.to_plain_json()`, and
`deserialize_any` accepts whatever a self-describing format hands over. `to_plain_json` /
`from_plain_json` are kept: they are infallible and total (substituting `null` for a NaN float,
which the persistence layer relies on) and they make the on-disk contract explicit at the call
site rather than implicit in a serde impl.

Two format-specific details, both measured against the first-party backends rather than assumed:

- **`Null` serializes via `serialize_none`, never `serialize_unit`.** `minicbor-serde` encodes
  `()` as `0x80` — an empty *array*, not RFC 8949 null — while `None` correctly encodes as
  `0xf6`. `serialize_unit` would have put that non-conformant shape on the wire for any
  `Value::Null` nested in a list or sent as a bare argument. This matches the choice
  `ProjectedValue::Null` already makes for the same reason (#430).
- **`Bytes` branches on `is_human_readable()`.** Binary formats get a native byte string
  (CBOR `0x44 de ad be ef`) and round-trip losslessly. Human-readable formats get the same
  base64 string `to_plain_json` already writes, and inherit the same documented asymmetry —
  a JSON string always decodes back as `Value::String`, because nothing distinguishes base64
  from ordinary text.

**Migration.** Anything that persisted a `Value` through its serde impl rather than through
`to_plain_json` — a custom `AuditSink`, a Redis-backed store — will read old tagged rows as
`Value::Map` with a single variant-named key. Redis-backed state self-heals on TTL expiry.
Callers that hand-wrote the tag to satisfy the old wire format must stop: send `"foo"`, not
`{"String":"foo"}`. Regenerate Dart/TypeScript clients.

### `cratestack-codec-cbor`: corrected a false claim in the encoder comment

The comment asserted that `minicbor-serde` reports `is_human_readable() == true`. It reports
**false** — verified by encoding a probe type whose `Serialize` echoes the hint, which emits
`0xf4`. `cratestack-axum`'s `projection.rs` (#430) already documented the correct behavior, so
the two disagreed. The comment also still described the `Value::Null`-stripping workaround that
#430 removed. No behavior change; the code was right and the comment was wrong.

### Pluralizer gains the standard English `y -> ies` rule — breaking (#504, #509)

`cratestack_core::route_naming::pluralize` (and, via it, `cratestack-migrate::naming::table_name`)
had no `y -> ies` case: any model name ending in a consonant + `y` derived the wrong plural —
`category` -> `categorys`, `webhook_delivery` -> `webhook_deliverys` — instead of the
grammatically correct `categories` / `webhook_deliveries`. This wasn't just cosmetic: the derived
name is the actual SQL table the generated model client queries, so a consumer who hand-wrote a
migration using the correct English plural got `relation "webhook_deliverys" does not exist` the
moment the generated client touched that model — a real production defect downstream
(webank-services' `adminGetWebhooks`; see cratestack#504's linked ADR).

`pluralize` now applies the standard rule: consonant + `y` -> `ies` (`category` -> `categories`);
vowel + `y` (`day`) or anything else -> plain `+s`. `cratestack-migrate::naming::pluralize`, a
second hand-synced copy of the same function that had already drifted apart from this one, is
deleted; `cratestack-migrate::naming::table_name` now calls `cratestack_core::route_naming::pluralize`
directly, so there is exactly one implementation to keep correct going forward.

This changes both generated REST route segments and generated table names for **every**
model/view whose name ends in a consonant + `y`. It does *not* touch
`cratestack-client-typescript::naming` or `cratestack-client-dart::idents`, the two SDK
accessor/method-name generators (`db.categories()`, `useCategories()`) — they already implement
the correct consonant/vowel rule and were deliberately out of scope here.

**Migration.** This is a breaking change to generated table names and REST routes for any schema
with a model/view name ending in a consonant + `y` (`Category`, `Delivery`, `Entry`, `Query`,
...). `cratestack-migrate`'s diff engine matches tables **by name only** and never infers a
rename (`crates/cratestack-migrate/src/diff.rs`) — running `cratestack migrate diff` against a
schema with a deployed `categorys` table, without further action, emits `DropTable(categorys)` +
`CreateTable(categories)`, and applying that migration **destroys the table's data**. Before
running `migrate diff` after upgrading past this change, declare
`@@rename(from = "<old_table_name>")` on every affected model (e.g.
`@@rename(from = "categorys")` on `model Category`) so the diff engine emits
`ALTER TABLE ... RENAME TO ...` instead — verified end-to-end by
`crates/cratestack-migrate/src/emit/postgres/tests/renames.rs`'s
`pluralization_change_with_rename_marker_is_a_rename_not_drop_and_create` test (and its sibling
`..._without_rename_marker_drops_and_recreates`, which pins down the destructive default if this
step is skipped). Any generated Dart/TypeScript/Rust client built against the old route segment
for such a model will 404 against a server built with this fix, and vice versa, until both sides
are rebuilt together.

### CI, tooling, and internal fixes

`grpc/service.rs`'s five CRUD arm builders (`build_get_arm`/`build_delete_arm`/`build_create_arm`/
`build_update_arm`/`build_list_arm`) each independently reimplemented the same per-arm marker
struct, `UnaryService` impl, and `CoolError`-to-`tonic::Status` mapping, differing only in which
dispatch fn to call and how many arguments to thread through. Deduplicated into a shared
`build_unary_arm(ArmSpec)` helper; generated output is unchanged — verified byte-identical via
`cargo expand` before and after, including a paged-list and a create-disallowed fixture the
existing test suite didn't otherwise exercise (#524).

CI now actually runs `cratestack-pg/tests/decimal_bigdecimal_backend.rs`, the live-Postgres
`decimal-bigdecimal` round-trip test #495/#496 added but never wired into a job: `tests-db` only
built `cratestack-pg` under its default feature set, and `.ci/feature-matrix.sh` only ever ran
`cargo check`, never `cargo test`, so a runtime regression in that codec/bind path would have
passed every existing gate silently (#520).

`just regen-examples` regenerates the two committed generated example clients
(`examples/flutter-riverpod/client`, `examples/react-vite-swr/client`) locally, reusing the exact
generator invocations `ci.yml`'s drift-check steps run so the recipe and CI can't copy-paste
diverge. Both example CI jobs' downstream steps (`cargo test`, `flutter analyze`/`test`, `pnpm
install`/`tsc`) now run and report their own pass/fail even when the drift check itself fails,
instead of being silently skipped behind it (#508).

The release-bump commit's `git add` staged the root `Cargo.lock` by name only, silently dropping
the four other lockfiles `just bump` also refreshes on disk (`crates/cratestack-studio-ui/Cargo.lock`
and the three standalone `examples/*-verification*/Cargo.lock` files, each its own `[workspace]`
root) — the exact gap that broke v0.7.10's own release PR (`facade-disjointness` failed with
`--locked` because one of those lockfiles was stale). Now staged via a glob pattern, closing the
gap structurally rather than chasing individual filenames (#503).

## 0.7.10 (2026-08-09)

### Per-call-site `ON CONFLICT DO NOTHING` for idempotent inserts (#487, ADR 0038 blocker B3)

`.upsert(..).run(..)` only ever emitted `INSERT ... ON CONFLICT DO UPDATE`. A model with any `upsert_update_columns` had no way to express "insert, or read back without mutating" — the fallback to a no-op `pk = EXCLUDED.pk` self-assignment only kicked in when `descriptor.upsert_update_columns` was empty, a property of the *model*, not the call site. Concretely: a cash-in claim inserting a `PENDING` row and treating a unique violation as "already in flight" would have a retry's blank values silently overwrite an existing `COMPLETED` row's `transfer_ref`/`new_balance_xaf`/`completed_at` — ledger corruption on retry, not a cosmetic gap. Consumers were hand-rolling `DO NOTHING RETURNING id` + a fallback `SELECT` to avoid exactly this.

`UpsertRecord` (from `cool.model().upsert(input)`) gains `.do_nothing()`, switching to a distinct builder (`UpsertRecordDoNothing`, mirrored for the `.bind(ctx)`-scoped delegate as `ScopedUpsertRecordDoNothing`) whose `.run()`/`.run_in_tx()` return `UpsertOutcome<M>` — `Inserted(M)` or `Existing(M)` — instead of a bare `M`, since a real `DO NOTHING` returns nothing on conflict and the caller needs "I inserted this" distinguishable from "this already existed and I left it alone." This is additive: `.upsert(..).run(..)` without `.do_nothing()` keeps its `Result<M, CoolError>` signature and DO UPDATE semantics unchanged.

Race semantics, spelled out in `UpsertOutcome`'s doc comment: the runtime always resolves the conflict target under the same `SELECT ... FOR UPDATE` row lock the DO UPDATE path already uses. If the probe finds an existing row, that lock guarantees it's still there at commit, so `Existing` is returned directly with no second statement — DO NOTHING genuinely never touches the row (no trigger fan-out, no `xmax` bump, no WAL), unlike the DO UPDATE path's no-op self-assignment fallback, which is a real (if degenerate) write. If the probe finds nothing, the actual `INSERT ... ON CONFLICT DO NOTHING RETURNING` still runs (not a plain `INSERT`) because "no row" from a `SELECT` doesn't lock anything — a concurrent transaction can still win the race. On that loss, the runtime performs one more locked read to hand back the row the other transaction actually committed; if *that* row is deleted before the fallback read completes (a second, narrower race), it surfaces `CoolError::Conflict` rather than inventing a result, and the caller retries.

The existing empty-`upsert_update_columns` no-op-self-assignment fallback in the plain DO UPDATE path is kept, deliberately not merged into `.do_nothing()`: it exists to make `RETURNING` resolve for a *model* shape (zero eligible update columns), while `.do_nothing()` is an explicit *per-call* opt-in independent of that shape, and the two have different storage-layer effects (no-op `DO UPDATE` still fires triggers/bumps `xmax`; genuine `DO NOTHING` doesn't). Merging them would either force every empty-`upsert_update_columns` model onto DO-NOTHING semantics for existing callers or make `.do_nothing()` pay for trigger fan-out it explicitly asked to avoid.

Scoped to `cratestack-sqlx` (Postgres) only. `cratestack-rusqlite` has an equivalent `INSERT ... ON CONFLICT DO UPDATE` upsert path (`render_upsert_with_conflict`) and SQLite supports `DO NOTHING RETURNING` too, but that backend's upsert is a single statement with no pre-probe (no policy/audit/event machinery to preserve, but also no existing "inserted vs. existing" discriminator to build on) — giving it the same capability is a materially different, smaller design left as follow-up rather than folded in here.

New PG-backed regression coverage in `crates/cratestack-pg/tests/upsert_do_nothing.rs`: a ledger-corruption reproduction (insert with real values, retry via `.do_nothing()` with blank values, assert the row is byte-for-byte unmodified — confirmed failing on `main`/028cdc5 via `.upsert().run()`, the only pre-#487 API, before this change existed to fix it), an `Inserted`-vs-`Existing` distinguishability test with audit/event-outbox assertions (no `Updated` event or audit row on the `Existing` branch), a same-fixture regression test that the plain DO UPDATE path is unaffected, and an empty-`upsert_update_columns` model case.

### Generated Dart and TypeScript clients get a real `Decimal` type (#498) — breaking

`cratestack-client-dart` and `cratestack-client-typescript` used to carry every `Decimal`-typed field as an opaque wire-format string — harmless for the default `decimal-rust-decimal` backend (which never emits scientific notation), but silently wrong once #495/#496 made `decimal-bigdecimal` (arbitrary precision, beyond `rust_decimal`'s ~28-29 significant-digit cap) a real, selectable server backend: `bigdecimal`'s `Display` switches to scientific notation past a magnitude threshold (`"0.0000001"` on `rust_decimal`, `"1E-7"` on `bigdecimal`, for the identical value), so the *string form* a Dart/TS client saw depended on which backend built the server, and neither SDK could parse, compare, or do arithmetic on the value at all — the exact case #495/#496's own PR flagged as unfinished business.

The maintainer's recorded decision (of the three approaches priced in #498's own ticket — wire canonicalization, a real client-side decimal type, or refusing the combination) is the middle one: give the SDKs a real decimal type, not change what the wire carries.

- **Dart**: `Decimal`-typed fields (including `DecimalFilter`'s comparison operands) are now `package:decimal`'s `Decimal` class, not `String`. `wire_decode.rs`/`wire_encode.rs` decode via `Decimal.parse` (accepts both plain and scientific notation into the identical value) and encode via `.toString()` (always plain positional notation, matching `rust_decimal`'s own `Display`). Every generated `pubspec.yaml` (default, riverpod, and gRPC presets — gRPC reuses the same generated model classes) gains a `decimal: ^3.2.6` dependency. Because Dart's `Model.fromWire`/`.toWire()` factories are the single decode/encode chokepoint every transport (REST, RPC, and gRPC's own message registry — `grpc_runtime/decode.dart.j2`'s `decodeMessage` hands a plain `Map` to the exact same `fromWire`) already routes through, this is a complete fix: gRPC's proto3 wire type stays `string` (unchanged, see below) but the in-memory value on every transport is a real `Decimal`.
- **TypeScript**: `Decimal`-typed fields are now `decimal.js`'s `Decimal` class (re-exported from the generated `models.ts` as a `DecimalJs.clone({ toExpNeg: -1e9, toExpPos: 1e9 })` — an unbounded-exponent clone, so `.toString()`/`.toJSON()` always emit plain positional notation too, for the same reason as Dart's `.toString()` choice). `decimal.js` is a `dependencies` entry (not `peerDependencies`, unlike `@tanstack/react-query`) in every generated `package.json` — every consumer needs a working `Decimal` implementation and there's no app-owned-singleton constraint the way there is for React/react-query, so nothing is gained by pushing the choice onto the app. Adds ~32 KB minified / ~13 KB minified+gzip, zero transitive dependencies (measured: `npm view decimal.js dist.unpackedSize` reports 284 KB unpacked; a local `terser` minify of the runtime file alone is 32,328 bytes, 12,860 gzipped).

  Unlike Dart, this package had **no decode/encode chokepoint at all** before this change — every response was a blind `JSON.parse`/codec-decode cast with `as T`, no runtime transform of any kind (a `DateTime` field is still a bare `string`, by design). A real `Decimal` instance needs an actual runtime replace of the wire string, so `models.ts.j2` gains a `decimalShapes` registry (one `DecimalShape { keys, nested }` entry per model/`type` the schema declares — `crate::decimal::build_decimal_shapes`), a `reviveDecimalFields(value, shapeName)`/`revivePagedDecimalFields(value, shapeName)` pair keyed by that registry, and a `reviveDecimalScalar(value)` counterpart for a return value that is itself `Decimal` (not wrapped in an object). Every generated decode call site — the `default`-preset REST (`rest-client.ts.j2`) and RPC (`rpc-client.ts.j2`) clients' `list`/`get`/`create`/`update` methods **and their `ProceduresApi`**, the `swr` preset's per-model functions (`models-rest.ts.j2`/`models-rpc.ts.j2`) **and its `procedures.ts`** — calls one of these unconditionally, keyed by the decoded type's own registry entry name (a name with no entry, e.g. a plain scalar/enum return, is a documented fast-path no-op, so this is a uniform, always-present `.then(...)` wrapper rather than the generator branching per call site). A relation-embedded `Decimal` field (a `Post.author.balance` shape) revives too, not just a flat field on the root — `reviveShaped` routes a nested field to *its own* type's shape via `nested`, recursively. `Decimal.prototype.toJSON` (an alias for `.toString()`) makes the *encode* direction (`JSON.stringify`, which both a REST request body and this package's default `jsonRpcCodec` go through) work automatically, with no generated glue needed. `DecimalFilter`'s comparison operands are `ComparableFilter<Decimal>` now; they never need decode-side revival since a `Where`/`FindMany` argument only ever travels outbound.

  **A real bug was caught and fixed by a second reviewer before this landed, not just theorized:** the first version of this scheme (`crate::decimal::DecimalReachability`) kept a single flat `Set<string>` of every `Decimal` field name reachable from a response's root type — its own fields *and* every relation's/`type`'s fields, unioned together — and matched it against a decoded response's keys at *any* nesting depth. That is unsound the moment two *different* reachable types can each contribute a field name to the same flat set: an `Order.total: Decimal` + related `Account.total: String` schema, `include`-ing the relation, either threw `[DecimalError] Invalid argument]` decoding a real (non-numeric) account reference or silently corrupted a numeric-looking one (`"00123"` -> `Decimal("123")`, losing its leading zeros) — reproduced empirically (`tests/fixtures/decimal_name_collision.cstack`, `tests/decimal_collision_regression.rs`), not just reasoned about. Replaced with the path-aware `decimalShapes` registry above: every type keeps its own `Decimal` field names in its own shape, never merged with another type's, so `Account.total` is only ever checked against *Account's* shape (which correctly has no `total` key).

- **gRPC (both SDKs):** `grpc/wire.rs` still maps `Decimal` to proto3 `string` on the wire (unchanged, matching `cratestack-proto::emit::scalar::map_scalar`). Dart's gRPC preset reuses the identical `Model.fromWire`/`.toWire()` factories the REST/RPC presets use (confirmed by generating a `transport grpc` schema with a `Decimal` field and running `flutter analyze`/`flutter test` — clean, including a real relation-embedded-field and procedure-return-type round trip), so it's not just non-broken, it's *correct*: proto3 carries a string, the in-memory value is a real `Decimal` — and, since Dart's decode always goes through a real per-field-typed `fromWire`, never a flat name-keyed set, it was never exposed to the collision class above either. TypeScript's gRPC-Web preset gains a dedicated `"decimal"` `GrpcWireKind` (`wire.rs`, `grpc-web-runtime.ts.j2`'s `encodeScalar`/`decodeScalar`/`zeroValue`) — same proto3 `string` wire bytes, decoded into a real `Decimal` (imported from `./models.js`) rather than the raw JS `string` an earlier draft of this change left it as; a probe schema (`transport grpc`, a `Decimal` field) both `tsc`-typechecks and round-trips a scientific-notation value through the real generated `encodeMessage`/`decodeMessage`, proven by a real `npx vitest run`. gRPC's own decode (`decodeMessage`) is per-message-type-scoped by construction (field descriptors are looked up per message, never name-matched across types), so it was never exposed to the flat-key collision class either.

**Breaking, on the default `decimal-rust-decimal` backend, whether or not a schema uses `decimal-bigdecimal` at all:** existing app code doing `model.amountField` and expecting a `string`/`String` now gets a `Decimal`/`decimal.js` `Decimal` instance instead. Migration: replace `String`/string-typed usage of a `Decimal` field with the respective library's API — Dart: `Decimal.parse(input)` to construct, `.toString()` to format, comparison operators/`compareTo` work directly; TypeScript: `new Decimal(input)`, `.toString()`, `.plus()`/`.minus()`/`.cmp()` etc. instead of raw arithmetic/string comparison. `DecimalFilter`'s `eq`/`ne`/`lt`/`lte`/`gt`/`gte`/`in` fields need the same treatment when constructing a `Where`/`FindMany` argument by hand.

Verified: `cargo test -p cratestack-client-dart -p cratestack-client-typescript` (generator/snapshot suites, all fixtures reviewed line by line, not just re-recorded); two new real-toolchain round-trip tests — `cratestack-client-dart/tests/decimal_round_trip.rs` (`flutter pub get` + `flutter test` against a generated package) and `cratestack-client-typescript/tests/decimal_round_trip.rs` (`npm install` + `npx vitest run`) — proving a value beyond `rust_decimal`'s capacity, in both plain and scientific notation, round-trips through the real generated `fromWire`/`toWire` (Dart) and REST client (TypeScript) with its value intact; `just verify-dart`/`just verify-typescript` (generation + `flutter analyze`/`tsc` against the `ci_rest`/`ci_rpc`/riverpod fixtures, none of which declare a `Decimal` field, so this also proves the `DecimalFilter`-only boilerplate change doesn't regress every existing generated package).

### `auth().isSystem()` — a system principal for server-internal reads and writes (#486, ADR 0038 blocker B1)

Model policies can now name a trusted system principal instead of only end-user claims: `@@allow("update", auth().isSystem() || subjectId == auth().subjectId)`. This is the half of #486's proposal being shipped now — the spike in #485 (closed, do-not-merge) also prototyped `@@internal(...)` route suppression, but that covers REST only and is a false guarantee under `transport rpc` (a "suppressed" route would still be reachable over RPC); the spike's own recommendation, followed here, was to ship `isSystem()` first since it alone unblocks the read-side problem route suppression does nothing for. `@@internal` is **not** part of this change.

Today, giving server code (procedures, workers, reconciliation jobs) a way to write through the ORM means adding an `@@allow("update", ...)` policy, which also opens a public CRUD route for that action — and an owner-scoped `@@allow("detail", subjectId == auth().subjectId)` denies a legitimate internal read, since a service caller carries no subject claim. Both push consumers toward hand-written raw SQL instead of the generated surface.

`isSystem()` is a term a policy **names**, not a bypass flag: `db.model().unchecked().update(...)` was explicitly rejected because it would move authorization out of the schema into scattered call sites, with nothing distinguishing a legitimate escalation from an accidental one. `cratestack_core::SystemContext::for_service("...")` is the only way to obtain a `CoolContext` that satisfies `auth().isSystem()`; it has no `From`/`TryFrom<CoolContext>` and no constructor accepting an existing (e.g. request-derived) context, and the backing flag is a private, `#[serde(skip)]` field on `CoolContext` — so no `AuthProvider` implementation, and no deserialized/wire-carried context, can ever produce one. **Fail-closed:** a model whose policies never write `isSystem()` gains nothing from a system caller — the predicate only ever satisfies a clause a schema author wrote down, proven by `model_that_never_names_is_system_denies_system_callers` (`cratestack-sqlx`) and `system_caller_is_denied_on_a_model_that_never_names_is_system` (PG-backed, `cratestack-pg/tests/system_principal.rs`). **Auditable:** `SystemContext::for_service` records the service name as both the `id` (`system:<service>`) and `service` claims, which flow unchanged into the existing `cratestack_audit` actor — no new audit machinery needed, see `system_write_is_captured_in_the_audit_trail`.

Wired through all three places a model read policy is evaluated: the create-path in-process evaluator (`cratestack-sqlx::query::support::create::evaluate_input_predicate`), the `QueryBuilder` pushdown used by row-scoped write authorization (`query::support::policy_predicate::push_policy_predicate`), and the SQL-string renderer used by `find_unique`/list reads (`render::policy_predicate::render_policy_predicate`) — this last one is why PG-backed coverage exists alongside the unit tests: it's the read path route suppression could never have fixed. `auth().isSystem()` is recognised in the model policy-term parser (`cratestack-macros::policy::model::term`) ahead of the generic builtin-call parser, which would otherwise misparse `auth()`'s own parens as the function call.

Verified: `cargo test -p cratestack-core -p cratestack-policy -p cratestack-macros -p cratestack-sqlx`, plus `cratestack-pg/tests/system_principal.rs` against a real Postgres (`just test-pg-only system_principal`), covering all five acceptance criteria — system-permitted where named (read and write), fail-closed where not named, non-system callers unaffected, audit capture, and an HTTP-request forgery attempt (a plausible "naively forward a client claim" `AuthProvider` bug) that still cannot produce a system context.

### A real `decimal-bigdecimal` backend (#495) (#496) — breaking

`decimal-bigdecimal` was removed in #464/cfde4e0 for being a dead `compile_error!` — declared but never implemented. This implements it for real: `cratestack-core::Decimal` is now `cfg`-gated per backend (`rust_decimal::Decimal` under `decimal-rust-decimal`, `bigdecimal::BigDecimal` under `decimal-bigdecimal`), with two `compile_error!`s enforcing that exactly one is selected — neither (the pre-existing check) and now also both (new: the two are mutually exclusive, so `--all-features` trips it again, this time for a real reason).

The two backends are not drop-in equivalents: `rust_decimal::Decimal` is `Copy`; `bigdecimal::BigDecimal` heap-allocates and is not. A workspace-wide audit for double-moves/implicit-copy reliance (source and tests) found exactly one real call site — `cratestack-sqlx`'s `push_bind_value` dereferenced a `&Decimal` to bind it (`*value`), which only compiles for a `Copy` type — fixed with `.clone()`, which degrades to a cheap bitwise copy under `decimal-rust-decimal` and a real allocation under `decimal-bigdecimal`. No `derive(Copy)` on any `Decimal`-carrying type exists anywhere in the workspace. Both backends implement `Clone`/`Debug`/`Display`/`FromStr`/`PartialEq`/`PartialOrd`/`Ord`/`Eq`/`Hash`/`Default`, so no other trait bound needed to change.

Making the swap reachable, not just possible in `cratestack-core` alone, meant widening #421's "one shared `default-features = false` dependency edge" pattern to the full transitive closure between a facade and `cratestack-core`: `cratestack-sql`, `cratestack-policy`, `cratestack-parser`, `cratestack-proto`, `cratestack-macros`, `cratestack-axum`, `cratestack-codec-cbor`, and `cratestack-codec-json` all gained the same `default-features = false` (at the workspace-dependency site) plus explicit per-consumer `decimal-rust-decimal`/`decimal-bigdecimal` forwards that `cratestack-core`/`cratestack-sqlx`/`cratestack-rusqlite`/`cratestack-client-rust` already had — a single crate left pinning `decimal-rust-decimal` anywhere in that closure re-forces it for the whole graph, since Cargo features are additive and unify globally. `cratestack-sqlx`'s `decimal-bigdecimal` feature forwards to `sqlx-core`/`sqlx-postgres`'s own (implicit, un-gated-by-name) `bigdecimal` features, giving `cratestack_core::Decimal` real `sqlx::Type`/`Encode`/`Decode` impls against Postgres `NUMERIC` under either backend through the exact same integration points (`push_bind_value`, generated `row.try_get(...)`) — neither of which names a concrete backend type.

`cratestack-pg`'s `postgres` feature previously forwarded `cratestack-sqlx/decimal-rust-decimal` unconditionally (the #421 fix, reasonable when there was only one backend to want). That's now removed: forcing a specific backend there would make `--features postgres,decimal-bigdecimal` request both backends on `cratestack-sqlx` simultaneously, hitting the new mutual-exclusion `compile_error!` — exactly the outcome this issue exists to avoid. `postgres` alone (no explicit decimal feature) is consequently a deliberate compile failure now; `.ci/feature-matrix.sh` asserts this explicitly so a future "fix" that silently re-adds the force gets caught.

**Breaking:** any consumer of `cratestack-pg`, `cratestack-api`, `cratestack-sqlite`, or `cratestack-client` using `default-features = false` must now explicitly select `decimal-rust-decimal` or `decimal-bigdecimal` — a bare `--no-default-features` (or `default-features = false` with no re-added decimal feature) that used to silently resolve to `rust_decimal` is now a `compile_error!`. `examples/no-database-verification` hit exactly this (`cratestack-pg` with `default-features = false`, the configuration `crates/cratestack-pg/README.md` documents) and needed an explicit `features = ["decimal-rust-decimal"]` re-add — see that example's own `Cargo.toml` comment for why the *host*-side `cratestack-core` (compiled in for the `cratestack-macros` proc-macro) has no other path to a backend even when a target-side dependency happens to request one.

One structural limitation found and left as an intentional workaround, not a design choice: `cratestack-macros/tests/ui.rs`'s `trybuild`-based compile-fail suite generates a synthetic crate that copies `cratestack-macros`' entire `[dependencies]` table (including `cratestack-core`) onto its own dependency list — separate from the proc-macro's own resolution of the same package — and `trybuild`'s feature-copying logic only preserves `dep:xxx` weak-optional-dependency forwards, silently dropping ordinary `"pkg/feature"` strings. The copied `cratestack-core` edge therefore never received a decimal-backend forward and hit the "neither selected" `compile_error!` for a test unrelated to decimals at all. Fixed by adding `resolver = "1"` to `cratestack-macros`' own `[package]` — genuinely ignored by Cargo for build purposes on this crate as a real workspace member (the root `[workspace] resolver = "3"` governs there regardless; only `trybuild`'s standalone synthetic mini-workspace obeys it, reuniting the two copies' feature resolution the way they did before this backend existed), but **not silent**: it emits `warning: resolver for the non root package will be ignored` on every `cargo check`/`build`/`test` invocation anywhere in the workspace (verified: even `cargo check -p cratestack-core`, an unrelated crate, prints it), because Cargo evaluates the full workspace manifest tree regardless of which package is targeted. That tradeoff — permanent, harmless build noise vs. a broken `trybuild` suite, given `trybuild` has no configuration hook to avoid this and hardcoding the decimal feature on the edge instead would re-open the exact leak #495 closes — is accepted for now; see `cratestack-macros/Cargo.toml`'s own comment for the alternatives considered and rejected.

`cratestack-cli`'s four remaining tool-crate dependencies (`cratestack-studio`, `cratestack-mock-wiremock`, `cratestack-client-dart`, `cratestack-client-typescript`) were plain `.workspace = true` edges with no `default-features = false`, so their own `decimal-rust-decimal` default stayed force-enabled regardless of what `cratestack-cli` itself requested — `cargo check -p cratestack-cli --no-default-features --features decimal-bigdecimal` hard-failed with a `compile_error!` that pointed nowhere near the real cause. Fixed for #496 by widening the same `default-features = false` + explicit-forward treatment to those four edges too; `cratestack-cli` now fully displaces `rust_decimal` under `decimal-bigdecimal`, closing the gap the original #495 PR left as out-of-scope.

**Cross-backend wire compatibility constraint:** ordinary `Decimal` values encode identically on the wire (CBOR and JSON) under either backend, but `bigdecimal` emits scientific notation (e.g. `"1E-29"`) for values past `rust_decimal`'s ~28-29 significant-digit capacity, which a `rust_decimal` peer cannot decode. Since the shipped Dart and TypeScript client SDKs only ever target the default (`rust_decimal`) backend, a `decimal-bigdecimal` server cannot safely use its extra precision when talking to them — see `crates/cratestack-core/README.md` and the facades' feature docs for the full deployment constraint.

Verified: `cargo check -p cratestack-pg --no-default-features --features postgres,decimal-bigdecimal`, `cargo check -p cratestack-client --no-default-features --features decimal-bigdecimal`, `cargo check -p cratestack-cli --no-default-features --features decimal-bigdecimal`, and `cargo tree -p cratestack-client --no-default-features --features decimal-bigdecimal -e features | grep rust_decimal` (prints nothing) all pass, plus a new live-Postgres round-trip test (`cratestack-pg/tests/decimal_bigdecimal_backend.rs`, `required-features = ["postgres", "decimal-bigdecimal"]`, mirrors `pgvector_feature_forwarding.rs`'s pattern) confirming both an in-range and a beyond-`rust_decimal`-capacity `Decimal` field round-trip through `NUMERIC` under the new backend without precision loss.

### A fourth facade, `cratestack-client`, for pure HTTP-client SDK crates (#490)

`include_client_schema!` was previously only reachable through `cratestack-pg`, `cratestack-api`, or `cratestack-sqlite` — all three of which carry `cratestack-axum` (and therefore `axum`/`tower`/`hyper`/`tower-http`, a full server framework) unconditionally, even when a consumer only ever calls a cratestack server and never runs one. `cratestack-client` re-exports **only** `include_client_schema!` (not the other two entry macros — reaching for either now fails with a plain name-resolution error) plus the generated Rust client runtime and the handful of type re-exports client codegen actually references, derived empirically by tracing every `::cratestack::` path `include_client_schema!`'s expansion can emit. `cratestack-axum` is structurally absent from its dependency graph under default features — proved by a new standalone verification workspace, `examples/client-only-verification` (mirrors `examples/no-database-verification-api`'s cratestack#347 precedent: its own `[workspace]` root with a committed `Cargo.lock`, not a member of the root workspace, since Cargo unifies features across workspace members). This facade has no `grpc` Cargo feature: `cratestack-client-rust`'s own `grpc` feature pulls `tonic`, which pulls `axum` transitively, defeating the point; a gRPC-client consumer should depend on `cratestack-client-rust` directly with `features = ["grpc"]` instead.

Building the empirical re-export list surfaced a real, pre-existing gap: `RpcListInput`/`RpcPkInput`/`RpcUpdateInput`/`RpcListPredicate` (the RPC model-CRUD input envelopes `transport rpc` client codegen references as `::cratestack::rpc::*`) were defined in `cratestack-axum::rpc::inputs`, not `cratestack-core::rpc` alongside their sibling wire shapes (`RpcErrorBody`, `RpcRequest`, `RpcResponseFrame`) — an oversight relative to that module's own stated goal ("clients can depend on a single source of truth without pulling in axum"), invisible until a facade without `cratestack-axum` in its graph tried to compile a `transport rpc` schema with model CRUD. The four types move to `cratestack-core::rpc`, with `cratestack-axum::rpc` re-exporting them unchanged — same names, same shapes, same wire format, so `cratestack-pg`/`cratestack-api`/`cratestack-sqlite` see no behavior change.

The facade also declares `pgvector` and `rate_limit` Cargo features. `include_client_schema!` runs the same extension-declaration gate as the server and embedded macros, so without them a schema containing `extension pgvector { }` or `extension rate_limit { }` was a hard `compile_error!` through this facade with no feature to opt into — which, since a client SDK is generated from the same `.cstack` the server is built from, ruled out every server schema using embeddings or rate limiting. Unlike `cratestack-pg`'s same-named features these forward to `cratestack-macros` alone, with no runtime half: a `Vector(n)` field reaches the generated client as a plain `Vec<f32>` (the `pgvector` crate is involved only at the server's sqlx row-decode boundary) and `@no_rate_limit` only affects enforcement living in `cratestack-axum`. They are schema-compatibility switches, not feature implementations.
### `cratestack-axum` response content-type negotiation stops picking codecs the router can't actually encode (#489)

A router built with a single codec (e.g. `router(db, procedures, JsonCodec, auth)`) returned a spurious `406 Not Acceptable` — `no encoder configured for response Content-Type application/cbor` — whenever a client's `Accept` header named `application/cbor` alongside `application/json`, even though the router had a perfectly good JSON encoder. Root cause: `RouteTransportCapabilities::response_types` is a compile-time list describing what the *transport shape* (REST/RPC binding) can carry across every possible codec configuration, not what the concrete `HttpTransport` a given router was actually constructed with can encode — `select_response_content_type` picked the first entry of that static list the client's `Accept` named, with no way to know the router only had one codec wired up.

`HttpTransport` gains a `can_encode(&self, content_type: &str) -> bool` method (defaulted to `true` — preserves the pre-#489 behavior for any downstream impl that hasn't opted in, since a required method would be a breaking change to this public trait), implemented honestly by both in-repo impls: the blanket `impl<C: CoolCodec> HttpTransport for C` and `CodecSet<Primary, Secondary>` (including the `application/cbor-seq` special case, encodable whenever *either* slot is a CBOR codec, regardless of position). Response negotiation (`select_transport_response_content_type`, used by both `encode_transport_result_with_status_for` and the sequence/`@stream` encoders) and the `Accept` preflight (`validate_transport_request_headers_for`/`validate_transport_response_headers_for`) now both filter the advertised `response_types` through `can_encode` before matching against `Accept` — the preflight fix additionally means a mutation like a model `create` now fails fast on an unsatisfiable `Accept` *before* its DB write runs, not only afterward when the response encoder finally catches it. A `NotAcceptable` the negotiator does return now names what the router actually serves, not the static list. One behavior change reaches slightly beyond the literal repro: a request carrying **no `Accept` header at all** previously got `default_response_type` unchecked, which for a JSON-only router is the codegen-baked `application/cbor` — the same 406 by another route. It now falls back to the first encodable type instead. Routers whose default is genuinely encodable (every dual-codec router, and any single-codec router whose codec matches the default) negotiate exactly as before. RPC unary/batch dispatch and gRPC bridging funnel through the same `encode_transport_result_with_status_for`/`RPC_BINDING_CAPABILITIES` path, so they're fixed by the same change; `validate_subscribe_accept_header` (SSE `@@subscribe`) was audited and left alone since it always produces `text/event-stream` unconditionally — there's no static-list-vs-codec gap there to begin with.

### `ClientStateStore` moves out of `cratestack-client-rust` into `cratestack-core` (#475) (#482) — breaking

`cratestack-client-store-sqlite` and `cratestack-client-store-redis` are storage adapters, but both depended on `cratestack-client-rust` — an HTTP transport binding — for the sole reason that `ClientStateStore` (plus `PersistedClientState`, `RequestJournalEntry`, `InMemoryStateStore`, `JsonFileStateStore`) happened to be defined there: an L2 → L4 back-edge, the client-side twin of the `cratestack-sqlx`/`cratestack-redis` → `cratestack-axum` edge #465 fixed server-side and the violation `docs/design/layering.md` named as still open. The trait and its companion types move to `cratestack-core::store::client_state`, with `cratestack-client-rust::state` kept as a back-compat re-export so existing `use cratestack_client_rust::state::...` paths keep compiling. `cratestack-client-store-redis` no longer depends on `cratestack-client-rust` at all; `cratestack-client-store-sqlite` keeps it only as a `[dev-dependencies]` entry for its test fixtures — `cargo tree -p cratestack-client-store-sqlite -i cratestack-client-rust` now reports a dev-dependency path only, and the same command for `-store-redis` reports no path at all. **Breaking:** anyone implementing `ClientStateStore` directly against `cratestack_client_rust::ClientStateStore` (rather than the re-export) needs to retarget `cratestack_core::ClientStateStore`; the trait's shape is unchanged.

`CratestackClient::state()` and the internal `record_request` journal-write path convert the moved trait's `CoolError` back to `ClientError::State(..)` explicitly at both call sites, rather than through `ClientError`'s blanket `From<CoolError>` (which targets `ClientError::Codec`, for genuine wire-codec failures) — an initial version of this move routed state-store failures through that blanket conversion, which would have silently reclassified local state-store I/O failures (a locked/corrupt JSON file, a poisoned mutex) as fabricated HTTP-500 `RuntimeErrorCode::Codec` errors instead of `RuntimeErrorCode::State`, reaching as far as the Dart/Flutter FFI boundary. Regression tests (`client::core::tests::state_store_error_maps_to_client_error_state`, `client::headers::tests::record_request_state_store_error_maps_to_client_error_state`) exercise a rigged-to-fail state store and assert the resulting `ClientError` variant.

### CI, release tooling, and process fixes

Layer direction (ADR 0014) is now CI-enforced: `docs/adr/layers.toml` assigns every `cratestack-*` crate a layer, and `.ci/layer-direction-check.sh` reads the real `cargo metadata` dependency graph and fails on any `cratestack-*` → `cratestack-*` edge pointing at a higher layer, or on a crate under `crates/` missing from the manifest (#477).

The release pipeline now actually writes a changelog. Nothing did before — `prepare-release.yml` already walked the commit range to build its release-PR body, but discarded that output rather than persisting it, which is why this file had been caught up by hand-written backfill PRs instead. `.ci/changelog-seed.sh` seeds a `## X.Y.Z` section per release (grouped by conventional-commit type, marked with a TODO placeholder), `.ci/changelog-check.sh` fails CI on an unedited marker so a seed can't silently reach `main` as a raw commit list instead of prose, and `just changelog-seed VERSION` runs it locally (#479/#483). Everything from `v0.5.0` through `v0.7.8` — thirteen releases — was itself backfilled by hand in a dedicated pass, since it had gone undocumented (#478).

`@no_rate_limit` reached the generated `OpDescriptor` (`rate_limited_by_default: false`) and was covered by tests at every layer except the one that mattered: `cratestack-axum`'s `RateLimitLayer` never read the flag, so an annotated procedure was still throttled at runtime regardless. Fixed with an ops-filter wired into both REST and RPC dispatch (#474/#481).

`rust-version = "1.95.0"` is now declared in `[workspace.package]`, matching the existing `rust-toolchain.toml` pin, with a dedicated `msrv` CI job building the workspace on that exact toolchain and a three-way drift check (resolved `rustc --version`, the toolchain file, and `Cargo.toml`'s declared `rust-version`) added to the existing `check` job (#422/#480).

`AGENTS.md` now records that this repo's own `cratestack-sqlx`/`cratestack-pg`/`cratestack-cli` dependencies on `sqlx` are a deliberate exemption from the no-raw-SQL policy downstream consumers (webank-context ADR 0038) are adopting — this is the layer that wraps sqlx, not an instance of the drift that policy targets (#484).

`just bump`'s `cratestack-studio-ui` step changed directory with a bare `cd`, which leaked into every repo-root-relative path after it — including the standalone example-workspace lock-refresh steps `#422`/`#480` and later PRs added, which silently never ran as a result. Wrapped in a subshell like the steps around it (#494).

## 0.7.8 (2026-08-08)

### Rate-limit and idempotency layers stop trusting spoofable proxy headers (#416)

`cratestack-axum`'s idempotency and rate-limit layers previously fell back to a shared literal `"anonymous"` bucket whenever a request carried no `Authorization` header — weak, but at least not attacker-steerable. A first attempt at improving this replaced the fallback with a client-IP parsed from the `Forwarded`/`X-Forwarded-For` headers, which turned out to be worse: the crate has no trusted-proxy configuration to verify or strip those headers, so any caller reaching the service directly, or through a proxy that doesn't rewrite them, could mint a fresh rate-limit bucket per request or land in another caller's idempotency namespace just by setting an arbitrary header value.

The header-parsed fallback is replaced with axum's `ConnectInfo<SocketAddr>`, which reflects the actual accepted TCP socket and can't be spoofed by the client; when `ConnectInfo` isn't available the layers fall back to the original shared `"anonymous"` bucket rather than trusting an unverifiable header. This closes the header-spoofing hole, but not the underlying gap it was filed against (#416): no shipped example, including the flagship `server_basic.rs`, and no macro-generated wiring actually serves through `into_make_service_with_connect_info`, so in every default/documented deployment today, unauthenticated callers still collapse onto the shared bucket. #416 stays open; picking a config surface that guarantees `ConnectInfo` availability across every server-wiring path is left to the still-maintainer-blocked trusted-proxy design (#415).

### Storage traits move out of the HTTP crate; the layer model gets written down (#424, #472)

`IdempotencyStore`, `RateLimitStore`/`RateLimitConfig`/`RateLimitDecision`, and the idempotency-table DDL lived in `cratestack-axum`, which meant `cratestack-sqlx` and `cratestack-redis` depended on the HTTP transport crate solely to implement those traits — a back-edge against the intended `parser → core/policy/sql → macros → runtimes` direction. They move to `cratestack-core::store::{idempotency,ratelimit}` and `cratestack-sql::idempotency`, with re-exports kept in `cratestack-axum` for source compatibility; `cargo tree -i cratestack-axum` now returns no match from either `cratestack-sqlx` or `cratestack-redis` (#424).

A companion, docs-only change adds `docs/design/layering.md` and ADRs 0011–0016, naming six layers (L0 Schema IR through L5 Facades, plus the orthogonal compiler) and writing down the dependency-direction rule that `CLAUDE.md` previously expressed as a five-crate chain that no longer covers a thirty-crate workspace. Three ADRs are Accepted (the layer model itself, no IoC container, facade disjointness); three are Proposed, naming decisions still open for a maintainer call (#472).

### Feature graph: the default-features leak is closed, and the dead `decimal-bigdecimal` feature is gone (#421)

`cratestack-core` declared `default = ["decimal-rust-decimal"]`, but none of its ~27 internal dependency edges, nor the `cratestack-pg → cratestack-sqlx` / `cratestack-sqlite → cratestack-rusqlite` facade-to-runtime edges, set `default-features = false`, so that default was force-enabled workspace-wide regardless of what a consumer explicitly asked for. `default-features = false` is now set at the workspace-dependency site for `cratestack-core`, `cratestack-sqlx`, and `cratestack-rusqlite` (Cargo requires the override there, not per-member), with every plain `cratestack-core.workspace = true` edge re-enabling `decimal-rust-decimal` explicitly, since it's currently the only backend `cratestack-core` can compile with at all. Closing the leak also surfaced a real, previously-unreachable gap: `cratestack-sqlx`'s query-builder support code binds `cratestack_core::Decimal` unconditionally, so `cratestack-pg --no-default-features --features postgres` alone would have failed to compile without also forwarding `cratestack-sqlx/decimal-rust-decimal` — fixed in the same change.

Alongside this, the `decimal-bigdecimal` feature — reserved but never implemented, and an unconditional `compile_error!` if enabled — is removed rather than left as a no-op trap. A new `.ci/feature-matrix.sh`, wired into `just feature-matrix` and a CI job, checks every facade with its own decimal toggle (pg, sqlite, sql, sqlx, rusqlite, api, cli) under both its default and a narrowed `--no-default-features` selection, plus the wasm32-only backend paths. **Breaking** for anyone relying on the previous implicit default: a `--no-default-features` consumer of `cratestack-core`/`-sqlx`/`-rusqlite` must now request `decimal-rust-decimal` explicitly. This addresses part of #421 — removing rather than implementing an alternative backend means a consumer still can't select a non-default decimal backend, so the issue remains open.

### `cratestack-client-rust`: `reqwest::Error` no longer leaks through the public error type (#425) — breaking

`ClientError::Transport` previously wrapped `reqwest::Error` directly via `#[from]`, exposing a third-party error type in a public enum's match arm. `ClientError::Transport`/`RpcClientError::Transport` now wrap a new opaque `TransportError` instead, with `reqwest_error()`/`into_source()` accessors and `std::error::Error::source()` wired through so chain-walking still reaches the original `reqwest::Error`. `ClientError`, `RpcClientError`, and `OpKind` are now `#[non_exhaustive]`, so future variants don't break downstream exhaustive matches — `cratestack-client-flutter`'s conversion match needed a wildcard arm to keep compiling. `ExtensionKind` was deliberately left exhaustive: its own doc comment calls it "a closed list by design," and a first pass that added `#[non_exhaustive]` there was reverted after review, since it would have forced silent fallback arms into safety-critical internal matches (feature gating, DDL mapping).

### sqlx: unique-violation conflicts and the read-policy SQL contract

Single-row `create`/`update` operations that hit a unique-constraint violation returned a generic 500 instead of a 409 Conflict; fixed via a new `CoolError::ConflictTyped(DbErrorInfo)` variant that still carries the SQLSTATE and constraint name the existing `db_sqlstate()`/`db_constraint()` accessors depend on (#414). Separately, `render_read_policy_sql` now unconditionally wraps its output in a self-contained parenthesized group, matching the contract `push_action_policy_query` already committed to in 0.7.2 (#410) — described by its own commit as a latent-hazard fix rather than a live exploit, since both real call sites already wrapped defensively, but it closes the door on a future call site reintroducing an operator-precedence authorization bypass (#428).

### CI and test-infrastructure catch-up

A blocking `tests-redis` job now runs `cratestack-redis`'s test suite against a real Redis via testcontainers, mirroring the existing Postgres pattern with its own `CRATESTACK_REQUIRE_REDIS` guard (#418). CI also gained a `cargo check --target wasm32-unknown-unknown` step for `cratestack-sqlite`, a wasm32 build of the embedded-browser-vite example, and a `typescript-verify` job that generates and `tsc`-checks both REST and RPC TypeScript fixtures (#419).

`generated_routes_emit_tracing_events`, flaky enough to need a documented 3x CI retry, turned out to be a real bug: `init_tracing()` called `tracing::subscriber::set_default()`, which only installs a thread-local dispatcher on the one thread running the `std::sync::Once` closure, so every other worker thread spawned by `cargo test`'s multi-threaded harness fell back to `NoSubscriber` and silently dropped events. Switching to `set_global_default()` fixed it for real, and the CI retry loop is removed (#417). A trybuild fixture nominally testing malformed-policy diagnostics turned out to contain no `@@allow`/`@@deny` at all and is replaced with a genuinely malformed policy predicate (#420). Separately, the committed `examples/flutter-riverpod` client was regenerated after its templates changed in 0.7.5 but the fixture itself hadn't been, leaving `generate-dart --check` red on `main` since 2026-08-06 (#470).

### Docs: proposals for four decision-blocked issues (#469)

One design note each for #413, #415, #422, and #426 — confirmed defects that can't be implemented until a maintainer makes a call an agent has no standing to make. Docs only, no code changes.

## 0.7.7 (2026-08-08)

### `RequestAuthorizer::authorize` becomes async (#453) (#454) — breaking

`cratestack-client-rust`'s `RequestAuthorizer` trait had a synchronous `authorize` method, unusable for a real credential provider — an OAuth2 client-credentials token with a refresh-on-expiry cache, for instance, needs an HTTP call on a cache miss. The only workarounds were `block_on` (panics or deadlocks depending on the runtime) or pre-fetching and stashing a token, which reintroduces the expiry race the cache existed to avoid.

`authorize` is now `async fn`, via `#[async_trait]` rather than a bare AFIT, because both `CratestackClient::with_request_authorizer` and `CratestackGrpcClient::with_request_authorizer` store the authorizer behind `Arc<dyn RequestAuthorizer>` and native AFIT isn't object-safe — the same shape `cratestack_core::audit::AuditSink` already uses. **Breaking:** every implementor must change `authorize` to `async fn` and add `#[async_trait::async_trait]` to the impl block. This release updates every in-workspace implementor and the README's sample impl; external code implementing the trait needs the same change.

### TypeScript client: `Decimal` model fields now generate valid TypeScript (#456) (#455)

`ts_type()` in `cratestack-client-typescript` had no `Decimal` arm, so a model field typed `Decimal` fell through to the catch-all and was emitted verbatim as a TypeScript type name nothing declares — generation reported success, and the failure only surfaced later at `tsc` as `TS2304: Cannot find name 'Decimal'`, once per field. Fixed by mapping `Decimal` to `string`, matching the two sibling call sites already in the same crate. The new regression test asserts the emitted annotation itself and was verified against a consumer schema with three `Decimal` fields, which now passes `tsc --noEmit` with zero `TS2304` where it previously failed with six.

### Docs correction: half-landed-release recovery advice

The recovery guidance added in 0.7.6 (#450) claimed a half-landed release could be recovered by fixing the cause and re-running the failed jobs against the same tag. That's only true for a transient failure: every publish job checks out the release tag, so a fix merged to `main` afterward is absent from a re-run, and `workflow_dispatch` only rebuilds binaries — it never touches crates.io or npm. Recovering v0.7.5 hit exactly this, and was instead recovered by releasing v0.7.6; `docs/tooling/npm-publishing.md` now says so (#452).

## 0.7.6 (2026-08-07)

### Model responses no longer round-trip through `serde_json::Value` before the wire codec (#430, #449)

Every list/detail response row was projected through `serde_json::to_value` before the real wire codec (`JsonCodec`/`CborCodec`) touched it. `serde_json::Value` always reports itself as human-readable, so any field whose `Serialize` impl branches on that hint took the human-readable path unconditionally — for `Uuid`, that meant the generated Rust client's `Uuid::deserialize` ran its bytes-branch against a text string under the default CBOR wire format and failed on every model with a `Uuid` column. This was the reason `policy_db.rs::db_backed_policy_enforcement` had been `#[ignore]`d.

The fix introduces `cratestack_axum::ProjectedValue`, a format-preserving intermediate that keeps each scalar leaf behind a type-erased `erased_serde::Serialize` object instead of pre-serializing to JSON, deferring the human-readable decision to the actual target serializer chosen per request via content negotiation. Its `Null` variant calls `serialize_none()` directly, which also retires a documented workaround that stripped null map entries to dodge a separate `minicbor-serde` quirk — that old workaround had never been applied to nullable to-one relation `include`s, so this incidentally fixes a second, latent CBOR-null bug there too. Landing this also surfaced several of `db_backed_policy_enforcement`'s own latent bugs (id-reuse across seeded rows, unspecified tie-break ordering, a stale expectation, a wrong status code); those are fixed and the test now runs for real in CI.

### Required auth fields can no longer silently resolve to NULL (#431, #448)

A `@default(auth().field)` backed by a *required* field in the schema's `auth` block was, on a missing value in the actual auth context, silently written as NULL rather than rejected — a real policy bypass for tenant-scoping fields, since SQL's `NULL != X` evaluates to NULL, not true. `resolve_default_value()` now tracks the auth block's declared arity for the field via a new `auth_field_required` flag, and returns `CoolError::Validation` when a required auth field is absent, before policy evaluation runs. A follow-up commit fixed a regression the initial version introduced — the required-field check had jumped ahead of the existing anonymous-caller check, turning an unauthenticated request's expected 403 into a 422 — and adds no-DB unit coverage of all branches.

### Parser rejects `type`/`enum`/`model` names that collide once normalized (#429, #447)

Declarations of different kinds whose names collided only after `to_snake_case` normalization were previously accepted silently, even though `type`/`enum` land in the same generated `types` module and `model` in a `models` module, both re-exported at the parent scope — a real collision there generates conflicting Rust symbols. The fix reuses the `find_snake_case_collision` helper from 0.7.2 (#408) to reject the three kind-pairs that actually share generated symbols. A follow-up commit narrowed an over-eager first pass that also rejected `mixin` and `auth` against every other kind: neither a mixin's own name nor an auth block's name is ever emitted as a generated identifier, so reuse there is legitimate.

### CI: idempotent npm publishes, pinned `wasm-opt` for releases (#450)

The v0.7.5 release run half-landed: crates.io and two npm packages published at 0.7.5 while every other npm package was stranded at 0.7.4, and re-running the workflow couldn't recover it. Two causes: npm's retry to Sigstore's Rekor log can race its own already-landed write and get back a 409 that `sigstore-js` surfaces as fatal rather than benign; and `wasm-pack` only downloads its own pinned `binaryen` when no `wasm-opt` is already on `PATH`, leaving an unpinned network fetch on the release build's critical path. Neither publish job had re-run tolerance either — a bare `npm publish` fails outright on an already-published version. All five `npm publish` call sites now route through `.github/scripts/npm-publish.sh`, which retries the Sigstore 409 with backoff and treats "already published" as success; both the release and CI wasm jobs now pre-install a pinned `binaryen` onto `PATH` ahead of `wasm-pack`.

### Docs: three facades documented, vestigial studio-generator shim removed (#427, #446)

`CLAUDE.md`'s facade section is updated from describing two facades to all three (`cratestack-pg`, `cratestack-api`, `cratestack-sqlite`), and `crates/cratestack-studio-generator` — a one-line re-export of `cratestack-studio::eject` that no workspace member depended on — is deleted, along with its references from the root `Cargo.toml`, `README.md`, and CI.

## 0.7.5 (2026-08-06)

### Dart Riverpod preset: fix `flutter analyze` failures on no-model and paged-first-model schemas (#443, #444)

`generate-dart --preset riverpod`'s generated `test/<package>_test.dart` imported `flutter_riverpod`/`flutter_test` unconditionally, but the only code using them was gated on `override_proof`, which is `None` whenever the schema has no models (a `provider = "none"` procedures-only service) or its first model in schema order is paged. For that legitimate schema shape both imports went unused, and the generated package's own lint config enables `unused_import`, so `flutter analyze` failed unconditionally. The fix gates the `flutter_riverpod` import the same way the RPC template's `fast_immutable_collections` import already was, and replaces the top-level bare `assert(...)` query-parameter checks with a real executed `test(...)` case. Confirmed against a real no-model service: `flutter analyze` went from 2 `unused_import` warnings to 0. None of the existing riverpod-preset snapshot fixtures exercised this shape, which is how it went uncaught; the three affected snapshots were refreshed.

Workspace bumped to 0.7.5 (#445) — version-literal and lockfile updates only.

## 0.7.4 (2026-08-05)

### `cratestack-mock-wiremock`: WireMock stubs generated from schema procedures (#438, #439)

A new crate, `cratestack-mock-wiremock`, and a `cratestack generate-wiremock` CLI subcommand derive WireMock stub mappings directly from a `.cstack` schema's procedures, so integration/e2e tests can run against a mock backend whose wire contract cannot silently drift from the real one. v1 scope is deliberately narrow: happy-path stubs for `procedure`/`mutation procedure` under `transport rest`/`rpc`, matched on method and path only — model CRUD routes, `transport grpc`, error-case stubs, and auth emulation are deferred. The crate was validated end-to-end against a real 1900-line, 40-procedure schema, producing 40 correct mapping files and a clean `--check` rerun.

Two review findings landed before merge. The RPC-transport stub built its `urlPath` as `/rpc/<name>` instead of the actual `/rpc/procedure.<name>` the RPC dispatch generator emits — every RPC-transport stub would have silently never matched a real client's request. And the cycle guard for synthesizing stub payload values only checked for a direct repeat of the *same* type name, so a mutual cycle like `type A { b: B[] }` / `type B { a: A }` raised a false unbreakable-cycle error even though `{ "b": [] }` is a perfectly finite value. Both are fixed with regression tests.

### `cratestack-client-rust`: stop forcing `aws-lc-rs` onto every consumer (#440, #441)

0.7.3's reqwest dependency requested the `rustls` feature, which on reqwest 0.13 unconditionally selects `aws-lc-rs` as the TLS crypto provider. Because `cratestack-pg` depends on `cratestack-client-rust` unconditionally, this forced `aws-lc-rs` onto every workspace depending on `cratestack` at all — breaking a from-scratch musl/scratch build (`aws-lc-rs` needs a cross C toolchain; `ring` doesn't) and tripping any `cargo-deny` policy banning `aws-lc-rs`. The fix switches to reqwest's `rustls-no-provider` feature, which keeps the rustls-backed stack but drops the forced provider selection; because that feature panics at `Client::build()` time if no provider was installed, `CratestackClient::new` and Studio's `ApiSource::new` now install a `ring` fallback provider (idempotent, a no-op if a consumer already installed one). `cargo tree -i aws-lc-rs` now shows no match anywhere in the workspace.

Workspace bumped to 0.7.4 (#442) — no user-facing content beyond the version number.

## 0.7.3 (2026-08-05)

### `cratestack-client-rust`: unpin `reqwest` to 0.13, off the dead `rustls-tls` feature name (#435) (#436)

The workspace's `reqwest` entry requested `rustls-tls`, a 0.12-only feature name (0.13 renamed it to `rustls`/`rustls-no-provider`), so even though the bare version requirement looked 0.13-permissive, Cargo could only satisfy the edge with the newest 0.12.x release still carrying the old name. Any downstream workspace also depending on reqwest 0.13 directly ended up with two live, incompatible `reqwest` instances in one dependency graph — confirmed against a real downstream `Cargo.lock` — which silently defeated `CratestackClient::with_http_client`'s dependency-injection point, since a caller's 0.13-typed client didn't unify with this crate's 0.12-typed one.

The fix pins to `reqwest = "0.13"` with `rustls` (0.13's rename, which auto-installs the `aws-lc-rs` provider — later replaced in 0.7.4) plus the newly-required `query` feature, since 0.13 splits `RequestBuilder::query()` behind it and `cratestack-studio` calls it directly. Closes #435.

## 0.7.2 (2026-08-05)

### Extensions: a declarative surface for opt-in capabilities (epic #152 done)

`.cstack` schemas can now declare `extension rate_limit { }` / `extension pgvector { }` as a new top-level block, recorded on `Schema.declared_extensions` (#153). On its own this is declare-only, but it feeds a shared compile-time gate: all three entry macros check every declared extension against the compiling crate's own Cargo features and fail with a `compile_error!` naming the extension and the feature to enable, instead of silently doing nothing when declaration and feature disagree (#161). `include_embedded_schema!` also rejects `extension pgvector { }` unconditionally, since pgvector has no embedded equivalent.

`rate_limit` is the first extension built on that gate: a bare `@no_rate_limit` procedure attribute, valid only when the schema declares `extension rate_limit { }`, flips a procedure's `rate_limited_by_default` to `false` (#154) — deliberately narrower than the epic's own proposal, since `cratestack-axum`'s existing `RateLimitLayer`/`RateLimitConfig` stay unconditionally compiled, with no numeric config or store-selection changes.

### pgvector: vector columns, ANN indexes, and distance queries (#155, #156, #163)

`pgvector` goes from a declared name to a working scalar type across three phases. Phase 1 adds `Vector(n)` as a parametric scalar, emits `CREATE EXTENSION IF NOT EXISTS vector;` DDL, and wires `SqlValue::Vector`/`NullVector` through the sqlx encode/decode boundary behind a new `pgvector` Cargo feature; `include_embedded_schema!` rejects `Vector(n)` outright (#155). Phase 2 generalizes `@@index([...], using: ..., opclass: "...")` — a general-purpose model attribute, not pgvector-specific — so index DDL can request `ivfflat`/`hnsw` in place of the implicit btree, with existing `@unique`-derived indexes still rendering byte-identical DDL to before (#156). Finally, `FieldRef::distance_to(metric, query_vector)` gives `.asc()`/`.desc()` ordering and threshold filtering, with `VectorMetric::{L2,Cosine,InnerProduct}` mapping 1:1 to pgvector's operators (#163).

### Migration baselining: adopt an existing live database (epic #202 done)

`cratestack migrate` gains the ability to point at an already-running Postgres database and adopt it, closing the gap where `migrate diff` against a missing snapshot always diffed against an empty schema and emitted a full `CREATE TABLE` for tables that already existed. Phase A extracts the `Schema -> IR` projection step into a public `project()`/`Projections` seam, a pure refactor that Phase B plugs into (#203). Phase B adds `cratestack-migrate::introspect::postgres`, gated behind an opt-in `postgres-introspect` feature, which queries a live database's `information_schema`/`pg_catalog` state and produces the same `Projections` shape `project()` produces from a parsed schema — anything it can't map is reported as `UnmappedColumn` rather than guessed at (#204). Phase C wires both into `cratestack migrate baseline`: introspect, diff against the authored schema for a drift report (never a hard failure by default), write the introspected snapshot, and record a synthetic row in `cratestack_migrations` (#205).

**Breaking:** the migration snapshot format now stores `Projections` (the IR) instead of a `Schema`, bumping the on-disk snapshot format version from 1 to 2 — a baseline run has no `Schema` to write, and a drifted database's snapshot needs to reflect live reality rather than the aspirational schema.

### `@@subscribe`: SSE subscriptions for RPC transport (#183, #390)

A spike into whether the existing SSE streaming machinery could cover one-way `@@subscribe` model-event feeds — previously locked to a still-unimplemented WebSocket-only design — concluded yes: the cancellation objection that ruled out SSE for arbitrary streaming doesn't hold for a fire-and-forget, no-replay, one-subscription-per-connection feed (#183). `@@subscribe` — a bare model attribute requiring `@@emit(...)` and `transport rpc` — now emits `OpKind::Subscription`, dispatched at `GET /rpc/subscribe/{op_id}` through the existing outbox-drain pipeline. Backpressure is a bounded per-subscription channel that closes on overflow, surfaced as a terminal SSE error event (#390).

### gRPC: procedures and server-streaming (#208)

`procedure` declarations now reach the tonic gRPC service: unary procedures get a `UnaryService` method and list-arity procedures get a `ServerStreamingService` method, both dispatched through the same handler function — and therefore the same policy/audit pipeline — that REST and RPC already call.

### Correctness fixes: JSON columns, keyword-named fields, and route derivation

Both database backends persisted `Json`-typed columns through `cratestack_core::Value`'s own externally-tagged `Serialize`/`Deserialize` instead of plain JSON, so an empty map landed on disk as `{"Map": {}}` — breaking any read of jsonb the framework didn't write itself, and native `jsonb`/`->`/`->>` queries. Fixed on Postgres via a new `cratestack_sqlx::Json<T>` newtype (#162), then equivalently on the embedded rusqlite backend (#395).

A field named after a Rust keyword (`match`, `type`, `ref`, `move`, ...) emitted uncompilable code in every generated struct, decode impl, and client — fixed by funneling Rust-identifier emission through a shared `ident()` helper that emits raw-identifier form where one exists, and rejecting `self`/`Self`/`super`/`crate` at schema-parse time (#398).

The server's real Axum route derivation and the TypeScript/Dart client generators' route derivation were three independently-maintained algorithms that agreed on plain PascalCase names but diverged on any name containing a literal underscore, producing client routes the server never registered — unified onto a single `cratestack-core::route_naming` module (#345). Separately, the TypeScript `swr` preset's per-model file name could collide for two distinct, parser-valid model names, silently clobbering one file's output with the other's; generation now rejects that up front (#344).

### Parser and policy correctness

Field names were deduplicated on the raw `.cstack` name rather than `to_snake_case`, so two fields normalizing to the same SQL column compiled to valid Rust but emitted a table with a duplicate column and no error; and reserved-identifier rejection only ran at field call sites, so a colliding enum name failed later as an opaque parser error at the macro invocation. Both are now checked at every identifier site (#408).

`@allow(true)`/`@deny(true)` — a bare boolean literal as a procedure-level policy clause — failed to parse, falling through to field resolution and erroring as an unknown input field; a new `ProcedurePredicate::Literal(bool)` variant gives schema authors a direct way to mark a procedure public (#405, #406). Separately, `push_action_policy_query` wrapped its emitted SQL in parentheses only on its `@@deny`-present branch, leaving the other branch's boolean grouping dependent on the caller; both branches now wrap unconditionally. Fixing this also revived the `policy_db*` integration test suite, which had sat entirely `#[ignore]`d and run nowhere in CI (#410).

### Small fixes, CI, and release plumbing

`cratestack-cli` gains a working `--version`/`-V` flag (#201). `cargo deny check` is now a real gate — CI previously caught its non-zero exit, logged it as expected, and continued — with every existing license/advisory hit resolved on its merits (#409). `just bump` previously replaced every occurrence of the bare version literal across every `Cargo.toml`, which also rewrote unrelated third-party dependencies pinned to the same version number; the 0.7.1 → 0.7.2 bump itself broke this way, turning `serde_urlencoded = "0.7.1"` into a nonexistent `"0.7.2"`, and the replace is now scoped to actual `version =` keys (#432).

## 0.7.1 (2026-08-03)

A follow-up fix to 0.7.0's `FindMany<Model>`: `include_client_schema!` never generated the `PostFindManyInput`-style types the server composer did, so any schema using `FindMany<Model>` as a procedure argument failed Rust HTTP client generation with "cannot find type." Fixed by splitting the shared type generation out of the server-only query-builder wrapper, with a new regression test proving the wire format round-trips through the client-generated types, not just that the macro compiles (#381).

## 0.7.0 (2026-08-03)

### `FindMany<Model>`: built-in search-with-filters procedure argument (#371)

Procedures gain a built-in generic argument type for search-with-filters, following up on `PageInput` (0.6.7). A procedure can now declare `searchPosts(query: FindMany<Post>, page: PageInput): Page<Post>` — filtering/sorting and pagination stay two independent, orthogonal arguments. It's restricted to procedure-argument position, and `Model` must be a declared model rather than a `type` block, since filtering needs a real table's columns to validate field names against.

The shape went through a real redesign mid-implementation: the first cut reused the existing `list` route's flat string-DSL (`{ where: String?, orderBy: String? }`). That was replaced before release with structured, per-model typed filters across all three generators — Rust server (`PostWhere`/`PostSortField`/`PostFindManyInput`, built on a shared `FieldFilterInput<V>`), TypeScript, and Dart (default/riverpod) — since a caller-facing query language is worth getting typed once rather than passing through a string. `orderBy` is a `Vec<OrderByClause>` rather than a single object, since neither `serde_json::Map` nor JS object key order is guaranteed to preserve multi-key sort order.

Server-side codegen adds one `build_<model>_query_from_find_many` function per model, reusing the model's own already-generated list-route filter/sort machinery, so a `FindMany<Post>` argument validates against exactly the same allowed fields a REST `?where=` on `/posts` already does. The client-side `FindMany` type is deliberately non-generic across Rust/TypeScript/Dart, since the wire shape never depends on the model. Two real bugs surfaced only by running generated output through real tooling: `SearchPostsArgs` decoding via a now-nonexistent bare `FindMany.fromWire`, and a generated `models/post.dart` missing its `shared_types.dart` import.

Also, `cratestack-sqlite`'s README now documents the `codec-json` feature, which had gone undocumented since 0.6.8.

## 0.6.8 (2026-08-03)

Release pipeline and dependency-maintenance patch, no framework or generated-code changes. `release-cli.yml`'s five `publish-npm-*` jobs pinned `npm@^11` instead of always installing latest, after npm 12 changed `npm pack --dry-run --json`'s output shape and broke `@napi-rs/cli`'s pack detection (#369); `prepare-release.yml`'s Node version was bumped from 20 to 24 to match `ci.yml`, after an `undici`/Node version mismatch broke `swr_hooks_invalidation`'s vitest run on that job specifically (#377).

TypeScript, vitest, biome (1→2), turbo, and the vscode extension's dependencies move forward across the pnpm workspace, along with client codegen templates and example projects — each bump verified with a real build/typecheck/test run; two pins were deliberately held back after checking against the real toolchain (Dart `riverpod`'s analyzer ceiling, `embedded-browser-webpack`'s TypeScript pin against `ts-loader` 9.6.2). Also fixes #358: the `riverpod` preset's generated `build_runner` cap was `<2.15.0`, but the actual break is in 2.15.2; the cap is now `<2.15.2` (#364). A prior wasm32 import fix to `embedded-browser-vite`'s `mod wasm` block had never been copied to three sibling example crates carrying the identical block, so all three were silently failing to build for wasm32 (#373). Five further commits bring READMEs, example indexes, and CLI docs back in sync with shipped code, following an audit that found version pins as stale as 0.2.2 (#372–#376).

## 0.6.7 (2026-08-03)

### Embedded backend gets real pagination; new built-in `PageInput` (#363, #366)

`@@paged` shapes a generated `list` route's response envelope on REST/RPC/gRPC, but `include_embedded_schema!` generates no routes at all, so a `@@paged` model there previously just compiled to nothing, silently. The first fix attempt rejected `@@paged` on embedded schemas outright with a `compile_error!`, mirroring the existing `@@materialized`-on-embedded guard — but per the maintainer's pushback on that approach ("this is our software, what's blocking us?", #366), rejection papered over a gap that `cratestack-rusqlite` already had the pieces to close.

`FindMany` (on both models and views) now has `.paginate(PageInput) -> Page<M>` and `.paginate_in_tx`, backed by a new `render_count` and a real `COUNT(*)` run inside the same connection borrow as the paginated `SELECT`, so the count and the page it describes can't be split by a concurrent write. It's available unconditionally on every model, the same "no attribute wiring needed" treatment `@@audit`/`@@emit` already get.

Alongside this, a built-in `PageInput` procedure-argument type (`{ limit: Int?, offset: Int? }`) fills a gap on the request side that `Page<T>`/`PageInfo` already covered on the response side. `PageInput::resolve(max_limit)` applies the same `MAX_LIST_LIMIT` clamp rule generated `list` routes already use, and is wired through the Rust server and the Rust/TypeScript/Dart clients. gRPC's existing `@@paged`-independent behavior was confirmed already correct and left unchanged.

### Release and CI plumbing

Three small fixes: the `publish-npm-cbor-node` release job failed `tsc` on its first real OIDC publish attempt because `napi artifacts` only copies `.node` binaries, not `native.mjs`/`native.d.mts`, and the job never built `@cratestack/ts-types` as its own step (#362). The same PR also fixed `prepare-release.yml`'s `git add` list, the root cause of 0.6.6's bump PR landing with the lockfile bumped but the cbor family's `package.json`s left stale.

A new `install-cratestack-cli` composite GitHub Action downloads a prebuilt `cratestack-cli` binary for the runner's OS/arch, verifies its SHA-256, and adds it to `PATH` with no Rust toolchain required (#365). Getting it working against the real 0.6.6 release surfaced two platform-specific bugs in the same PR: a `grep -m1` piped from `curl` under `set -o pipefail` could SIGPIPE-abort the script, fixed by buffering and parsing with `jq`; and Windows' Git Bash `tar` can't read `.zip` archives, fixed by branching to PowerShell's `Expand-Archive` on Windows.

Finally, `examples/react-vite-daisyui`'s `tsconfig.json` was missing `allowImportingTsExtensions`, so `npm run typecheck` failed with TS5097 on its own `.ts`/`.tsx`-suffixed sibling imports (#367).

## 0.6.6 (2026-08-03)

Release-and-CI plumbing only, hardening the `@cratestack/cbor-node` npm publish pipeline: three fixes land back-to-back, working through the still-unproven release path one failure at a time. The Windows leg of the 0.6.5 release failed because the napi build step's multi-line `run:` used `\` line continuations, fine under bash but parsed by PowerShell as a unary `--` operator; `shell: bash` is now pinned on that step (#356). That surfaced a chain of pipeline gaps that had never been exercised end-to-end — `build-cbor-node`'s job gate excluded `workflow_dispatch`, `publish-npm-cbor-node` was missing the `napi create-npm-dirs`/`napi artifacts` scaffolding steps its own `prepublishOnly` hook depends on, and its artifact download switched from a flat layout to per-platform subdirectories to match how `napi artifacts` matches `.node` files to targets. Separately, `cratestack-cbor`/`-cbor-node`/`-cbor-web`'s `package.json` versions had been stuck at 0.5.2, which — because pnpm's `link-workspace-packages=true` only symlinks a workspace dependency when the pinned semver matches — silently resolved their `@cratestack/ts-types` dependency to the real published 0.5.2 package instead of local workspace source, so all three packages had quietly been building against three-versions-stale types (#357).

The same lockstep-version gap then broke the 0.6.6 bump itself: `prepare-release.yml`'s bump-PR `git add` list still only staged the original 11 api-family `package.json` files, so `just bump` wrote the cbor version bump to disk but git never committed it, breaking every JS CI job with `ERR_PNPM_OUTDATED_LOCKFILE`. Fixed by adding the cbor family to this workflow's own `git add` list (#360). No framework or generated-code behavior changed in this release.

## 0.6.5 (2026-08-03)

### `cratestack-api`: a third facade, and `db = None` genuinely drops `sqlx` (epic #326 done)

Epic #326's last story lands: `cratestack-pg` gains a default-on `postgres` Cargo feature gating `sqlx`/`cratestack-sqlx`, so a `db = None`-only consumer can `default-features = false` and have `sqlx` genuinely absent from `cargo tree`, not just unused. `rpc-procedures`, `rpc-batch`, `rpc-streaming`, and `rpc-batch-debounce` move off their old `connect_lazy(&url)` workaround onto real `datasource { provider = "none" }` + `db = None` schemas (#329).

A direct follow-up (#347, landed as #350) goes further: `crates/cratestack-api` is a new, fully separate third facade — following `cratestack-pg`'s and `cratestack-sqlite`'s exact structural pattern — that never depends on `cratestack-sqlx` under any feature. A new compile-time guard, `guard_server_postgres_backend`, turns `db = Postgres` under this sqlx-less facade into one clear `compile_error!` instead of a wall of unrelated resolution errors. `examples/no-database-verification-api` proves the absence with a real `cargo tree` check, and all four `db = None` examples migrate onto the new crate; `cratestack-pg` + `default-features = false` keeps working as the pre-existing alternative path.

### Native Rust gRPC client for `transport grpc` schemas (#209)

`include_client_schema!` now generates a typed, tonic-based Rust client for `transport grpc` schemas — one method per model CRUD verb, matching the surface the server runtime and the gRPC-Web TypeScript client already expose. The compile-time guard that unconditionally rejected client-side gRPC codegen splits into `guard_client_grpc_transport` (now feature-gated) and `guard_embedded_grpc_transport` (still an unconditional reject). `cratestack-client-rust` gains an optional `grpc` feature and a `CratestackGrpcClient<T>` runtime with its own `RequestAuthorizer`/schema-sha handling and a deliberate, documented reimplementation of `cratestack-grpc`'s canonicalization, kept byte-identical to the server side without pulling axum/tonic-web into client-only binaries.

### TypeScript client: query builders and Node ESM correctness

RPC transport's generated list/`use` hooks previously took only an untyped `Record<string, unknown>`. A new `CratestackRpcListQuery`/`toRpcListInput` pair — the RPC counterpart of REST's existing query-builder pair — gives it the same typed shape (#333, landed as #352).

More seriously: `CratestackFetchQuery` typed `where`/`filters`/`orFilters` as JSON-ish objects, and its fallback `JSON.stringify()`'d them into the URL — but the real server grammar (`FilterExpressionParser` in `cratestack-axum`) is a flat-text DSL, not JSON, so any caller populating these fields as documented got a hard 400 from a real server, with zero test coverage catching it. Fixed to mirror the Dart client's convention: `where`/`or` are now pre-built DSL strings, and `filters` is a flat `Record<string, string>`. **This is a breaking change to `CratestackFetchQuery`'s public shape**, fixed directly per this repo's hard-cutover convention (#351). A new test runs the generated client under real Node and feeds the captured request URL through the real `cratestack-axum` parser.

A third fix: every relative import/export in the TypeScript templates was extensionless, which resolves under a bundler but fails under plain Node's native ESM resolver with `ERR_MODULE_NOT_FOUND` — fixed at the template level and in the `swr` preset's dynamically-assembled cross-file imports (#315, landed as #343).

### Dart client: riverpod query forwarding and analyzer cleanliness

REST's generated list/get `@riverpod` providers now accept optional query objects and forward them to the underlying API calls, instead of always calling with zero arguments. This required hand-rolled `operator ==`/`hashCode` on those query classes — Riverpod's family providers dedupe by argument *value* equality, and a freshly-constructed-but-equal query previously never hit the cache. RPC's list provider forwards an untyped `IMap<String, Object?>` bag rather than a typed query builder, a documented decision to expose the existing untyped RPC contract now rather than design a full typed one (#331, landed as #349). Two pre-existing `flutter analyze` info-level findings are also fixed across every generated package, bringing default-severity `flutter analyze` to zero issues everywhere (#308, landed as #346).

### FIPS crypto: false success made impossible

`install_fips_crypto_provider()` returned `Ok(())` without installing any crypto provider, and the `aws-lc-rs` feature it gates enabled nothing — a false assurance in a compliance-facing API. Wiring a real provider needs the TLS backend to become a genuine per-crate choice first, which is out of scope here; until that lands, enabling the feature is now a hard `compile_error!` instead of a silent no-op (#334, landed as #341).

### Plumbing

The `@cratestack/cbor`/`cbor-node`/`cbor-web` family (shipped earlier but never released to npm) gets its release wiring: four new jobs in `release-cli.yml` build and publish the napi-rs native addon, the wasm-bindgen browser build, and the pure-TS umbrella in dependency order (#342). The gRPC e2e test added alongside the new Rust client was breaking every default `cargo test --workspace` run because nothing started its target server first; it now skips quietly on connection failure (#353). CHANGELOG.md also gained its 0.5.0–0.6.4 backfill in this range (#339).

## 0.6.4 (2026-08-02)

### Dart Riverpod preset: build_runner integration + example app (epic #297 done)

`generate-dart` gains an opt-in `--run-build-runner` flag that shells out to
`dart run build_runner build --delete-conflicting-outputs` after
generation, with a clear "no Dart SDK found on `PATH`" error (naming the
manual fallback command) rather than a panic or a silent no-op when the
tool isn't there. A real Flutter app, `examples/flutter-riverpod`, consumes
a `--preset riverpod` client with zero hand-written providers — the
epic's own success metric — overriding the adapter provider to point at a
real local server. This is the fourth and final story of epic #297,
closing it (#303).

### `datasource none`: procedures-only servers without a database (epic #326, in progress)

`.cstack` schemas can now declare `datasource { provider = "none" }`,
rejecting any `model` block in the same schema, and `include_server_schema!`
cross-checks this against its own `db` argument for the first time — until
now `db = Postgres` was the macro's only accepted value and the argument
was silently discarded rather than checked against anything. `db = None`
then generates a genuinely `PgPool`-free `Cratestack`/router — not an
unused parameter or an always-`None` `Option<PgPool>`, a structurally
different generated type, with `ModelRouterState` and the event module
omitted entirely rather than compiled in as dead code. A real integration
test round-trips a procedure call over HTTP with zero `sqlx` import
anywhere in its own setup (#327, #335). `sqlx` Cargo-feature-gating and
migrating the framework's own examples off their `connect_lazy` workaround
are tracked separately and still open (#329).

### Dart Riverpod preset: real equality for generated data classes

Every `riverpod`-preset generated Dart data class (models, `Create<M>Input`/
`Update<M>Input`, procedure argument wrapper types) now gets real
`operator ==`/`hashCode`/`copyWith` via `dart_mappable`. Without this, a
`@riverpod` "family" provider taking a generated class as its argument
never settled — Riverpod dedupes family providers by argument *value*
equality, and a freshly-constructed instance on every rebuild (an entirely
ordinary pattern) never matched a prior instance by identity, so the
provider restarted `AsyncLoading` forever. Reproduced live against a real
server before the fix. Relation-list fields also switched to
`fast_immutable_collections`' `IList<T>` in place of `List<T>` (#325, #336).

## 0.6.3 (2026-08-02)

Small follow-ups to the two client-preset epics landed in 0.6.1:

* One `@riverpod` provider per operation for the Dart `riverpod` preset —
  parameterized `Future` providers for reads, `AsyncNotifier` controllers
  for writes — built by watching the preset's existing per-model DI layer
  rather than reconstructing adapter access from scratch (#302).
* TypeScript `swr` preset: a `@@paged` model's generated file was missing
  its `Page`/`PageInfo` import, a real `tsc` failure (#318).
* TypeScript REST client: widened the `SCHEMA_SHA256` constant's type to
  `string` — with a real, non-empty schema hash baked in, TypeScript
  inferred a literal type and flagged the runtime's own `
  ""` check as
  having no possible overlap (#323).

## 0.6.1 (2026-08-02)

### TypeScript SWR preset

A second, opinionated TypeScript client preset, `--preset swr`: one file
per model with plain, framework-free async functions underneath and a
`useSWR`/`useSWRMutation` hook per operation on top, so the functions stay
usable from a script, a server action, or a test with zero React/SWR in
the import graph. Cache invalidation follows an explicit, documented rule
(create invalidates the list; update invalidates the list and the detail;
delete invalidates the list and drops the detail) proven by a real test
asserting exact refetch counts, not just that the code compiles. A real
end-to-end example app, `examples/react-vite-swr`, demonstrates it against
a live server with browser-observed cascading invalidation (#304, #305,
#320). Also fixes a real duplicate-key collision in the *default*
react-query preset's key object, surfaced while building the example
(#319).

### Dart Riverpod preset (started)

First story of a new, parallel Dart preset: `--preset riverpod` fans
generated output out to one file per model instead of a single monolithic
`models.dart`/`apis.dart` (#301). Also closes a real, pre-existing gap —
nothing in CI had ever run generated Dart through an actual Dart/Flutter
toolchain before this; the existing snapshot tests only assert on
generated *text*, which can't catch a missing import or an undefined
symbol (#300).

## 0.6.0 (2026-08-02)

### `@cratestack/api` split into a 9-package family

`@cratestack/api` is split into `ts-types`, `link-batch`, `link-logger`,
`runtime-fetch`, `runtime-axios`, `validator-zod`, `validator-yup`,
`adapter-tanstack-query`, and `adapter-rtk`, so a client that only needs
types isn't forced to ship batching/logging/HTTP-adapter code it never
calls. `@cratestack/api` itself becomes a backward-compatible re-export
shim over the new packages (#265). A follow-up fixes `link-batch`
silently dropping per-call headers/fetch overrides/codec choice when
partitioning a batch — flushes are now grouped by transport signature
instead of merged blindly (#273).

### RPC streaming: genuine incremental delivery + a first-party CBOR codec family

`@stream`-marked procedures now stream for real: the server encodes and
flushes each item onto the HTTP body as it's produced instead of
buffering the whole sequence before the first byte goes out, with a
CBOR-tagged sentinel (tag 48900) as the final item on a mid-stream
failure (#292, #294). The original design's mid-stream error mechanism (a
trailing content-type chunk) turned out to be physically unrealizable
over HTTP/browser `fetch` and was corrected before implementation, not
after (#289). The generated TypeScript RPC client gets a matching
`RpcStreamLink` chain and a hand-rolled CBOR-seq boundary scanner, tested
against real wire bytes captured from the generated server rather than
hand-built fixtures (#277, #299).

Alongside this, a new first-party CBOR codec family —
`@cratestack/cbor-node` (napi-rs), `@cratestack/cbor-web` (wasm-bindgen),
and `@cratestack/cbor` (an umbrella package with conditional `node`/
`browser`/default exports) — wraps the existing Rust `cratestack-codec-cbor`
crate for both native Node and browser targets (#286, #287, #288, #291,
#293).

### Migrations: foreign keys, `onDelete`/`onUpdate`, unique indexes

`@relation` fields now emit real `FOREIGN KEY` constraints (#260, #261),
with `onDelete`/`onUpdate` actions declarable in the schema (#268), and
model-level `@@unique([...])` now emits a real `CREATE UNIQUE INDEX`
(#266).

### Other fixes

* Two `sqlx` fixes preserve SQLSTATE/constraint-name classification on
  generated write queries and batch write queries, instead of collapsing
  every constraint violation into a generic error.
* Migration/DDL SQL is no longer split on literal `;` characters, which
  broke on any statement containing one inside a string or comment.
* Two macro-side fixes replace an exponential REST `orderBy` match-arm
  enumeration with runtime relation-hop resolution (#279), and drop a
  vestigial `Result` that was masking a real SQL-correctness gap (#280).

## 0.5.2 (2026-08-02)

Infra only: `npm publish` switched from long-lived tokens to OIDC trusted
publishing — no user-facing change (#221).

## 0.5.1 (2026-08-01)

Test-only: adds a relation-connectivity regression fixture closing a gap
left by the exponential-relation-codegen fix in 0.5.0 — no user-facing
change (#257).

## 0.5.0 (2026-08-01)

**Breaking:** relation codegen for models with many interrelated `@relation`
fields was exponential in the number of relations, making some real-world
schemas fail to compile at all. Fixed to be linear (#253). Also drops
stale version pins from example crates' path dependencies (#254).

## 0.4.18 (2026-07-31)

### Studio: Postgres row-keying fix, persistent audit log, EXPLAIN

`Row` is documented as keyed by `.cstack` field name, and the UI, cursor
pagination, relation-follow, and audit log all rely on that contract — but
the Postgres data source keyed rows by raw snake_case column name instead.
camelCase and snake_case coincide for single-word fields, which is why this
went unnoticed; on a realistic schema, every multi-word field silently broke
table rendering, pagination's "Next" button, relation follow, and the audit
log's recorded PK. Fixed by aliasing each projected column to its field name.

Also new: an opt-in persistent audit log (`[workspace] audit_file`, an
append-only JSONL sidecar replayed on boot, replacing in-memory-only
history), and query plans (`GET .../sql?explain=true` plus an "Explain"
toggle in the Studio UI). (#240)

### Studio: edit form no longer corrupts NULL columns on save

Opening a row with a NULL nullable column, clicking Edit, and clicking Save
without changing anything wrote the literal string `"—"` (the read-only
table's display placeholder for NULL) into that column instead of leaving it
NULL. The edit-form snapshot was reusing the display-formatting helper to
seed the editable form; it now maps NULL to the same "no value" sentinel
every editor widget already uses, matching what the save path already
expects. (#242)

## 0.4.17 (2026-07-30)

### Parser and migrate hardening around storage-type edge cases

A cluster of related fixes tightening what the parser accepts and what
`cratestack-migrate` emits, found while generating a round-trip test for
every builtin scalar/enum across Postgres, SQLite, and the LSP (#232, #237):

* Postgres now stores enums as `TEXT` + `CHECK` (not a native `CREATE TYPE
  ... AS ENUM`), and bareword enum defaults are quoted correctly in the
  emitted DDL (#233).
* `type` blocks can no longer be used as a model field's storage type —
  they're a payload shape for procedures, not a column type (#235).
* List-arity scalar/enum model fields are rejected on datasource-backed
  schemas, since there's no portable column type for "array of enum" across
  both backends (#229, via #236).
* Reconciled `#233`'s enum-list emitter test with `#229`/`#236`'s new
  list-arity parser rejection — the two landed close together and briefly
  disagreed on enum-list fields (#238).
* `Json` now derives `Default`, fixing a compile failure under
  `include_embedded_schema!` for models with a default-valued `Json` field
  (#234).

### Other fixes

* Rate-limit store errors are logged instead of failing the request
  silently (#215).
* A CI-only quality pipeline (informal replacement for a paid SonarQube
  instance) landed across several follow-up PRs — pinned-action scanners,
  PR review-comment output instead of Check annotations, and a documented
  gap-until-landed note for interim coverage (#216, #218, #220, #222, #225).

### Dart: native gRPC client generator

`generate-dart` gains a native gRPC client generator for schemas declaring
`transport grpc`, plus channel-shutdown and per-call option exposure on the
generated client, and gRPC-specific example/test templates (a pre-existing
RPC-transport example/test bug was caught and fixed during review) (#210,
via #211, #213, #214).

## 0.4.16 (2026-07-26)

No code changes. A clean recut of the release pipeline after v0.4.14 (which
shipped GitHub-Release-only by deliberate choice) and v0.4.15 (crates.io +
GitHub Release succeeded, but both npm publishes failed with `EOTP` — the
configured `NPM_TOKEN` wasn't an Automation-type token). v0.4.16 is the
first release to publish successfully to crates.io, npm (`@cratestack/cli`
and `@cratestack/api`), and GitHub Release binaries in one shot, with zero
manual publish steps.

## 0.4.15 (2026-07-26)

`cut-release-tag.yml`'s tag push now uses a dedicated `RELEASE_PAT` instead
of the default `GITHUB_TOKEN` (#197). GitHub's anti-recursion protection
silently no-ops any downstream workflow trigger from a push made with the
default token — the tag itself lands fine, but `release-cli.yml` never
fires off it. A PAT-authored push is treated as a normal external push and
correctly cascades into the rest of the pipeline.

## 0.4.14 (2026-07-26)

### Protobuf + gRPC support

`.cstack` schemas can now declare `transport grpc`, generating `.proto`
message/enum definitions (with a field-number lockfile so wire numbers
don't silently renumber across schema edits) and gRPC service surfaces.
Design doc (#166) and implementation (across #168–#172) landed same-day
(#167, #176). CRUD-only for this release — procedure/streaming support and
a Rust gRPC client were carved out as follow-up tickets.

### Schema-fingerprint drift header

Every response now carries an `x-cratestack-schema-sha` header — a
warn-only fingerprint of the server's schema, so a client running against
a stale generated SDK can detect drift without a hard version pin. Shipped
for the Rust server first (#179), then Dart and TypeScript REST/RPC clients
(#180).

### RPC client DX: composable link chain

The generated TypeScript RPC client gains a composable `RpcLink` chain
(request/response middleware — logging, batching, auth injection, etc.),
published alongside a new `@cratestack/api` npm package carrying the
batching link and other cross-cutting concerns out of the generated code
itself (#182, #186).

### CI-driven release pipeline

The first version of the fully automated release flow: a `prepare-release`
workflow bumps versions and opens a PR, merging it auto-tags via
`cut-release-tag.yml`, and the tag push triggers `release-cli.yml` to
publish crates.io + npm + GitHub Release binaries with no manual steps
(#188). Landed rough — this version alone needed eight follow-up fixes to
get a real dry run and then a real dispatch through the pipeline end to
end: missing GTK/WebKit deps in CI (#189), the release-check test stage
needing a bundled Studio UI first (#190), `cargo publish --dry-run`
needing `--allow-dirty` (#191) and `--no-verify` (#192) in dry mode, dry
mode needing to skip non-leaf crates entirely since a never-published
version can't resolve as a dependency (#193), and two npm `pnpm install`
call sites needing to skip the `cratestack-cli` binary download since
neither actually needs it (#194, #196). (The pipeline's tag-push
anti-recursion bug that blocked this version's own crates.io/npm publish
is the separate v0.4.15 fix above.)

### Other fixes

* `Cuid` scalar validation relaxed to accept `cuid2` ids, not just the
  original `cuid` format (#150, via #158).
* `cratestack-redis` gains a `tls-rustls` feature for `rediss://`
  connections (#151, via #159), and later in this same version switches
  to caching and reusing a single connection instead of opening one per
  call (#175, decision recorded in #177).
* Design doc proposing an `Extensions` concept, reframing the rate-limiting
  half of #139's declarative-surface decision (#160).
* Clippy `too_many_arguments`/`type_complexity` cleanup in `cratestack-sql`
  and `cratestack-sqlx` (#184, #185).

## 0.4.13 (2026-07-22)

A dense release — nine PRs, several the direct result of a full backlog
pass over long-open tickets:

* **`--check` drift-detection mode** for `generate-typescript` /
  `generate-dart`: exits non-zero if generated output would differ from
  what's on disk, for CI gates (#141).
* **Prebuilt `cratestack-cli` binaries** — GitHub Releases, `cargo-binstall`
  support, and an npm-installable wrapper, so installing the CLI no longer
  requires a Rust toolchain (#142).
* **`--full-selection` flag** for `generate-typescript`, emitting a fully-
  required model type alongside the normal partial-selection type (#140).
* **`cratestack diff`** — a new CLI subcommand that diffs two `.cstack`
  schemas and classifies each change by its effect on the generated wire
  contract (breaking / additive / internal-only), exiting non-zero on any
  breaking change so it can gate CI on schema PRs (#144).
* **Migrate baselining design spike** — a doc-only PR spiking Postgres
  live-schema introspection for baselining an existing database against a
  `.cstack` schema, not yet implemented (#135, via #143).
* **Composite primary keys** via `@@id([...])` — parser and
  `cratestack-migrate` DDL support landed; query builders, clients, and
  policy integration are follow-up work (#145).
* **Idempotency/rate-limiting declarative-surface decision** — a design
  doc settling that rate-limiting stays an imperative, hand-wired concern
  permanently, while idempotency is deferred pending an `OpExecutor` gate
  (#139, via #146).
* **`dbgenerated()` fix** — emits valid SQL instead of a broken default
  expression, and warns when the expression can't be verified against the
  target dialect (#148).
* **Type-block field-reference fix** — qualifies a `type` block's
  references to model types correctly instead of emitting an ambiguous
  reference (#137, via #147).

## 0.4.12 (2026-07-22)

The generated TypeScript RPC client runtime now satisfies its own
`exactOptionalPropertyTypes` compiler setting — a previous release enabled
the stricter TS option in the generated code but the runtime itself wasn't
compliant, so consumers with the same setting on saw type errors (#129).

## 0.4.11 (2026-07-22)

* Fixed `Page<T>`/`PageInfo`'s generated TypeScript shape not matching
  what the wire actually sends (#124).
* Capped the `list` route's page-size limit consistently across REST and
  RPC transports, and made the RPC codec pluggable rather than hardcoded
  (#126, closing #123 and #125).

## 0.4.10 (2026-07-22)

A round of audit-driven correctness fixes: a self-deadlock in the audit
path, a wrong soft-delete snapshot, a server-only field leaking into the
generated TypeScript client, and incorrect gating on TypeScript's generated
`create` calls (#120) — plus a fix for cross-binary test table-name
collisions inside `cratestack-pg`'s own test suite (#121).

## 0.4.9 (2026-06-17)

* Dart's CBOR decoder now normalizes decoded maps to `Map<String,
  Object?>` instead of a more loosely-typed map shape (#115).
* Fixed the `sqlite_offline_first` example failing to compile standalone,
  and guarded the embedded examples in CI (#106).

## 0.4.8 (2026-06-15)

Studio UI chrome revamp: reworked visual chrome and a multi-`.cstack`
target switcher, so one running Studio instance can browse several
schemas' targets from the same UI (#105). The repo also adopted an
AI-governance kit for issue/PR templates and contribution process around
this time (#104).

## 0.4.7 (2026-06-08)

For schemas using `transport rpc`, the op id is now the canonical request
identity — the value request signing and tracing key off, rather than an
incidental routing detail (#102).

## 0.4.6 (2026-06-07)

Fixed `BatchableCall` mis-encoding `None` optionals as a CBOR empty array
instead of a CBOR null in the Rust client (#100).

## 0.4.4 (2026-05-20)

* Published a documentation-only `cratestack` landing crate to crates.io
  — after the umbrella-facade split below removed the real `cratestack`
  crate, this keeps the name from going orphaned/squattable and points
  visitors at `cratestack-pg` / `cratestack-sqlite` (#97, doctests
  disabled on it in a same-day follow-up, #98).
* `CoolError` now preserves the full typed `DatabaseError` chain instead
  of flattening it, so callers can match on the underlying driver error
  (#99).

## 0.4.3 (2026-05-19)

Follow-up to the facade split below: fixed generator-fixture test paths
that still pointed at the removed `cratestack` umbrella instead of
`cratestack-pg` (#96).

## 0.4.2 (2026-05-19)

### Breaking: the `cratestack` umbrella facade was split

The single `cratestack` umbrella crate is gone. It has been carved into
two strictly disjoint sub-facades that consumers pick between via
Cargo's `package =` rename:

```toml
# Backend service (Postgres + Axum + generated Rust client runtime)
cratestack = { package = "cratestack-pg", version = "0.4" }

# Embedded / mobile / desktop / wasm (rusqlite + shared surface)
cratestack = { package = "cratestack-sqlite", version = "0.4" }
```

Schema macros (`include_server_schema!`, `include_embedded_schema!`,
`include_client_schema!`) continue to emit `::cratestack::*` paths
unchanged. Strict disjointness is enforced by what the consumer picks,
not by the macro.

**Why this matters in practice:**

* `cratestack-pg` does not pull in `cratestack-rusqlite`, so
  `libsqlite3-sys` is no longer in the dep graph. Backend services can
  now depend on the official `sqlx` umbrella crate (which optionally
  declares `sqlx-sqlite`) without tripping Cargo's `links = "sqlite3"`
  collision rule. Downstream `sqlx-shim` workarounds can be deleted.
* `cratestack-sqlite` keeps compiling on `wasm32-unknown-unknown`; it
  also exposes `cratestack-client-rust` on native targets so hybrid
  consumers (e.g. a Tauri or NAPI shell that ships an embedded DB
  *and* calls a remote backend) can still use `include_client_schema!`
  alongside `include_embedded_schema!`.

### Breaking: `Projection` trait moved + renamed

The `Projection` trait — implemented by every model's macro-emitted
`Selection` type to decode projected query responses — has moved from
`cratestack-client-rust` into `cratestack-core` and been renamed
**`ProjectionDecoder`**. The previous name collided with the SQL value
type `cratestack_sql::Projection<T>` (the actual `.select()` result
wrapper), which was the more central, user-facing meaning of the name.

* Old: `cratestack::client_rust::Projection`
* New: `cratestack::ProjectionDecoder`

`cratestack-client-rust` keeps re-exporting the trait under both
`ProjectionDecoder` and the deprecated `Projection` alias for one
release. Macro-emitted code now references the new name, so most
codebases will see no source-level impact.

### New: SQL views (ADR-0003)

A new `view` block in `.cstack` declares a read-only, SQL-defined
projection over one or more existing `model` blocks. Views generate
a typed Rust struct, a read-only delegate, and `CREATE VIEW` DDL
during migration generation, with the same `@@allow` policy
enforcement models get.

```cstack
view ActiveCustomer from Customer, Order {
  id          Int       @id  @from(Customer.id)
  email       String         @from(Customer.email)
  orderCount  Int

  @@server_sql("""
    SELECT c.id, c.email, COUNT(o.id)::int AS order_count
    FROM   customers c
    LEFT JOIN orders o ON o.customer_id = c.id
    GROUP  BY c.id, c.email
  """)
  @@embedded_sql("""
    SELECT c.id, c.email, COUNT(o.id) AS order_count
    FROM   customers c
    LEFT JOIN orders o ON o.customer_id = c.id
    GROUP  BY c.id, c.email
  """)

  @@allow("read", auth() != null)
}
```

```rust
let cool = cratestack_schema::Cratestack::builder(pool).build();
let rows = cool.views().active_customer().find_many().run(&ctx).await?;
```

#### Capabilities

* **Both backends.** `@@server_sql` runs against Postgres; `@@embedded_sql`
  runs against SQLite. The `@@sql` shorthand applies to both with a
  cargo warning that portability is the developer's problem.
* **Materialized views (server only).** `@@materialized` emits
  `CREATE MATERIALIZED VIEW` + `CREATE UNIQUE INDEX <name>_pkey ON
  <name> (<id>)` and produces a `refresh()` method on the delegate
  that runs `REFRESH MATERIALIZED VIEW CONCURRENTLY`. Embedded
  builds with a `@@materialized` view hard-error at macro expansion
  time — SQLite has no materialized views.
* **Type-level read-only.** `ViewDescriptor` does not implement
  `WriteSource`, so the bound on `CreateRecord` / `UpdateRecord` /
  `DeleteRecord` / `UpsertModelInput` simply fails to hold — there
  is no runtime check, the type system refuses.
* **`@@no_unique` gets its own delegate.** Views declared
  `@@no_unique` return a separate `ViewDelegateNoUnique<V>` type
  that omits `find_unique` (and `refresh()`) at the type level, so
  a call like `runtime.views().<v>().find_unique(())` is a compile
  error rather than a runtime `WHERE  = $1` footgun.
* **Migration ordering is automatic.** `cratestack-migrate` lands
  `DROP VIEW` ops before column / table drops the view referenced
  and `CREATE VIEW` ops after the matching column / table adds, so
  body changes that overlap with column changes still apply
  correctly. Body changes are modelled as `Drop + Create` (not
  `CREATE OR REPLACE VIEW`) to preserve that ordering invariant.
* **Policy enforcement is the same machinery models use.**
  `@@allow("read", expr)` lowers into the same `ReadPolicy` array
  consumed by `push_scoped_conditions`. Only the `"read"` action
  is accepted; any other action is a parse error.

Landed end-to-end across eight PRs:
[#84](https://github.com/cratestack/cratestack/pull/84) (parser + IR +
validator),
[#85](https://github.com/cratestack/cratestack/pull/85) (`ReadSource`
/ `WriteSource` traits + `ViewDescriptor`),
[#86](https://github.com/cratestack/cratestack/pull/86) (polymorphic
read helpers),
[#87](https://github.com/cratestack/cratestack/pull/87) (generic
read builders + `ViewDelegate`),
[#88](https://github.com/cratestack/cratestack/pull/88) (macro
emission + `runtime.views()` accessor),
[#89](https://github.com/cratestack/cratestack/pull/89) (migrate IR +
diff + per-backend DDL),
[#90](https://github.com/cratestack/cratestack/pull/90) (policy
lowering),
[#91](https://github.com/cratestack/cratestack/pull/91) (integration
tests vs real Postgres + SQLite). ADR-0003 is `Accepted` in the docs
repo (`cratestack-docs` [#21](https://github.com/cratestack/cratestack-docs/pull/21)).

### Cleanup

* `cratestack-macros` no longer emits selection / projection helpers
  behind a `cfg(not(target_arch = "wasm32"))` gate — `ProjectionDecoder`
  now lives in `cratestack-core` and works on every target.
* The umbrella's banking / policy / migrations / isolation /
  validation / generated-client integration tests are now under
  `crates/cratestack-pg/tests/`; the SQLite e2e test under
  `crates/cratestack-sqlite/tests/`. No test logic was changed.

### Other fixes

* Projected-query decoding now tolerates a missing optional field instead
  of erroring, matching how a partial `SELECT` projection is actually
  expected to behave (#93).
* `codec-json` is now an opt-out feature on `cratestack-client-rust`
  rather than always-on (#94).
* CI's rustdoc build now points at `cratestack-pg`, the facade split's
  replacement for the removed `cratestack` umbrella (#95), and the
  release workflow gained a test-retry + `SKIP_TESTS` escape hatch for
  known-flaky suites (#81).

## 0.3.7 (2026-05-18)

No code changes beyond the version bump itself.

## 0.3.6 (2026-05-18)

Release tooling: publish order is now computed from `cargo metadata`'s
real dependency graph instead of a hand-maintained list, so a new crate
gets the right publish position automatically instead of needing a
manual list edit every time (#80).

## 0.3.5 (2026-05-18)

Release tooling: `release-publish` is now idempotent and resumable — a
partial failure partway through publishing the workspace can be re-run
and picks up where it left off instead of re-attempting crates that
already published successfully (#79).

## 0.3.4 (2026-05-17)

Studio's `eject` command is redesigned from a UI-fork-only tool into a
full-project starter scaffold: `cratestack studio eject --out <dir>`
now writes a runnable binary crate (`Cargo.toml`, `src/main.rs`,
`studio.toml`, an example schema) with the Leptos UI already bundled
in; `--with-ui` additionally unpacks the UI's Trunk sources for
front-end customization. The UI itself moves to a sibling
`crates/cratestack-studio/ui/` crate, embedded into the release binary
as a tarball rather than generated from templates, and
`cratestack-studio-generator` folds into `cratestack-studio` (#78).

## 0.3.3 (2026-05-17)

### Studio rewrite — Phase 1d + 4 (typed editors + power tools)

The final phases of the Studio rewrite. Phase 1d retires the
one-text-box-per-field approach in the create + edit forms; Phase 4
ships SQL preview, drift detection, CSV/JSON export, schema search,
an audit log, and constraint-aware error mapping.

**Typed editors (Phase 1d).** The create form and the drawer's edit
mode now dispatch on each field's declared scalar:

- `<select>` for enums (variants pulled from the schema)
- `<textarea>` for `Json` (free-form, parsed on submit)
- `<input type="datetime-local">` for `DateTime` (auto-normalized to
  `YYYY-MM-DDTHH:MM:SSZ` before the request)
- `<input type="number" step="any">` for `Float` / `Decimal`
- `<input type="number" step="1">` for `Int`
- `<select>` (true/false) for `Boolean`
- plain text for `String`, `Cuid`, `Uuid`, `Bytes`

The `/api/targets/:key/models` response gains `is_enum` and
`enum_variants` per field so the UI doesn't need a second round-trip
to populate the dropdown.

**SQL preview (Phase 4).**

```
GET /api/targets/:key/models/:model/sql?op=list|get|create|update|delete&pk=…
```

Returns the SQL Studio would run plus an ordered parameter list:

```json
{
  "driver": "postgres",
  "sql": "WITH inserted AS ( INSERT INTO \"posts\" …",
  "params": [ { "index": 1, "binding": "title", "kind": "text" }, … ]
}
```

API-backed targets return **501 UNSUPPORTED** — Studio doesn't render
SQL it doesn't run.

**Drift indicator (Phase 4).**

```
GET /api/targets/:key/drift
```

Compares declared columns (from the `.cstack` schema) against the live
database. Each model carries one of: `ok`, `drift` (column mismatch),
`missing_table` (table absent), `unsupported` (API-only target), or
`skipped` (no @id or unsupported PK type). The UI renders an amber
`⚠ drift` badge in the sidebar next to any model that doesn't match,
and a red `✕ table` badge for missing tables.

**CSV/JSON export (Phase 4).**

```
GET /api/targets/:key/models/:model/export?format=csv|json&limit=N
```

Streams up to `EXPORT_CAP = 10_000` rows through cursor pagination
under the hood and returns one body. Sets `Content-Disposition:
attachment; filename="<target>-<table>.<ext>"` so browsers download
the file. CSV uses RFC-4180-style escaping (quote-wrap on commas,
quotes, or newlines; double up embedded quotes).

**Schema search (Phase 4).**

```
GET /api/targets/:key/search?q=<term>
```

Case-insensitive substring over models, fields, enums (and variants),
types, mixins, procedures. Hits return `kind`, optional `model`,
`name`, and a short `detail` so the dropdown can present them. The
search bar in the header debounces on input and shows the dropdown
inline.

**Audit log (Phase 4).** Every successful write (CREATE / UPDATE /
DELETE) is appended to an in-memory ring buffer (cap **500**, FIFO
when full) attached to the workspace. The `Audit` button in the
header opens an overlay listing the most recent entries:

```
GET /api/audit?limit=N
```

Returns newest-first. Entries carry `id`, `at` (RFC-3339), `target`,
`model`, `op`, and the row's `pk` (for CREATE, the post-insert value
the DB filled in).

**SQLSTATE → VALIDATION_ERROR mapping (Phase 4).** Constraint
failures from the driver are now mapped into the same per-field
`VALIDATION_ERROR` envelope the in-process validators produce, so the
UI can drop the message next to the input that broke:

| Source                       | Code           |
| ---------------------------- | -------------- |
| Postgres `23505` / SQLite `SQLITE_CONSTRAINT_UNIQUE` / `…_PRIMARYKEY` | `UNIQUE`       |
| Postgres `23503` / SQLite `SQLITE_CONSTRAINT_FOREIGNKEY`             | `FOREIGN_KEY`  |
| Postgres `23502` / SQLite `SQLITE_CONSTRAINT_NOTNULL`                | `REQUIRED`     |
| Postgres `22001` (string truncation)                                 | `LENGTH`       |
| Postgres `22P02` (invalid text representation)                       | `TYPE_MISMATCH`|
| Postgres `23514` / SQLite `SQLITE_CONSTRAINT_CHECK`                  | `REGEX`        |

Unrecognized driver errors still surface as `DATABASE_ERROR` (500).

**Validation codes.** Two new codes on top of Phase 3:

- `UNIQUE` — unique-constraint violation from the database.
- `FOREIGN_KEY` — foreign-key violation from the database.

**UI surfaces (Phase 4).**

- **Tools row.** Above the records table: an op selector + "Show SQL"
  button that fetches the preview and renders it as monospace SQL +
  bind list. Next to it: "Export JSON" / "Export CSV" links that
  point straight at the export endpoint so the browser handles the
  download.
- **Drift dots.** Each model in the sidebar carries a small status
  chip when its live shape doesn't match the schema.
- **Search.** The header's search input fans out to
  `/api/targets/:key/search` on every keystroke; results render in a
  dropdown below the input.
- **Audit overlay.** "Audit" button next to the target switcher
  toggles a 28rem-wide overlay listing recent writes by timestamp.

**Scope notes.**

- Audit log is in-memory only by design — Studio is a local admin
  tool. Restarting the binary clears the buffer.
- Drift inspection talks to `information_schema` (Postgres) and
  `PRAGMA table_info` (SQLite). API-backed targets are reported as
  `unsupported`.
- Export is bounded at 10_000 rows. Larger pulls should use the
  underlying database directly.

### Studio rewrite — Phase 1c + 3 (UI polish + write path)

Studio gains create / update / delete and the UI polish that goes
with it.

**Write API.** Three new endpoints:

```
POST   /api/targets/:key/models/:model/records          -> 201 + row
PATCH  /api/targets/:key/models/:model/records/:pk      -> 200 + row
DELETE /api/targets/:key/models/:model/records/:pk      -> 200 + row
```

All three reject requests against `mode = "ro"` targets with **403
FORBIDDEN**. Writes are wired on all three data sources: Postgres
uses `INSERT/UPDATE/DELETE … RETURNING *` wrapped in `row_to_json` for
type-blind projection; SQLite mirrors the shape with `RETURNING
json_object(...)`; the API source POSTs/PATCHes/DELETEs to the
upstream service's generated `/api/<plural-snake-model>` routes.

The Postgres write path binds typed values based on the field's
declared scalar — `String`/`Uuid`/`Cuid`/`Decimal`/`DateTime`/`Bytes`
as text, `Int` as `i64`, `Float` as `f64`, `Boolean` as `bool`, `Json`
through `sqlx::types::Json`. Anything else (enums) binds as text and
relies on the DB's enum cast.

**Validator pass-through.** A new `validators` module mirrors the
framework's macro-side validators (`@email`, `@length(min:, max:)`,
`@range(min:, max:)`, `@regex("...")`, `@uri`, `@iso4217`) against the
incoming JSON payload before Studio hits the database. Failures
surface as **422 VALIDATION_ERROR** with a structured per-field detail
list the UI can render inline:

```json
{
  "error": {
    "code": "VALIDATION_ERROR",
    "message": "payload failed validation",
    "fields": [
      { "field": "title", "code": "LENGTH", "message": "field 'title' must be at least 3 characters long" },
      { "field": "authorEmail", "code": "EMAIL", "message": "field 'authorEmail' is not a valid email address" }
    ]
  }
}
```

Validation codes (all `SCREAMING_SNAKE_CASE`): `REQUIRED`,
`TYPE_MISMATCH`, `EMAIL`, `LENGTH`, `RANGE`, `REGEX`, `URI`, `ISO4217`.
The error envelope adds a `fields: []` array — omitted entirely on
non-validation errors so the existing error contract is unchanged.

**UI updates (Phase 1c + 3).**

- **Typed relation picker.** Drawer's relation follow swaps the free
  text input for a dropdown built from the model's `is_relation`
  fields. Labels show `<field> → <target> (<arity>)`.
- **RO / RW badge.** Each model header now displays a small badge
  reflecting the target's mode, so users see at a glance whether
  edits are allowed.
- **Create flow.** RW targets expose a `+ New` button above the
  records table that opens an inline form with one input per writable
  field. Validation errors surface per-field inline; on success the
  table reloads.
- **Edit flow.** RW targets expose an **Edit** button in the drawer
  that turns the field list into editable inputs. **Save** PATCHes
  the row; the response replaces the drawer's view. Per-field
  validation errors appear inline.
- **Delete flow.** RW targets expose a **Delete** button in the
  drawer guarded by a `window.confirm()` prompt. On success the
  drawer clears and the table reloads.
- **Pretty JSON viewer.** Object/array cell values in the drawer now
  render through `serde_json::to_string_pretty`.

**Error codes.** Two additions on top of Phase 1b's set:

- `FORBIDDEN` (403) — target is read-only.
- `VALIDATION_ERROR` (422) — payload-level validation failure with
  per-field detail.

The earlier (`BAD_REQUEST`) code is now reserved for malformed request
bodies (e.g. invalid JSON); validation errors get their own code so
the UI can route them into per-field error displays.

#### Scope notes

- Validators run before the DB. Constraint-level failures (UNIQUE,
  NOT NULL, CHECK, type mismatch beyond what we catch) still surface
  as `500 DATABASE_ERROR` with the underlying driver message; mapping
  SQLSTATE / SQLite extended codes to friendlier validation
  envelopes is Phase 4.
- The UI's create / edit form is a single text-input per field; typed
  pickers for enums and rich editors for JSON / DateTime / Decimal
  are Phase 1d.
- API targets accept writes and forward them to the upstream's REST
  routes verbatim. The upstream's own policy/auth enforces what's
  actually allowed.

### Studio rewrite — Phase 2 (`studio eject` + bundled UI)

Two things land in this phase. Both are about making Studio
distributable rather than dev-only.

**`cratestack studio eject --out <dir>`** writes a writable copy of
Studio's Leptos+Trunk UI into the target directory: `Cargo.toml`,
`Trunk.toml`, `index.html`, `src/{lib,api,app,types}.rs`, and a
purpose-built `README.md` that explains the standalone build flow.
Generated artifacts (`dist/`, `target/`, `Cargo.lock`) are skipped so
the eject output is a clean checkout. The UI tree is embedded into the
framework binary at compile time via `include_dir!`, so eject is a
single-step copy with no template substitution to drift.

```
cratestack studio eject --out ./fork
# wrote 9 files; cd ./fork && trunk serve
```

`--force` lets you overwrite an existing non-empty directory; without
it, eject refuses to clobber.

**`embed-ui` cargo feature** bundles the Trunk release build into the
Studio binary via `rust-embed`. Build flow:

```bash
cd crates/cratestack-studio/ui && trunk build --release
cargo build -p cratestack-cli --bin cratestack \
  --features cratestack-studio/embed-ui
```

With the feature on, `cratestack studio run` serves the SPA at `/`,
keeps the JSON API mounted at `/api/*`, and falls back to `index.html`
for unknown paths so the browser's client-side routing works. With
the feature off (the default), `/` still serves the Phase 1b stub
explainer so the binary stays minimal for dev.

Wiring: API routes are mounted before the UI routes, so any future
overlap resolves in favor of the JSON surface. The bundled-UI tests
explicitly assert that `/api/targets` still hits the JSON handler
when the SPA fallback is in play.

#### Crate / module changes

- `cratestack-studio` gains `mod eject` (with `eject()`, `EjectOptions`, `EjectError`, `EjectReport`) and an `embed-ui`-gated `mod ui_assets`.
- `cratestack-studio-generator` is now a thin re-export of `cratestack_studio::eject` so the CLI's existing import surface keeps working. New code should depend on `cratestack-studio` directly.
- `cratestack-cli`'s `studio eject` subcommand gains `--force` and now prints the eject report (file count + next-steps hint).
- New workspace deps: `include_dir = "0.7"`, `rust-embed = "8"` (used only when the `embed-ui` feature is on).

#### Scope notes

- The `embed-ui` feature requires a Trunk release build to have produced `crates/cratestack-studio/ui/dist/`. Building the feature without that tree fails fast at the embed step.
- Eject's output README points users at the framework's docs for upstream upgrades. There's no automated re-eject path — a forked UI is a fork.

### Studio rewrite — Phase 1b (read API completions + Leptos UI)

Phase 1b finishes the read story. SQLite targets are now a first-class
driver, the `@relation` traversal endpoint is wired, the API-backed
list/get path talks to deployed CrateStack services, and a Leptos+Trunk
web UI consumes all of it from the browser.

**SQLite via rusqlite.** A new `data::sqlite::SqliteSource` opens a
SQLite connection per target and projects rows through SQLite's
`json_object(...)` so the rest of the pipeline stays identical to the
Postgres path. Studio doesn't use `sqlx-sqlite` because the workspace's
`rusqlite 0.39 → libsqlite3-sys 0.37` pin conflicts with sqlx-sqlite's;
the rusqlite-based source has no such conflict. `[target.db]` URLs
accept `sqlite:`, `sqlite://`, `sqlite::memory:`, and bare file paths.

**Relation follow.** New endpoint
`GET /api/targets/:key/models/:m/records/:pk/rel/:field`. The
resolver reads `@relation(fields: [...], references: [...])` symmetrically
on both ends of a relation: the target is the field's declared type,
the source row's `fields[0]` supplies the bound value, and we filter
the target table on `references[0]`. List-arity fields return a paginated
page; Required-arity fields return a single optional row. Both sides
of the relation must declare `@relation` (which is what the CrateStack
parser already enforces).

**API list/get.** `data::api::ApiSource` now talks to a deployed
CrateStack service over the same REST routes the generated TypeScript
and Dart clients use: `GET <base>/api/<plural-snake-model>` for list,
`GET <base>/api/<plural-snake-model>/{id}` for find_unique. Studio
maps its cursor abstraction onto the upstream's offset/limit pagination
by encoding the next offset as the opaque cursor string. Auth headers
follow `[target.api.auth]` (`bearer { token = … }` or `header { name,
value }`). Relation follow against API targets returns `UNSUPPORTED` —
the generated REST surface doesn't expose arbitrary column filters.

**Dev CORS.** `[workspace] cors_dev = true` (the default) layers a
permissive CORS layer on the router so a Trunk dev server on
`localhost:8080` can talk to the Studio backend on `localhost:7878`.
Set `cors_dev = false` when binding to a wider interface.

**Leptos UI.** New `crates/cratestack-studio/ui/` crate — a Leptos
CSR app built by Trunk, intentionally excluded from the workspace so
`cargo check --workspace` doesn't pull in the `wasm32-unknown-unknown`
toolchain. Surface:

- Header with workspace name and target switcher (shows mode + db/api capability).
- Left sidebar listing the selected target's models.
- Records table with cursor-based pagination (previous/next).
- Record drawer with a per-field view, a relation-follow input, and a
  "Copy Rust query" button that writes the find_unique snippet to the
  system clipboard.

Run locally with `cratestack studio run` in one terminal and
`trunk serve` in `crates/cratestack-studio/ui/` in another; Trunk's
proxy forwards `/api/*` to the backend on port 7878.

**Error envelope additions.** Two new stable codes: `UNKNOWN_FIELD`
(unknown field name on relation follow, 404) and `NOT_A_RELATION`
(field exists but isn't a relation, 400). `INTERNAL_ERROR` is reserved
for blocking-task panics during the SQLite path.

#### Scope notes

- Relation follow is read-only and supports the two common shapes
  (outgoing 1-1 / many-1, inbound 1-many). Many-to-many through a
  junction table returns `UNSUPPORTED`.
- The UI's relation follow currently takes the field name as a free
  text input — a typed dropdown lands in Phase 1c once the UI threads
  the per-model relation field list down to the drawer.
- The Studio binary still ships without the UI compiled in. Phase 2's
  `studio eject` writes the UI's sources to a writable workspace; Phase
  2 / 3 also adds the `rust-embed` bundle for single-binary distribution.

### Studio rewrite — Phase 1a (read API)

The studio gains a real backend. `cratestack studio run` now parses
each target's `.cstack`, opens a sqlx Postgres pool (when the target
has a `[target.db]` block), and serves six read endpoints:

```
GET /api/targets
GET /api/targets/:key/schema
GET /api/targets/:key/models
GET /api/targets/:key/models/:model/records?cursor=…&limit=…
GET /api/targets/:key/models/:model/records/:pk
GET /api/targets/:key/models/:model/snippet?pk=…
```

`/snippet` returns a Rust `find_unique` call against the macro
delegate so you can paste it into a service crate. Primary-key
literals are typed: `String`/`Cuid`/`Uuid`/`Decimal` IDs render as
`"…".to_owned()`, `Int` IDs as `42_i64`.

Pagination is cursor-based on the model's `@id`. Cursors are bound as
text and cast in SQL (`$1::bigint` for Int PKs, no cast for text-shaped
PKs) so the Rust side stays blind to column types. Row projection uses
Postgres's `row_to_json(t.*)` over the model's scalar columns, which
keeps the dynamic decode path off the type-OID treadmill.

Studio now reads `env:NAME` and `file:PATH` references in
`studio.toml`. `target.db.url` and `target.api.auth.{token,value}` are
resolved at boot; unset env vars and missing files surface a load-time
error that names the bad config field.

API responses use a uniform error envelope —
`{"error": {"code": "…", "message": "…"}}` — with stable codes
(`UNKNOWN_TARGET`, `UNKNOWN_MODEL`, `NO_PRIMARY_KEY`,
`INVALID_PRIMARY_KEY`, `UNSUPPORTED`, `DATABASE_ERROR`,
`UPSTREAM_ERROR`).

#### Scope limits

- **Postgres only.** The workspace currently pins `rusqlite` (used by
  `cratestack-rusqlite` and `cratestack-client-store-sqlite`) against
  `libsqlite3-sys` 0.37, which conflicts with `sqlx-sqlite`'s pin.
  Phase 1b adds an alternate SQLite path that uses `rusqlite` directly
  so the two crates can coexist.
- **No relation follow yet.** `/api/targets/:key/models/:m/records/:pk/rel/:f`
  lands in Phase 1b alongside the UI.
- **API-only targets return 501 on list/get.** Schema and snippet
  endpoints work because they read the parsed schema, not the upstream;
  list/get against `[target.api]` targets is wired in Phase 1b.
- **Primary-key types.** Phase 1a accepts `String`, `Cuid`, `Uuid`,
  `Decimal`, and `Int`. Other PK types (`DateTime`, `Bytes`, etc.)
  return `UNSUPPORTED`.

### Studio rewrite — Phase 0 (breaking)

The Jinja-templated `cratestack generate-studio` scaffold is removed. In its
place is a new crate, `cratestack-studio`, and a new CLI surface,
`cratestack studio`, with three subcommands:

```sh
cratestack studio init                  # writes ./studio.toml
cratestack studio run                   # binds 127.0.0.1:7878 by default
cratestack studio eject --out ./out     # Phase 2 — currently returns NotImplemented
```

The studio now reads a workspace file (`studio.toml`) that lists one or
more `[[target]]` blocks. Each target points at a `.cstack` schema and
declares how the studio reaches its data: a `[target.db]` block for
direct sqlx connections, a `[target.api]` block for a deployed
cratestack service, or both. A target with neither channel is rejected
at load time.

Phase 0 only ships the skeleton: config loader, target validation, and
an Axum server that exposes `/` (stub page) and `/api/health` (workspace
+ target summary). Schema introspection, record browsing, mutations, and
the Leptos UI follow in Phases 1-4.

`cratestack-studio-generator` is now a transitional shim. Its 0.3.x
public API (`generate_package`, `StudioGeneratorConfig`,
`StudioGeneratorContext`, `StudioProfile`, `GeneratedStudioFile`,
`GeneratedStudioPackage`) is gone; the only remaining surface is a
placeholder `eject()` that will, in Phase 2, copy `cratestack-studio`'s
own sources into an output directory for users who want to fork the UI.

Migration for existing `generate-studio` users: run `cratestack studio
init` to seed a `studio.toml`, fill in your schemas and connection
strings, then `cratestack studio run`. There is no automated migration
of the 0.3.x multi-crate output — it was generated code and should be
regenerated from the new shape.

### RPC transport (v1): `transport rpc` as an alternative to REST

A `.cstack` schema now picks exactly one generation style via a
top-level `transport rest|rpc` directive (default `rest`, so existing
schemas parse unchanged) — one binding's worth of public surface, not
both. Under `transport rpc`, every CRUD verb per model and every
procedure gets an op id (`model.User.list`, `procedure.publishPost`),
dispatched over two endpoints instead of a route per model/verb:

```
POST /rpc/:op_id       # unary
POST /rpc/batch        # server may parallelize; no in-batch dependencies,
                        # no transactional mode — use a procedure or two
                        # round trips for composite ops
```

The op id lives in the URL rather than the request body — operationally
honest, since nginx/CDN/HTTP tracing all work per-route that way — and
client codegen branches on the schema's transport style, so a generated
SDK ships one client's worth of code, not both (#20–#24, examples in
#27). Error responses use gRPC-style codes in a stable `RpcErrorBody`
shape (#23). Streaming (`application/cbor-seq`) needed no code change
at all: content negotiation on the existing sequence encoder already
handled it (#24).

**Deferred:** the WebSocket binding and `@@subscribe`-driven
subscriptions from the original design are not part of this release —
today's audit/event-bus consumers are server-to-server and don't need
a WS channel, so this is picked up when a concrete consumer needs it,
not before (#25).

### ORM additions

Landed alongside the RPC work above, independent of transport style:

- **Transaction-aware writes**: `.for_update()` and `update_many` join
  the existing write surface, both participating correctly in an
  ambient transaction (#26).
- **Composite-key upsert** and **`find_unique` detail policy** support
  (#28).
- **Nullable-OR filter** and a **`COALESCE` multi-column filter** for
  querying across nullable columns without hand-written SQL (#29).
- **`aggregate`**, **`delete_many`**, and `NULLS FIRST`/`NULLS LAST`
  ordering (#37).
- **JSONB filter operators** — `json_has_key` + `json_get_text` (#42).
- **`FindMany.include()`** — to-one relation side-loading in a single
  round trip (#44).
- **PostGIS spatial filters** — `covers_geography` + `dwithin_geography`
  (#48).
- **Column projection** — `find_*.select(...)` returning a typed
  `Projection<T>` instead of the full model (#51).
- **`ProjectedFindMany.run_in_tx`**, plus an `enum` `Default` fix (#55).

### Client streaming (cbor-seq)

The generated clients gain first-class consumers for the streaming
transport introduced above:

- **Rust**: `RpcClient::call_streaming` returns an `mpsc::Receiver`,
  fed by a `cbor-seq` streaming decoder (#30, #34). Also gains a typed
  batch API — same method, two consumption modes (#53).
- **Dart**: `CborSeqStreamTransformer` + a decoder-handle contract
  (#43), and an `rpc_call_streamed` FFI entrypoint for
  `/rpc/{op_id}` (#39).
- **Flutter**: `execute_streamed` FFI shim over the cbor-seq path
  (#33), and `FlutterCborSeqDecoder` for `dio`-driven streaming (#40).
- **Codegen**: client generators now branch on `Schema.transport` to
  emit RPC clients where the schema calls for them (#32, #50).

### Workspace-wide 200-LoC refactor

Every `.rs` file under `crates/*/src/` is now ≤200 LoC, landed across 16
PRs (#57–#76). No public API changes — all splits preserve the crate
surface via `pub use` re-exports. The major rewrites:

- `cratestack-sqlx` and `cratestack-rusqlite` delegate / render / batch /
  value modules split into focused submodules
- `cratestack-axum` idempotency, rpc, transport, ratelimit, headers,
  codec all broken into per-concern files
- `cratestack-macros` four giants split (include / model / axum /
  relation), medium files re-grouped
- `cratestack-client-{dart,rust,typescript,flutter}` `lib.rs` split into
  per-concern modules (largest: client-rust at 2369 → 18 submodules)
- `cratestack-parser` 880-line `parse.rs`, 1086-line `validate.rs`, and
  1336-line `tests.rs` split per topic
- `cratestack-lsp` `main.rs` (1273 LoC) split into 11 submodules
- `cratestack-client-dart` README and rpc-runtime jinja templates split
  via `{% include %}` fragments (loader sets
  `set_keep_trailing_newline(true)` for byte-identical output)
- Inline `#[cfg(test)] mod tests` blocks throughout the workspace
  extracted into `tests_<topic>.rs` siblings

### README fixups

Four crate READMEs (`cratestack-axum`, `cratestack-sqlx`,
`cratestack-client-rust`, `cratestack-parser`) still referenced the
pre-0.3.0 macro names (`include_schema!`,
`include_client_macro!`) — updated to the current
`include_server_schema!` / `include_client_schema!`. The `client-rust`
README's two duplicate sections (one per old macro) collapse into one.

### Other

Test-support scaffolding (`tests/support/pg.rs`) covering
compose/testcontainers/skip backend selection for PG-backed integration
tests (#19), and an internal `cratestack-axum` module split
(codec/transport/headers/query) with deduped RPC helpers (#31).

## 0.3.2 (2026-05-14)

### Batch primitives — tRPC-style per-item envelope

Five new ORM methods on every model delegate, on both the sqlx (server) and rusqlite (embedded) backends:

```rust
cool.account().batch_get(vec![1, 2, 999]).run(&ctx).await?
cool.account().batch_create(vec![input_a, input_b]).run(&ctx).await?
cool.account().batch_update(vec![(1, patch_a, Some(0)), (2, patch_b, None)]).run(&ctx).await?
cool.account().batch_delete(vec![1, 2]).run(&ctx).await?
cool.account().batch_upsert(vec![input_a, input_b]).run(&ctx).await?
```

Every batch call returns `Result<BatchResponse<M>, CoolError>`. The outer `Result` is reserved for whole-batch infrastructure failures (size cap exceeded, duplicate input keys, DB connection lost). Per-item failures (validation, policy denial, NotFound, stale `if_match`, PK conflict) ride inside the envelope as `BatchItemStatus::Error { error: BatchItemError { code, message } }`, with `index` preserved so callers can pair results back to their input position.

```json
{
  "results": [
    { "index": 0, "status": "ok", "value": { ... } },
    { "index": 1, "status": "error", "error": { "code": "POLICY_DENIED", "message": "..." } },
    { "index": 2, "status": "ok", "value": { ... } }
  ],
  "summary": { "total": 3, "ok": 2, "err": 1 }
}
```

### Transactional model

- **Two single-statement ops** (`batch_get`, `batch_delete`) issue one `SELECT … WHERE pk IN (…)` or `DELETE … WHERE pk IN (…) RETURNING …`. Policy predicates merge into the WHERE; rows that don't match (because they don't exist, were already tombstoned, or the read/delete policy hid them) surface as per-item `NOT_FOUND`.
- **Three savepointed ops** (`batch_create`, `batch_update`, `batch_upsert`) run all items in one outer transaction with a per-item `SAVEPOINT`. A per-item failure rolls back its savepoint only — successful items in the same batch still commit. The audit log records one row per successful item, with the outer commit timestamp; failed items leave no audit row, no event outbox entry, no row mutation.
- The cap is `1000` items per call (`cratestack_core::BATCH_MAX_ITEMS`); over-sized batches are rejected before any SQL runs.

### Loud-fail on duplicate input keys

The framework refuses batches with duplicate primary keys at the outer guard, returning `CoolError::Validation` (or `RusqliteError::DuplicateBatchKey` on the embedded side) with the indices of the first and duplicate occurrences. Silently collapsing duplicates would break the per-item `index` mapping the envelope promises and hide caller bugs; we want callers to dedupe at the boundary they own.

Detection runs on:

- the PK list for `batch_get` / `batch_delete`
- the per-item PK in `batch_update` items
- `UpsertModelInput::primary_key_value()` for `batch_upsert`

`batch_create` skips the check — `CreateModelInput` doesn't expose the PK generically, and duplicate client-supplied PKs already trip the database's unique constraint per-item (surfacing as `CoolError::Conflict` in that item's envelope, while the rest of the batch commits cleanly via savepoint isolation).

### Internal

- New types in `cratestack-core`: `BatchItemResult<T>`, `BatchItemStatus<T>`, `BatchItemError`, `BatchSummary`, `BatchResponse<T>`, `BatchRequest<I>`, `BATCH_MAX_ITEMS`, `find_duplicate_position`.
- New trait in `cratestack-sql`: `ModelPrimaryKey<PK>`, emitted by the macro on every generated model struct. Used by `batch_get` / `batch_delete` to pair returned rows back to their input position.
- New helper in `cratestack-sql`: `find_duplicate_sql_value` for upsert-side dedup, since `SqlValue::Float` / `SqlValue::Decimal` don't admit a sound `Hash` impl.
- New `RusqliteError` variants: `BatchTooLarge { actual, maximum }` and `DuplicateBatchKey { first, duplicate }`.

### Worked example

The `examples/embedded-cli` notes app gains three batch subcommands that walk through the envelope in real terminal output:

```text
$ notes import bulk-load.json
OK  [0] 11111111-…  first
OK  [1] 22222222-…  second
summary: 2 total, 2 ok, 0 err

$ notes bulk-done 11111111-… 99999999-…
OK  [0] 11111111-…  first
ERR [1] NOT_FOUND: no row matched
summary: 2 total, 1 ok, 1 err
```

- `notes import <file.json>` — `batch_upsert` over a JSON file; replays converge.
- `notes bulk-done <id> [id...]` — `batch_update` to mark complete.
- `notes bulk-delete <id> [id...]` — `batch_delete`.

### Deferred

- **Auto-generated `POST /<model>/batch-*` axum routes**: the wire envelope types (`BatchRequest<I>` / `BatchResponse<T>`) are stable in `cratestack-core` so apps can hand-roll a thin handler against the ORM today. Macro-driven route emission per model lands in a follow-up.
- **Per-item `if_match` on the embedded `batch_update`**: the rusqlite layer doesn't enforce `@version` for single rows either; consistency over surprise.

## 0.3.1 (2026-05-14)

### New crate: `cratestack-migrate` — schema diff + migration generator

Implements ADR-0004, the *authoring* side of the migration story: a new
`cratestack-migrate` crate diffs a parsed `.cstack` against a committed
snapshot and emits per-backend SQL migrations. The runner (already in
`cratestack-sqlx`) is unchanged — it consumes the generated SQL
identically to hand-written migrations.

```
cratestack migrate diff --schema schema.cstack --out-dir migrations --backend both --name <slug>
```

Per-backend output lives under
`migrations/<postgres|sqlite>/<timestamp>_<slug>/` as `up.sql` /
`down.sql`, alongside a committed `schema.snapshot.json`. The diff
engine produces a backend-agnostic op list ordered by DDL dependencies
(enums → renames → drops → creates → adds → check constraints → enum
drops), covering table/column add-drop, indexes (from `@unique`),
column type/nullability/default changes, renames (`@@rename` /
`@rename`), enums, and check constraints (`@db_enforce` promotion of
`@range` / `@length` / `@iso4217`).

**Destructiveness gating.** Every op is classified Safe / Lossy /
Blocking; `--allow-destructive` is required to write any migration
containing a lossy op, and `down.sql` for a lossy migration is an
explicit error stub (`RAISE EXCEPTION` / `RAISE(FAIL, ...)`) rather
than a real rollback — matching the runner's irreversible-by-default
posture (#16).

**Deferred (intentional):** `migrate verify` and `migrate drift` need
ephemeral DB spawning and live introspection, each with its own CI
footprint; view-block IR ops need the `view` block itself (ADR-0003)
built out first; `DropEnumVariant` needs a Postgres swap-dance plus a
backfill plan for referencing rows.

### Examples, docs, and CI

- Pure-Rust example set covering all three 0.3.0 macros side by side
  (#10), and a root README rewrite for the macro split (#11).
- In-browser embedded SQLite example plus a wasm32 facade refactor
  (#12); `embedded-expo` × `embedded-flutter` × `tauri-native` (#14);
  `embedded-daemon` + `embedded-webhook` showing async I/O layered
  around the sync `ModelDelegate` (#15).
- CI's rustdoc job now restricts to the framework crates so it doesn't
  pull in GTK transitively via the Tauri examples (#13).

### Upsert primitive

New `.upsert(input)` on every model whose `@id` is client-supplied (i.e. has no `@default(...)`). Backed by `INSERT … ON CONFLICT (<pk>) DO UPDATE …`. Available on both the sqlx (server) and rusqlite (embedded) backends.

```rust
// Server (sqlx) — both create and update policies enforced, event/audit
// driven off a SELECT … FOR UPDATE probe inside the same transaction.
cool.tag().upsert(CreateTagInput { id, label }).run(&ctx).await?;

// Embedded (rusqlite) — single statement, no audit/event machinery.
delegate.upsert(CreateTagInput { id, label }).run()?;
```

Models with server-generated PKs (`@id @default(cuid())`, etc.) get **no** `UpsertModelInput` impl — calling `.upsert(...)` on them is a compile error rather than a runtime "not supported." Unique-key (non-PK) conflict targets are deferred.

Semantics:

- **Both create and update policies must allow the call** — evaluated at call time, before the runtime knows which branch will fire. Pre-flighting a read to pick a policy slot would leak row existence to the caller.
- **`@version` columns are bumped server-side** on the update branch (`<table>.<col> + 1`). `if_match` is not supported on upsert — use `.update(...).if_match(...)` if you need it.
- **Soft-deleted rows act as "no row"**: the INSERT branch will then trip the PK uniqueness constraint, which is the right outcome (refuse to silently revive a tombstone).
- **Event / audit fan-out** picks `Created` vs `Updated` based on whether the `SELECT FOR UPDATE` probe saw a row — not Postgres `xmax`, so the rusqlite mirror stays trivial.
- **Auth-derived defaults (`@default(auth().*)`) are excluded from the update branch** — they're identity bindings, and clobbering them on update would turn upsert into "take ownership of any row I name." The full list of columns the update branch is allowed to overwrite is exposed on `ModelDescriptor::upsert_update_columns`.

### Internal

- `ModelDescriptor::new(...)` gained one trailing argument (`upsert_update_columns`). Schemas built through `include_*_schema!` are unaffected; hand-rolled descriptors need the extra `&[]`.

## 0.3.0 (2026-05-13)

### Headline: three macros, one schema, no dead weight

The single `include_schema!` macro is gone. In its place are three role-specific macros that emit only what each deployment needs. No more mobile apps transitively pulling `sqlx` they don't use; no more server builds carrying `rusqlite` for nothing.

```rust
// Server (Postgres via sqlx) — full ORM, axum routes, procedures, events
include_server_schema!("schema.cstack", db = Postgres);

// Embedded (rusqlite) — works native and on `wasm32-unknown-unknown` via OPFS
include_embedded_schema!("schema.cstack");

// HTTP client — model/input stubs, procedure clients, zero DB
include_client_schema!("schema.cstack");
```

The split is **strict**: `include_server_schema!` does not emit anything rusqlite-related, and `include_embedded_schema!` does not emit anything sqlx-related. Each deployment shape pays only for its own surface.

### Breaking changes

- **Removed `include_schema!`.** Migrate server callers to `include_server_schema!("…", db = Postgres)`. Migrate sqlite/embedded callers to `include_embedded_schema!("…")`.
- **Renamed `include_client_macro!` → `include_client_schema!`** for naming consistency with the new macros.
- **`include_server_schema!` requires a `db = …` argument.** Today only `db = Postgres` is accepted; the parser is wired so adding `MySql` / `Sqlite`-via-sqlx in a future release is non-breaking at call sites that already pass `db = Postgres`.
- **`include_embedded_schema!` emits `::cratestack_rusqlite::*` paths**, not `::cratestack::*`. Embedded consumers should list `cratestack-rusqlite` and `cratestack-macros` directly in their `Cargo.toml`; the heavyweight `cratestack` facade is no longer required for an embedded build.
- **Deleted the `cratestack-sqlite-wasm` crate.** Originally written as a separate wasm32 backend; superseded by `rusqlite 0.39`, which targets wasm32 transparently via `sqlite-wasm-rs`. Use `cratestack-rusqlite` with the `wasm32-unknown-unknown` target and the new `cratestack_rusqlite::opfs::install_opfs_vfs()` helper (must run inside a Dedicated Worker).
- **Bumped `rusqlite` to `0.39`** (from the previously-resolved `0.32`). Internal `u64` columns now require the `fallible_uint` feature (enabled by default in our workspace pin).
- **Internal: `cratestack-sqlx` migrated off the `sqlx` umbrella crate** to depend on `sqlx-core` + `sqlx-postgres` directly. The umbrella's `sqlx-sqlite` leaked into the resolve graph and conflicted with `rusqlite 0.39`'s `libsqlite3-sys 0.37`. Public surface stays as `cratestack::sqlx::*` via a compatibility shim in `cratestack-sqlx` — no consumer changes required for code that referenced the facade path.
- **Internal: `cratestack-lsp` migrated from unmaintained `tower-lsp 0.20` to `tower-lsp-server 0.23`.** The fork ports the same crate to native `async fn` in traits (Rust 1.75+), drops `#[async_trait]` attributes, renames `lsp_types` → `ls_types`, and switches `Url` → `Uri` (from `fluent-uri`). User-facing LSP behavior unchanged.

### Migration cheat sheet

| Before | After |
|---|---|
| `include_schema!("schema.cstack");` (server context) | `include_server_schema!("schema.cstack", db = Postgres);` |
| `include_schema!("schema.cstack");` (sqlite/mobile context) | `include_embedded_schema!("schema.cstack");` |
| `include_client_macro!("schema.cstack");` | `include_client_schema!("schema.cstack");` |
| `use cratestack::include_schema;` | `use cratestack::{include_server_schema, include_embedded_schema, include_client_schema};` (pick what you need) |

### New features

- **In-browser SQLite ORM.** `cratestack-rusqlite` now compiles to `wasm32-unknown-unknown`. The new `cratestack_rusqlite::opfs::install_opfs_vfs(&OpfsOptions::default()).await?` installs the OPFS SAH-pool VFS so `RusqliteRuntime::open(filename)` persists across page reloads. Must run inside a Dedicated Worker.
- **Single SQLite backend everywhere.** The same `cratestack-rusqlite` crate now serves mobile (libsqlite3), desktop (libsqlite3), and browser (OPFS via `sqlite-wasm-rs`). One code path, one API.

### Known follow-ups

- `@@audit` and `@@emit` directives are currently no-ops in `include_embedded_schema!`. The local-journal / local-event-bus implementations need their own design pass (sync engine, conflict resolution); they will land in a follow-up release.
- `cratestack-sqlx` could lose its `cratestack::sqlx::*` compatibility shim once we've validated nobody depends on it externally. Tracked as a 0.4.0 cleanup.
- Multi-DB support (MySQL, SQLite-via-sqlx) for `include_server_schema!` — the `db = …` arg parser is ready; the codegen needs the abstraction.

## 0.2.3 (2026-05-12)

`cratestack-redis` gains **`RedisRateLimitStore`**, enforcing a single
global token-bucket per key across replicas via one atomic
read-refill-decrement-write Lua script; bucket state lives at
`<prefix>:rl:<sha256(key)>` with a self-refreshing `EXPIRE` so idle
keys evict themselves. Skips its live-Redis integration tests cleanly
when no Redis is configured, matching the sqlx-store test pattern
(#7).

## 0.2.2 (2026-05-12)

Docs-only: every crate README rewritten against its actual API
surface rather than aspirational/stale examples (#6).

## 0.2.1 (2026-05-12)

### New crate: `cratestack-rusqlite` — the embedded SQLite backend

The embedded backend's real implementation: `ddl`, `delegate`,
`render`, `row`, `runtime`, and `value` modules, plus an `ffi` layer
for non-Rust embedders (#4).

### New crate: `cratestack-redis` — `RedisIdempotencyStore`

A server-side Redis-backed idempotency store, sibling to
`cratestack-sqlx`'s `SqlxIdempotencyStore`, for multi-replica
deployments that need shared idempotency state across instances rather
than per-process memory. Atomicity comes from three Lua scripts
(`reserve_or_fetch`, `complete`, `release`) run via `EVALSHA` with
`NOSCRIPT` fallback; reservation lifetimes are driven by `PEXPIREAT`,
and token rotation on reclaim plus token/status guards inside
`complete`/`release` stop a stale handler from poisoning a newer
reservation. State lives in one Redis hash per `(principal, key)` at
`<prefix>:idem:<sha256(principal || 0x00 || key)>` (#5).

## 0.2.0 (2026-05-12)

The first version actually published to crates.io. (`v0.1.0` was never
published under that number — see the note at the bottom of this file.)

### Banking-readiness: a three-phase hardening pass

The framework's first push from e-commerce-production-grade toward
banking-grade, landed as one large merge (#2, #3):

- **Phase 1 — correctness & money.** `Decimal` scalar
  (feature-flagged `decimal-rust-decimal` / `decimal-bigdecimal`, the
  latter still a `compile_error!` stub), error redaction (4xx messages
  public, 5xx detail-only), optimistic locking (`@version` +
  If-Match/ETag), schema validation attributes (`@length` / `@range` /
  `@regex` / `@email` / `@uri` / `@iso4217`), idempotency
  (`IdempotencyLayer` + `SqlxIdempotencyStore`, opt-in via
  `Router::layer(...)`, not auto-wired into macro-generated routers).
- **Phase 2 — compliance & integrity.** Audit log (`@@audit`,
  before/after snapshots), field-level policy (`@readonly` /
  `@server_only`), transaction isolation (`@isolation("...")`),
  PII/data classification (`@pii` / `@sensitive`), correlation IDs
  (traceparent propagation).
- **Phase 3 — hardening & ecosystem.** HMAC signed envelope
  (`COSE_Sign1`/ES256 trait-ready, not yet implemented), rate limiting
  (`RateLimitLayer`), anti-replay nonce store, API versioning
  (`@api_version`), soft-delete (`@@soft_delete`, GC left as a
  follow-up), FIPS crypto feature flag (a real FIPS certification
  still needs a vendor-validated libcrypto), and a migration engine
  (`cratestack_migrations` table + `apply_pending` — schema-diff-driven
  generation was explicitly out of scope at this point; that landed
  later as `cratestack-migrate`, see `v0.3.1`).

**Known-outstanding at this point:** `IdempotencyLayer` still isn't
auto-wired into macro-generated routers by default; `RedisNonceStore`
doesn't exist yet (`RedisIdempotencyStore` and `RedisRateLimitStore`
land in `v0.2.1`/`v0.2.3`, right after this); `COSE_Sign1` has no real
ES256/EdDSA signing behind it yet, trait surface only.

### CLI, mixins, and the TypeScript client

- **`cratestack` CLI** for schema tooling, the framework's first
  command-line surface.
- **Mixin support** — `@use` composes shared field groups into
  `.cstack` models.
- **Generated TypeScript client** gains TanStack Query hooks, and a
  Rust **client-only macro** (the predecessor to what later became
  `include_client_schema!` in the `v0.3.0` three-macro split) for
  generated Rust clients, plus request-authorization support.
- **`cratestack-client-store-redis`** — a Redis-backed client-side
  state store.
- Backend-to-backend client guidance defaults to the CBOR codec and
  clarifies OAuth2 endpoint handling.

### Public release housekeeping

The repo's public GitHub Pages docs deployment (custom domain +
rustdoc root redirect) is fixed, and the codebase is scrubbed of
internal-only references from before the project's public rename —
this is the release the rest of this changelog's history starts
counting from.

---

`v0.1.0` doesn't have a section above because it was never published —
no crates.io release, no tag. It was the version number in `Cargo.toml`
during the project's pre-public "extraction" work (renaming from an
internal codename, stripping internal-only references, standing up the
CLI/docs/public-release plumbing) before the very first real release,
which shipped as `v0.2.0` above instead.
