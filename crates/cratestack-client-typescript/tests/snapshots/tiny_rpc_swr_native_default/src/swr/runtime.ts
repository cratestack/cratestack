// Generated CrateStack TypeScript RPC runtime for `transport rpc` schemas.
//
// Speaks the `/rpc/{op_id}` and `/rpc/batch` URL space defined by
// `cratestack-axum::rpc`. Unary calls POST the codec-encoded input
// directly; sequence/streaming calls POST the input and read back an
// `application/cbor-seq`-shaped body.
//
// `call()`/`batch()` run through the composable `links` chain (see
// `./links`, issue #182) before reaching the real network call;
// `stream()` runs through its own separate `streamLinks` chain (issue
// #277) terminating in a boundary-scan of the response instead of a
// single `Response` read — see `./links` for why the two chains are
// separate contracts.

import type { RpcLink, RpcLinkNext, RpcLinkRequest, RpcStreamLink, RpcStreamLinkNext } from "./links.js";
import { postBatchSeq, terminalStreamLink } from "./stream-terminal.js";
import { encodeBinaryAsJson, encodeWireFields } from "../models.js";
import { createCborCodec } from "@cratestack/cbor";
import { RpcCompactSession } from "./compact.js";
import { skipItem } from "./cbor-item.js";
import type { RpcCompactCall } from "./compact.js";

/** Serializable unary request, prepared before its first network attempt. */
export interface PreparedCall {
  version: 1;
  op: string;
  url: string;
  contract: string;
  keyTables: string;
  codec: string;
  headers: [string, string][];
  bodyBase64: string;
}

export type JsonPrimitive = string | number | boolean | null;
export type JsonValue = JsonPrimitive | JsonValue[] | { [key: string]: JsonValue };

// Hex-encoded SHA-256 of the schema's source bytes (issue #178) — baked in
// at generation time from `TypeScriptGeneratorConfig::schema_sha256`. Sent
// as `x-cratestack-schema-sha` on every unary/streaming/batch call so a
// client compiled against a stale `.cstack` schema shows up as a
// server-side `tracing::warn!`, never a rejection. Empty when the CLI
// wasn't given a schema fingerprint (e.g. this crate used as a library
// directly, or a test) — the header is simply omitted in that case.
export const SCHEMA_SHA256: string = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const SCHEMA_SHA_HEADER = "x-cratestack-schema-sha";

// Per-op contract digests (binding version 2, cratestack#1123): what a signed
// request to each op binds into its COSE AAD, keyed like the Rust client's
// `OP_CONTRACTS` (the RPC op id, or "<METHOD> <route template>" on REST, plus
// `batch` for `transport rpc`). Computed by the same `cratestack_core`
// function the Rust macros call, so the two cannot disagree. Not used by the
// unsigned runtime below: the sealers (ADR 0006 §11) read them.
export const OP_CONTRACTS: Readonly<Record<string, string>> = {
  "batch": "061926fefca5dba532237ef0c84e15ea03242b8225c2a157405e051d36f8fb92",
  "model.Widget.create": "228da84dff2be3cfebd977dd181d77cbac9c16ec29b68ff35ae2e24cb9a8fce5",
  "model.Widget.delete": "5e7fe6fb73e31541aaf4c2f4deb0ca76b5d62f2cda0f818ffd26059f87ba35a4",
  "model.Widget.get": "8e6eb5b6fa385c9ebbb8b133814d45ffa9d104a64c0d0eaba91c77c13991fba5",
  "model.Widget.list": "a25bc81651c3a009dff343087364d4f94d0073b86601b3a6896f05a4e818adf2",
  "model.Widget.update": "f701296a387b840990568629dc9e92499905a3224785df1686be732a2d420e8e",
  "procedure.echoName": "20341dec3ed5bb49f247effe3ced605d61f9630b3081d2e993f2a129a2025af5",
};
// Hex of the whole-contract digest: moves when any op's contract does.
export const CLIENT_CONTRACT_SHA256: string = "061926fefca5dba532237ef0c84e15ea03242b8225c2a157405e051d36f8fb92";

// Base64 of the compact wire key tables for every op above (the artifact
// `cratestack_core::compact::KeyTables::to_bytes` writes), read only when
// `compactKeys` is on (see `./compact`).
export const KEY_TABLES: string = "gwGChmJpZABkbmFtZQBmd2VpZ2h0AIJkbmFtZQCGhHNtb2RlbC5XaWRnZXQuY3JlYXRlWCAijahN/yvjz+vZd90YHXfLrJwW7Cm2j/Na4uJMuaj85QEBhHNtb2RlbC5XaWRnZXQuZGVsZXRlWCBef+b7c+MVQar0wvTesMp2tdYvLNoPgY/9JgWfh7o1pAABhHBtb2RlbC5XaWRnZXQuZ2V0WCCObrW2+jhcnru4sTOBTUX/qdEEpkwNDqupHHfBOZH7pQABhHFtb2RlbC5XaWRnZXQubGlzdFggolvIFlHDoAnf80MIc2TU+U0Ac7hmAbOmiW8FpOgYrfIAggABhHNtb2RlbC5XaWRnZXQudXBkYXRlWCD3ASlqOHuECZBWhincnpJJmQWjIkeF3xaGvnMqLUIOjgEBhHJwcm9jZWR1cmUuZWNob05hbWVYICA0Hew+1btJ8kfv/jztYF1h+WMLMIHS6ZPyoSmiAlr1AgA=";

/** Plugs into {@link CratestackRpcRuntime} to control how request bodies
 *  are encoded and response bodies are decoded. `contentType` is sent as
 *  both the request `Content-Type` and the response `Accept` header, so
 *  it must match a `Content-Type` the server's `CodecSet` actually
 *  serves — e.g. `"application/cbor"` for a backend whose `CodecSet`
 *  defaults to CBOR in production. The runtime
 *  resolves `@cratestack/cbor`'s `createCborCodec()` by default (issue
 *  #746); pass a different one via `CratestackRpcClientOptions.codec`. */
export interface CratestackRpcCodec {
  readonly contentType: string;
  encode(value: unknown): BodyInit;
  decode(bytes: Uint8Array): unknown;
}

/** JSON codec — pass `codec: jsonRpcCodec` explicitly to put JSON on the
 *  wire instead; `@cratestack/cbor`'s native codec is the default (issue
 *  #746). */
export const jsonRpcCodec: CratestackRpcCodec = {
  contentType: "application/json",
  encode(value: unknown): BodyInit {
    // `encodeBinaryAsJson` rewrites every `Uint8Array` (a `Bytes` field's
    // client-side type) into the integer array the wire uses. Applied
    // here rather than in `terminalLink`'s shared `encodeWireFields` pass
    // on purpose: a native CBOR codec wants the real `Uint8Array` so it
    // can emit a compact byte string, and only this JSON path needs the
    // lossy-looking conversion. See that function's own doc comment for
    // why `JSON.stringify` can't do it.
    //
    // The same walk turns every `bigint` (a `BigInt` field) into its
    // canonical decimal string, and it lives in the codec, not only in
    // `terminalLink`, on purpose: `@cratestack/link-batch` encodes a
    // batch of RAW inputs with the request's codec and never runs
    // `terminalLink`, so a conversion that lived only there would be
    // skipped by exactly the path that batches.
    return JSON.stringify(encodeBinaryAsJson(value) ?? null);
  },
  decode(bytes: Uint8Array): unknown {
    if (bytes.length === 0) {
      return undefined;
    }
    return JSON.parse(new TextDecoder().decode(bytes));
  },
};

const wireEncodingCodecs = new WeakMap<CratestackRpcCodec, CratestackRpcCodec>();

/** Wraps the native codec so `encode()` runs {@link encodeWireFields} first:
 *  a `bigint` (a `BigInt` field) becomes its canonical decimal string, and a
 *  {@link Decimal} its string, whoever called `encode()`.
 *
 *  `terminalLink` already does that for every request it builds, but
 *  `@cratestack/link-batch` does not go through it: it encodes a batch of
 *  RAW inputs with `request.codec` directly. Unwrapped, the native codec
 *  would take a `bigint` there and write a CBOR *integer*, silently, which a
 *  server refuses for a `BigInt` field. Converting in the codec itself
 *  means no caller can skip it. {@link jsonRpcCodec} does the same for the
 *  JSON side via `encodeBinaryAsJson`.
 *
 *  The wrapper is memoized per underlying codec, so two runtimes that share
 *  the native codec still hand `@cratestack/link-batch` ONE codec reference
 *  (it partitions batches by codec identity). */
function withWireEncoding(codec: CratestackRpcCodec): CratestackRpcCodec {
  let wrapped = wireEncodingCodecs.get(codec);
  if (wrapped === undefined) {
    wrapped = {
      contentType: codec.contentType,
      encode: (value: unknown): BodyInit => codec.encode(encodeWireFields(value)),
      decode: (bytes: Uint8Array): unknown => codec.decode(bytes),
    };
    wireEncodingCodecs.set(codec, wrapped);
  }
  return wrapped;
}

export interface CratestackRpcClientOptions {
  basePath?: string;
  fetch?: typeof fetch;
  headers?: HeadersInit | (() => HeadersInit | Promise<HeadersInit>);
  /** Codec for request/response bodies. Defaults to `@cratestack/cbor`'s
   *  native codec (issue #746). */
  codec?: CratestackRpcCodec;
  /** Composable interceptor chain (issue #182) — logging, retry,
   *  auth-refresh, batching, etc. Runs in array order, each link
   *  wrapping the next, terminating in the real network call. Omitted
   *  or empty is a true no-op: requests are byte-identical to not
   *  having this option at all. Applies to `call()`/`batch()` only —
   *  `stream()` uses the separate `streamLinks` chain below. */
  links?: RpcLink[];
  /** Composable interceptor chain for `stream()` (issue #277) — same
   *  ordering contract as `links`, but frame-shaped instead of
   *  `Response`-shaped (see `./links`'s `RpcStreamLink` doc comment for
   *  why). Omitted or empty is a true no-op. */
  streamLinks?: RpcStreamLink[];
  /** Opt in to compact wire keys: schema-declared fields travel as integer
   *  keys. Default `false`, which leaves the wire byte-identical to a client
   *  without the option. The request body goes compact only after the op has
   *  answered compact once, so an older server is never sent a body it cannot
   *  read. Needs a `@cratestack/cbor` that exports `createCompactKeys`;
   *  without one the option is silently inert. Batch frames and error bodies
   *  stay named. */
  compactKeys?: boolean;
}

export interface CratestackRpcCallOptions {
  headers?: HeadersInit;
  signal?: AbortSignal;
  /** Per-call idempotency key — propagated to the server as the
   *  `Idempotency-Key` HTTP header on unary calls. */
  idempotencyKey?: string;
}

/** Wire shape of a single batch request frame. Mirrors the server-side
 *  `cratestack_core::rpc::RpcRequest`. */
export interface RpcRequest<I = JsonValue> {
  id: number;
  op: string;
  input: I;
  idem?: string;
}

/** Wire shape of a single batch response frame. Mirrors the server-side
 *  `cratestack_core::rpc::RpcResponseFrame`. */
export interface RpcResponseFrame<O = JsonValue> {
  id: number;
  output?: O;
  error?: RpcErrorBody;
}

/** Wire shape of an RPC error body. Mirrors the server-side
 *  `cratestack_core::rpc::RpcErrorBody`. Members beyond these three (an
 *  `AuthProvider` refusal's) stay on the decoded object; read them typed
 *  through `CratestackRpcError.extra`. */
export interface RpcErrorBody {
  code: RpcErrorCode | string;
  message: string;
  details?: unknown;
}

/** Stable gRPC-style error codes the server emits. Open string union
 *  so a future server-side code lands without breaking compilation. */
export type RpcErrorCode =
  | "invalid_argument"
  | "unauthenticated"
  | "permission_denied"
  | "not_found"
  | "conflict"
  /** An `@isolation` procedure's transaction was rolled back after
   *  repeated concurrent-update conflicts. Nothing was committed; sending
   *  the same call again (even under the same `Idempotency-Key`) is
   *  expected to succeed. Unlike `conflict`, which a retry repeats. */
  | "aborted"
  | "failed_precondition"
  | "resource_exhausted"
  | "unavailable"
  | "deadline_exceeded"
  | "canceled"
  | "internal";

const RESERVED_ERROR_MEMBERS: ReadonlySet<string> = new Set(["code", "message", "details"]);

/** The members of a decoded error body beyond `code`, `message` and
 *  `details`: what an `AuthProvider` refusal adds (cratestack#1208), such
 *  as `{ error: "attestation_expired" }`. Every member is kept, as decoded;
 *  empty when `body` is not an object. */
function extraErrorMembers(body: unknown): Readonly<Record<string, unknown>> {
  const extra: Record<string, unknown> = {};
  if (typeof body === "object" && body !== null && !Array.isArray(body)) {
    for (const [name, value] of Object.entries(body)) {
      if (!RESERVED_ERROR_MEMBERS.has(name)) {
        extra[name] = value;
      }
    }
  }
  return Object.freeze(extra);
}

/** The answer's `WWW-Authenticate` value, raw and unparsed (cratestack#1243);
 *  empty when there is none. `Headers` joins two challenge lines with `, `,
 *  so they arrive as one entry holding both. */
function challengesOf(headers: Headers | undefined): readonly string[] {
  const value = headers?.get("www-authenticate");
  return Object.freeze(value ? [value] : []);
}

/** The extra member `error` of a step-up refusal (RFC 9470, cratestack#1244). */
export const INSUFFICIENT_USER_AUTHENTICATION = "insufficient_user_authentication";

/** What a step-up refusal asks for (cratestack#1244): an operation that
 *  requires a fresher or stronger authentication than the caller presented.
 *  Each requirement is present only when the refused operation declares it. */
export interface StepUpRequired {
  /** The longest time, in seconds, since the caller last authenticated. */
  readonly maxAge: number | undefined;
  /** The authentication context classes the operation accepts. */
  readonly acrValues: readonly string[];
  /** The authentication methods the operation requires. */
  readonly amr: readonly string[];
  /** Which requirements the caller failed: a subset of `"max_age"`, `"acr"`
   *  and `"amr"`. */
  readonly unmet: readonly string[];
}

/** Reads a step-up refusal once the transport's own test (`refused`: a 401,
 *  or `unauthenticated`) passed: `undefined` unless the extra member `error`
 *  is `insufficient_user_authentication`. Never throws: a missing or
 *  mistyped field reads as absent or empty. */
function readStepUp(
  refused: boolean,
  details: unknown,
  extra: Readonly<Record<string, unknown>>,
): StepUpRequired | undefined {
  if (!refused || extra["error"] !== INSUFFICIENT_USER_AUTHENTICATION) {
    return undefined;
  }
  const map: Record<string, unknown> =
    typeof details === "object" && details !== null && !Array.isArray(details)
      ? (details as Record<string, unknown>)
      : {};
  const strings = (name: string): readonly string[] => {
    const value = map[name];
    return Object.freeze(
      Array.isArray(value) ? value.filter((item): item is string => typeof item === "string") : [],
    );
  };
  const raw = map["max_age"];
  const maxAge = typeof raw === "bigint" ? Number(raw) : raw;
  return Object.freeze({
    maxAge:
      typeof maxAge === "number" && Number.isSafeInteger(maxAge) && maxAge >= 0
        ? maxAge
        : undefined,
    acrValues: strings("acr_values"),
    amr: strings("amr"),
    unmet: strings("unmet"),
  });
}

/** Runs `call`; when it fails with a step-up refusal, hands the refusal to
 *  `reprove` and, when that resolves `true` (the user authenticated again),
 *  runs `call` **once** more and returns what it gives, even a second
 *  refusal. Never loops (cratestack#1244).
 *
 *  `reprove` resolves `false` when the user declined or the re-proof failed;
 *  the first refusal is then rethrown. Any other error, and one `reprove`
 *  itself throws, propagates as it is.
 *
 *  ```ts
 *  const receipt = await retryAfterStepUp(
 *    () => client.procedures.transfer(args),
 *    (stepUp) => session.reauthenticate({ maxAge: stepUp.maxAge }),
 *  );
 *  ``` */
export async function retryAfterStepUp<T>(
  call: () => Promise<T>,
  reprove: (stepUp: StepUpRequired) => Promise<boolean>,
): Promise<T> {
  try {
    return await call();
  } catch (error) {
    const stepUp = stepUpOf(error);
    if (stepUp === undefined || !(await reprove(stepUp))) {
      throw error;
    }
  }
  return call();
}

/** The response header a REST answer names an application's own error in (a
 *  server-side `DomainError`); its value is the error's code. A cross-origin
 *  browser reads it only when the server exposes it
 *  (`Access-Control-Expose-Headers: Cratestack-Domain-Error`). */
export const DOMAIN_ERROR_HEADER = "cratestack-domain-error";

/** An application's own error (a server-side `DomainError`): its HTTP
 *  status, its stable code, and its body exactly as the application wrote
 *  it. `body` is the text the server sent, never re-serialized: parse it by
 *  `contentType`. */
export interface CratestackDomainError {
  readonly status: number;
  readonly code: string;
  readonly contentType: string;
  readonly body: string;
}

/** The `domainError` member of a decoded error body, or `undefined` when
 *  there is none or it is malformed. Never throws. */
function domainMember(body: unknown): CratestackDomainError | undefined {
  if (typeof body !== "object" || body === null) {
    return undefined;
  }
  const member = (body as Record<string, unknown>)["domainError"];
  if (typeof member !== "object" || member === null) {
    return undefined;
  }
  const fields = member as Record<string, unknown>;
  const raw = fields["status"];
  const status = typeof raw === "bigint" ? Number(raw) : raw;
  const { code, contentType, body: text } = fields;
  if (
    typeof status !== "number" || !Number.isInteger(status) || status < 400 || status > 599 ||
    typeof code !== "string" || typeof contentType !== "string" || typeof text !== "string"
  ) {
    return undefined;
  }
  return Object.freeze({ status, code, contentType, body: text });
}

/** Thrown by `CratestackRpcRuntime` when a remote call fails. Carries
 *  the wire-shaped `RpcErrorBody` directly so callers can switch on
 *  `error.code` (`"not_found"`, `"unauthenticated"`, etc.).
 *
 *  An `AuthProvider` refusal keeps its fixed code (`unauthenticated` or
 *  `permission_denied`); what it adds is in `details`, `extra` (the body's
 *  other members, which `body` also keeps) and `challenges`. */
export class CratestackRpcError extends Error {
  readonly status: number;
  readonly code: RpcErrorCode | string;
  readonly details: unknown;
  readonly body: RpcErrorBody;
  readonly extra: Readonly<Record<string, unknown>>;
  /** The answer's headers; `undefined` when it had none of its own. */
  readonly headers: Headers | undefined;
  readonly challenges: readonly string[];
  /** The step-up refusal this answer is (cratestack#1244): code
   *  `unauthenticated` and the extra member `error` set to
   *  `insufficient_user_authentication`, read from `details`; `undefined`
   *  for any other error. */
  readonly stepUp: StepUpRequired | undefined;
  /** The application's own error this answer carries in its `domainError`
   *  member (a server-side `DomainError`); `undefined` for any other error. */
  readonly domain: CratestackDomainError | undefined;

  constructor(status: number, body: RpcErrorBody, headers?: Headers) {
    super(`RPC call failed with code ${body.code} (status ${status}): ${body.message}`);
    this.name = "CratestackRpcError";
    this.status = status;
    this.code = body.code;
    this.details = body.details;
    this.body = body;
    this.extra = extraErrorMembers(body);
    this.headers = headers;
    this.challenges = challengesOf(headers);
    this.stepUp = readStepUp(body.code === "unauthenticated", body.details, this.extra);
    this.domain = domainMember(body);
  }
}

/** The domain error of a {@link CratestackRpcError} or a
 *  {@link CratestackRpcStreamError} (its `domain`), or of a batch frame's
 *  `error` body; `undefined` for anything else. */
export function domainErrorOf(error: unknown): CratestackDomainError | undefined {
  if (error instanceof CratestackRpcError || error instanceof CratestackRpcStreamError) {
    return error.domain;
  }
  return error instanceof Error ? undefined : domainMember(error);
}

/** The step-up refusal of a {@link CratestackRpcError} (its `stepUp`), or of
 *  a batch frame's `error` body, which reads the same; `undefined` for
 *  anything else (cratestack#1244). */
export function stepUpOf(error: unknown): StepUpRequired | undefined {
  if (error instanceof CratestackRpcError) {
    return error.stepUp;
  }
  if (
    typeof error === "object" &&
    error !== null &&
    !(error instanceof Error) &&
    typeof (error as { code?: unknown }).code === "string"
  ) {
    const body = error as RpcErrorBody;
    return readStepUp(body.code === "unauthenticated", body.details, extraErrorMembers(body));
  }
  return undefined;
}

/** Transport-level error (network failure, malformed response,
 *  unsupported content-type). Distinct from {@link CratestackRpcError}
 *  which always means the server itself emitted a `RpcErrorBody`. */
export class CratestackRpcTransportError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "CratestackRpcTransportError";
  }
}

/** Thrown by `stream()` when the response ends in the CBOR-tagged
 *  mid-stream error sentinel (issue #281): a `@stream` procedure that
 *  failed partway through, after headers were already sent as `200`.
 *  Deliberately a separate class from {@link CratestackRpcError} rather
 *  than reusing it with a fabricated `status` — by the time a mid-stream
 *  error is observable, the real HTTP status has already been committed
 *  to the wire as `200`, so there is no honest status code to report. */
export class CratestackRpcStreamError extends Error {
  readonly code: RpcErrorCode | string;
  readonly details: unknown;
  readonly body: RpcErrorBody;
  readonly extra: Readonly<Record<string, unknown>>;
  /** As {@link CratestackRpcError.domain}. */
  readonly domain: CratestackDomainError | undefined;

  constructor(body: RpcErrorBody) {
    super(`RPC stream failed with code ${body.code}: ${body.message}`);
    this.name = "CratestackRpcStreamError";
    this.code = body.code;
    this.details = body.details;
    this.body = body;
    this.extra = extraErrorMembers(body);
    this.domain = domainMember(body);
  }
}

/** Media type for a genuinely-incremental sequence response (a
 *  `@stream` procedure negotiated over `Accept: application/cbor-seq` —
 *  see `cratestack-axum::transport::stream_sequence`). Exported so
 *  `./stream-terminal` can share this exact constant rather than a
 *  second copy of the literal. */
export const CBOR_SEQ_CONTENT_TYPE = "application/cbor-seq";

/** The chain's terminal link — performs the real network call. Always
 *  runs last regardless of what `links` declares; `reduceRight` wraps
 *  every declared link around this.
 *
 *  `encodeWireFields(request.input)` runs immediately before
 *  `codec.encode()` — the one place every unary AND batch request body
 *  reaches a codec, so this single call site covers a `batch()` payload's
 *  own per-frame `input` fields too (the encoder recurses through the
 *  frame array unconditionally). See that function's own doc comment
 *  (`models.ts.j2`) for why this runs for every codec, not just the
 *  native one. */
const terminalLink: RpcLinkNext = async (request) => {
  const url = request.kind === "batch" ? request.urls.batch() : request.urls.unary(request.opId);
  let headers = request.headers;
  let body = request.preparedBody ?? request.codec.encode(encodeWireFields(request.input));
  // Compact keys (`./compact`) are applied here, on a copy, and not to
  // `request.headers`: a batching link re-sends `request.headers` on
  // `/rpc/batch`, which is never compact.
  if (request.compact !== undefined && request.kind === "unary" && request.preparedBody === undefined) {
    headers = new Headers(headers);
    request.compact.applyHeaders(headers);
    body = request.compact.encodeBody(body);
  }
  const response = await request.fetchFn(url, {
    method: "POST",
    headers,
    body,
    signal: request.signal,
  });
  // An unsigned or signed `415` tells the compact layer the server does not
  // read integer keys for this op (sealing or not, the status is the same).
  if (!response.ok) {
    request.compact?.noteFailure(response.status);
  }
  return { response };
};

export class CratestackRpcRuntime {
  readonly origin: string;
  readonly basePath: string;
  readonly fetchFn: typeof fetch;
  // `@cratestack/cbor`'s `createCborCodec()` is async on every platform
  // (issue #746) — Node normalizes to async purely for call-site parity
  // with the browser build, whose WASM instantiation is genuinely async
  // (see `@cratestack/cbor`'s own `src/node.ts` doc comment). The
  // constructor stays synchronous regardless: `explicitCodec` captures an
  // eagerly-supplied `options.codec` (which needs no async resolution at
  // all), and `codecPromise` lazily memoizes the native codec the first
  // time it's actually needed, so `createCborCodec()` runs at most once
  // per runtime instance rather than once per request — see
  // `resolveCodec()` below for why a rejected attempt is NOT memoized.
  private readonly explicitCodec: CratestackRpcCodec | undefined;
  private codecPromise: Promise<CratestackRpcCodec> | undefined;
  readonly defaultHeaders: HeadersInit | (() => HeadersInit | Promise<HeadersInit>) | undefined;
  private readonly compact: RpcCompactSession | undefined;
  private readonly chain: RpcLinkNext;
  private readonly hasUnaryLinks: boolean;
  private readonly streamChain: RpcStreamLinkNext;

  constructor(origin: string, options: CratestackRpcClientOptions = {}) {
    this.origin = trimTrailingSlashes(origin);
    this.basePath = options.basePath ?? "/api";
    // `.bind(globalThis)` — see `rest-runtime.ts.j2`'s identical line
    // for why: some browsers' `fetch` throws `TypeError: Illegal
    // invocation` when invoked with a receiver other than the global
    // object, which storing the bare function on `this.fetchFn` does.
    this.fetchFn = options.fetch ?? fetch.bind(globalThis);
    this.explicitCodec = options.codec;
    this.defaultHeaders = options.headers;
    this.compact = options.compactKeys === true ? new RpcCompactSession(KEY_TABLES) : undefined;
    // Empty `links`/`streamLinks` collapses `reduceRight` to the
    // terminal link unchanged — byte-identical request as before either
    // option existed.
    this.hasUnaryLinks = (options.links?.length ?? 0) > 0;
    this.chain = (options.links ?? []).reduceRight<RpcLinkNext>(
      (next, link) => (request) => link(request, next),
      terminalLink,
    );
    this.streamChain = (options.streamLinks ?? []).reduceRight<RpcStreamLinkNext>(
      (next, link) => (request) => link(request, next),
      terminalStreamLink,
    );
  }
  /** Resolves the runtime's codec, awaited right after `buildHeaders()`
   *  at every already-`async` call site (issue #746) — that ordering
   *  (headers first, codec second) is deliberate: it is the order the
   *  runtime had before the native codec existed, so a user's
   *  `options.headers` callback fires at the same point whichever codec
   *  is in use. An
   *  explicit `options.codec` always wins and needs no async resolution (it
   *  is used exactly as given: `terminalLink` still converts a `bigint` or
   *  `Decimal` for every request it builds, but a custom codec that other
   *  code calls directly has to cope with those itself); otherwise `@cratestack/cbor`'s `createCborCodec()` is invoked and
   *  memoized on first use, never more than once per runtime instance.
   *
   *  Only a *successful* resolution is memoized — mirrors
   *  `@cratestack/cbor-web`'s own `ensureInitialized()`
   *  (`packages/cratestack-cbor-web/src/index.ts`), whose doc comment
   *  explains why: plain `??=` never re-evaluates for a settled
   *  *rejected* promise, so a transient failure (e.g. a missing/
   *  misconfigured WASM asset, or a napi load failure) would otherwise
   *  brick every later call on this runtime instance, replaying the same
   *  rejection forever instead of giving the next call a fresh retry. */
  private resolveCodec(): Promise<CratestackRpcCodec> {
    if (this.explicitCodec !== undefined) {
      return Promise.resolve(this.explicitCodec);
    }
    // Assigned through a local so TypeScript's narrowing of the
    // just-created (never-undefined) promise survives the return —
    // narrowing a mutable `this.` property does not survive across the
    // `this.codecPromise = ...` assignment above it, which otherwise
    // widens this method's return type to `Promise<CratestackRpcCodec> |
    // undefined`. The retry-on-rejection behavior is unchanged: the
    // `.catch()` below still clears `this.codecPromise` so the next call
    // gets a fresh `createCborCodec()` attempt.
    //
    // `.then(withWireEncoding)` sits AFTER the `.catch`, so a rejection
    // still clears `codecPromise` and still skips the wrapper.
    const pending =
      this.codecPromise ??
      (this.codecPromise = createCborCodec().catch((error: unknown) => {
        this.codecPromise = undefined;
        throw error;
      }).then(withWireEncoding));
    return pending;
  }

  /** Prepare a keyed unary call for caller-owned durable storage. */
  async prepare<I>(op: string, input: I, options: CratestackRpcCallOptions = {}): Promise<PreparedCall> {
    if (this.hasUnaryLinks) throw new Error("prepared calls cannot use custom unary links");
    const target = new URL(this.linkUrls().unary(op));
    if (target.username || target.password) throw new Error("prepared URL must not contain userinfo");
    const contract = OP_CONTRACTS[op];
    if (contract === undefined || op === "batch") throw new Error("unknown prepared operation");
    const headers = await this.buildHeaders(options.headers);
    const headerKey = headers.get("Idempotency-Key");
    if (headerKey && options.idempotencyKey && headerKey !== options.idempotencyKey) throw new Error("conflicting idempotency keys");
    const key = options.idempotencyKey ?? headerKey;
    if (!key) throw new Error("prepare requires an idempotency key");
    const codec = await this.resolveCodec();
    if (codec.contentType !== "application/json" && codec.contentType !== "application/cbor") throw new Error("unsupported prepared codec");
    headers.set("Accept", codec.contentType);
    headers.set("Content-Type", codec.contentType);
    headers.set("Idempotency-Key", key);
    let body = codec.encode(encodeWireFields(input ?? null));
    const compact = await this.compact?.begin(op, codec, "unary", key);
    if (compact !== undefined) {
      compact.applyHeaders(headers);
      body = compact.encodeBody(body);
    }
    const bytes = typeof body === "string" ? new TextEncoder().encode(body) :
      body instanceof Uint8Array ? body : body instanceof ArrayBuffer ? new Uint8Array(body) : undefined;
    if (bytes === undefined || bytes.length > 8 * 1024 * 1024) throw new Error("invalid prepared body");
    let binary = "";
    for (const byte of bytes) binary += String.fromCharCode(byte);
    for (const name of [...headers.keys()]) if (!["idempotency-key", "if-match", "accept", "content-type", "cratestack-contract"].includes(name)) headers.delete(name);
    const prepared: PreparedCall = { version: 1, op, url: target.toString(), contract, keyTables: KEY_TABLES, codec: codec.contentType, headers: [...headers], bodyBase64: btoa(binary) };
    if (new TextEncoder().encode(JSON.stringify(prepared)).length > 16 * 1024 * 1024) throw new Error("prepared call too large");
    return prepared;
  }

  async executePrepared<O>(prepared: PreparedCall, signal?: AbortSignal): Promise<O> {
    if (this.hasUnaryLinks) throw new Error("prepared calls cannot use custom unary links");
    const serialized = JSON.stringify(prepared);
    if (new TextEncoder().encode(serialized).length > 16 * 1024 * 1024) throw new Error("prepared call too large");
    prepared = JSON.parse(serialized) as PreparedCall;
    if (Object.keys(prepared).sort().join(",") !== "bodyBase64,codec,contract,headers,keyTables,op,url,version" || prepared.version !== 1 ||
      prepared.url !== this.linkUrls().unary(prepared.op) ||
      typeof prepared.op !== "string" || prepared.op === "batch" || typeof prepared.contract !== "string" || prepared.contract !== OP_CONTRACTS[prepared.op] ||
      prepared.keyTables !== KEY_TABLES || !Array.isArray(prepared.headers) || typeof prepared.bodyBase64 !== "string") {
      throw new Error("invalid or incompatible prepared call");
    }
    const target = new URL(prepared.url);
    if (target.username || target.password) throw new Error("prepared URL must not contain userinfo");
    const names = new Set<string>();
    for (const pair of prepared.headers) {
      if (!Array.isArray(pair) || pair.length !== 2 || typeof pair[0] !== "string" || typeof pair[1] !== "string") throw new Error("invalid prepared header");
      const name = pair[0].toLowerCase();
      if (names.has(name) || !["idempotency-key", "if-match", "accept", "content-type", "cratestack-contract"].includes(name) || new TextEncoder().encode(pair[1]).length > 8192) throw new Error("invalid prepared header");
      names.add(name);
    }
    if (names.size > 5) throw new Error("invalid prepared headers");
    const codec = await this.resolveCodec();
    if (codec.contentType !== prepared.codec || (prepared.codec !== "application/json" && prepared.codec !== "application/cbor")) throw new Error("incompatible prepared codec");
    const bytes = Uint8Array.from(atob(prepared.bodyBase64), (char) => char.charCodeAt(0));
    if (bytes.length > 8 * 1024 * 1024 || btoa(Array.from(bytes, (byte) => String.fromCharCode(byte)).join("")) !== prepared.bodyBase64) throw new Error("invalid prepared body");
    if (prepared.codec === "application/json") JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(bytes));
    else if (skipItem(bytes, 0) !== bytes.length) throw new Error("invalid prepared CBOR");
    const saved = new Headers(prepared.headers);
    const idempotencyKey = saved.get("Idempotency-Key");
    if (!idempotencyKey) throw new Error("invalid prepared key");
    const headers = await this.buildHeaders();
    for (const name of ["idempotency-key", "if-match", "accept", "content-type", "cratestack-contract"]) headers.delete(name);
    for (const [name, value] of saved) headers.set(name, value);
    const compact = await this.compact?.begin(prepared.op, codec, "unary", idempotencyKey);
    if (headers.has("Cratestack-Contract") && compact === undefined) throw new Error("compact decoder unavailable");
    const expected = new Headers();
    if (compact !== undefined) compact.applyHeaders(expected);
    const contentType = saved.get("content-type");
    if (saved.get("accept") !== (compact ? expected.get("accept") : codec.contentType) ||
        saved.get("cratestack-contract") !== expected.get("cratestack-contract") ||
        (contentType !== codec.contentType && contentType !== `application/vnd.cratestack.compact+${codec.contentType.split("/")[1]}`) ||
        (contentType !== codec.contentType && compact === undefined)) throw new Error("invalid prepared media or selector");

    const { response } = await terminalLink({ kind: "unary", opId: prepared.op, input: null, headers, signal: signal ?? null,
      idempotencyKey, codec, ...(compact !== undefined ? { compact } : {}),
      preparedBody: bytes as Uint8Array<ArrayBuffer>,
      fetchFn: this.fetchFn, urls: this.linkUrls() });
    return (await this.readUnaryResponse(response, compact)) as O;
  }

  /** POST /rpc/{op_id} — unary call. */
  async call<I, O>(opId: string, input: I, options: CratestackRpcCallOptions = {}): Promise<O> {
    const headers = await this.buildHeaders(options.headers);
    const codec = await this.resolveCodec();
    headers.set("Accept", codec.contentType);
    headers.set("Content-Type", codec.contentType);
    const headerKey = headers.get("Idempotency-Key");
    if (headerKey && options.idempotencyKey && headerKey !== options.idempotencyKey) throw new Error("conflicting idempotency keys");
    const idempotencyKey = options.idempotencyKey ?? headerKey ?? undefined;
    if (idempotencyKey !== undefined) headers.set("Idempotency-Key", idempotencyKey);

    const compact = await this.compact?.begin(opId, codec, "unary", idempotencyKey);
    const { response } = await this.chain({
      kind: "unary",
      opId,
      input: input ?? null,
      headers,
      signal: options.signal ?? null,
      ...(idempotencyKey !== undefined ? { idempotencyKey } : {}),
      codec,
      ...(compact !== undefined ? { compact } : {}),
      fetchFn: this.fetchFn,
      urls: this.linkUrls(),
    });

    return (await this.readUnaryResponse(response, compact)) as O;
  }

  /** POST /rpc/batch — batched calls. Per-frame errors do not poison
   *  the batch; each `RpcResponseFrame` reports its own success or
   *  failure. */
  async batch<O = JsonValue>(
    requests: RpcRequest[],
    options: CratestackRpcCallOptions = {},
  ): Promise<RpcResponseFrame<O>[]> {
    const headers = await this.buildHeaders(options.headers);
    const codec = await this.resolveCodec();
    headers.set("Accept", codec.contentType);
    headers.set("Content-Type", codec.contentType);

    const { response } = await this.chain({
      kind: "batch",
      opId: "batch",
      input: requests,
      headers,
      signal: options.signal ?? null,
      codec,
      fetchFn: this.fetchFn,
      urls: this.linkUrls(),
    });

    return (await this.readUnaryResponse(response)) as RpcResponseFrame<O>[];
  }

  /** POST /rpc/batch as `application/cbor-seq` (cratestack#1000): each
   *  request goes up as one CBOR item, the server dispatches it as it
   *  arrives, and each `RpcResponseFrame` is yielded as it is answered.
   *  Per-frame errors do not poison the batch. An error that ends the
   *  stream (more than 1000 frames, a body over the size limit, a
   *  malformed body) throws {@link CratestackRpcStreamError} after the
   *  frames answered before it. Needs the CBOR codec; it does not run
   *  through `links` (a link sees a buffered `batch()`), and is signed, if
   *  at all, against an empty body. */
  async *batchSeq<O = JsonValue>(
    requests: RpcRequest[],
    options: CratestackRpcCallOptions = {},
  ): AsyncIterable<RpcResponseFrame<O>> {
    const headers = await this.buildHeaders(options.headers);
    const codec = await this.resolveCodec();
    yield* postBatchSeq({
      url: this.url("/rpc/batch"),
      headers,
      codec,
      requests,
      signal: options.signal ?? null,
      fetchFn: this.fetchFn,
    }) as AsyncIterable<RpcResponseFrame<O>>;
  }

  /** POST /rpc/{op_id} — sequence-returning call. Runs through the
   *  `streamLinks` chain (issue #277), terminating in a real fetch. When
   *  the server picks the configured codec, the body is a single array
   *  of `O` decoded and yielded in one go (byte-identical to this
   *  method's pre-#277 behavior). When the server picks
   *  `application/cbor-seq` (a genuinely-streaming `@stream` procedure),
   *  items are decoded and yielded incrementally as the boundary
   *  scanner finds each one — never after buffering the whole body. A
   *  response ending in the mid-stream error sentinel (issue #281)
   *  throws {@link CratestackRpcStreamError} instead of yielding a final
   *  `O` — the stream ends there either way. */
  async *stream<O>(
    opId: string,
    input: unknown,
    options: CratestackRpcCallOptions = {},
  ): AsyncIterable<O> {
    const headers = await this.buildHeaders(options.headers);
    const codec = await this.resolveCodec();
    headers.set("Accept", `${CBOR_SEQ_CONTENT_TYPE}, ${codec.contentType}`);
    headers.set("Content-Type", codec.contentType);

    const compact = await this.compact?.begin(opId, codec, "stream");
    for await (const frame of this.streamChain({
      opId,
      input: input ?? null,
      headers,
      signal: options.signal ?? null,
      codec,
      ...(compact !== undefined ? { compact } : {}),
      fetchFn: this.fetchFn,
      url: this.url(`/rpc/${encodeURIComponent(opId)}`),
    })) {
      if (frame.kind === "error") {
        throw new CratestackRpcStreamError(frame.error);
      }
      yield frame.output as O;
    }
  }

  private async readUnaryResponse(response: Response, compact?: RpcCompactCall): Promise<unknown> {
    const codec = await this.resolveCodec();
    if (response.ok) {
      if (response.status === 204) {
        return undefined;
      }
      const bytes = new Uint8Array(await response.arrayBuffer());
      if (
        compact !== undefined &&
        matchesContentType(response.headers.get("Content-Type") ?? "", compact.responseType)
      ) {
        return codec.decode(compact.decodeResponse(bytes));
      }
      return codec.decode(bytes);
    }

    throw new CratestackRpcError(
      response.status,
      await readErrorBody(response, codec),
      response.headers,
    );
  }

  private async buildHeaders(extra?: HeadersInit): Promise<Headers> {
    const headers = new Headers(await resolveHeaders(this.defaultHeaders));
    if (SCHEMA_SHA256 !== "") {
      headers.set(SCHEMA_SHA_HEADER, SCHEMA_SHA256);
    }
    for (const [key, value] of new Headers(extra)) {
      headers.set(key, value);
    }
    return headers;
  }

  private url(path: string): string {
    const normalizedBase = trimTrailingSlashes(this.basePath);
    const normalizedPath = path.startsWith("/") ? path : `/${path}`;
    return new URL(`${normalizedBase}${normalizedPath}`, `${this.origin}/`).toString();
  }

  private linkUrls(): RpcLinkRequest["urls"] {
    return {
      unary: (opId: string) => this.url(`/rpc/${encodeURIComponent(opId)}`),
      batch: () => this.url("/rpc/batch"),
    };
  }
}

// Compares against the media type only (ignores `; charset=...` etc.) so
// e.g. a `codec.contentType` of `"application/cbor"` doesn't accidentally
// match an `"application/cbor-seq"` response — `includes()` would.
// Exported so `./stream-terminal` shares this exact check rather than a
// second, potentially-drifting copy of it.
export function matchesContentType(header: string, expected: string): boolean {
  const mediaType = header.split(";", 1)[0]?.trim() ?? "";
  return mediaType === expected;
}

async function resolveHeaders(
  headers: HeadersInit | (() => HeadersInit | Promise<HeadersInit>) | undefined,
): Promise<HeadersInit | undefined> {
  if (typeof headers === "function") {
    return headers();
  }
  return headers;
}

/** Best-effort decode of a non-2xx response body as `RpcErrorBody`.
 *  Exported so `./stream-terminal`'s terminal stream link reuses the
 *  exact same fallback behavior `call()`/`batch()` already have for a
 *  malformed/empty/undecodable error body, rather than a second copy. */
export async function readErrorBody(response: Response, codec: CratestackRpcCodec): Promise<RpcErrorBody> {
  const bytes = new Uint8Array(await response.arrayBuffer().catch(() => new ArrayBuffer(0)));
  if (bytes.length === 0) {
    return { code: "internal", message: `RPC call returned status ${response.status}` };
  }
  try {
    const parsed = codec.decode(bytes) as RpcErrorBody;
    if (typeof parsed === "object" && parsed !== null && typeof parsed.code === "string") {
      return parsed;
    }
    return {
      code: "internal",
      message: `RPC call returned status ${response.status} with an unrecognized error body`,
    };
  } catch {
    return {
      code: "internal",
      message: `RPC call returned status ${response.status} with an undecodable error body`,
    };
  }
}

function trimTrailingSlashes(value: string): string {
  let end = value.length;
  while (end > 0 && value.charCodeAt(end - 1) === 47) {
    end--;
  }
  return value.slice(0, end);
}