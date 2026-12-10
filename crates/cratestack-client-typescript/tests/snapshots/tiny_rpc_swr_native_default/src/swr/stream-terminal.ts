// The `streamLinks` chain's terminal link (issue #277) — performs the
// real network call for `CratestackRpcRuntime.stream()` and turns the
// response into an `AsyncIterable<RpcStreamFrame>`. Always runs last
// regardless of what `streamLinks` declares; split out of `./runtime`
// to keep that file from growing past its already-over-budget size —
// see that file's own `terminalLink` for the `call()`/`batch()`
// equivalent this mirrors.
//
// A non-2xx response throws `CratestackRpcError` directly (same as
// `call()`/`batch()`, and same as `stream()` did before issue #277)
// rather than yielding an error frame — `RpcStreamFrame`'s `"error"`
// kind is specifically the *mid-stream* sentinel (issue #281), which
// can only ever happen after a `200` was already sent; an outright
// failed request is an ordinary HTTP-level error.

import {
  CBOR_SEQ_CONTENT_TYPE,
  CratestackRpcError,
  CratestackRpcStreamError,
  CratestackRpcTransportError,
  matchesContentType,
  readErrorBody,
} from "./runtime.js";
import type { CratestackRpcCodec, RpcRequest, RpcResponseFrame } from "./runtime.js";
import type { RpcStreamLinkNext } from "./links.js";
import { CborSeqBoundaryScanner, classifyCborSeqItem } from "./cbor-seq.js";
import { COMPACT_CBOR_SEQ_CONTENT_TYPE } from "./compact.js";
import { encodeWireFields } from "../models.js";

// `encodeWireFields(request.input)` runs immediately before
// `codec.encode()` — the `stream()` counterpart of `./runtime.js`'s
// `terminalLink` doing the same for `call()`/`batch()`. See
// `encodeWireFields`'s own doc comment (`models.ts.j2`) for why.
export const terminalStreamLink: RpcStreamLinkNext = async function* (request) {
  let headers = request.headers;
  let body = request.codec.encode(encodeWireFields(request.input));
  if (request.compact !== undefined) {
    headers = new Headers(headers);
    request.compact.applyHeaders(headers);
    body = request.compact.encodeBody(body);
  }
  const response = await request.fetchFn(request.url, {
    method: "POST",
    headers,
    body,
    signal: request.signal,
  });

  if (!response.ok) {
    throw new CratestackRpcError(
      response.status,
      await readErrorBody(response, request.codec),
      response.headers,
    );
  }

  const contentType = response.headers.get("Content-Type") ?? "";
  if (matchesContentType(contentType, request.codec.contentType)) {
    // Server picked the configured codec — body is a single array of
    // `O`, byte-identical to `stream()`'s pre-#277 buffered behavior.
    const bytes = new Uint8Array(await response.arrayBuffer());
    if (bytes.length === 0) {
      return;
    }
    const items = request.codec.decode(bytes) as unknown[];
    for (const item of items) {
      yield { kind: "output", output: item };
    }
    return;
  }

  // A compact sequence is read like a plain one, each item transcoded first.
  const compactSeq =
    request.compact !== undefined && matchesContentType(contentType, COMPACT_CBOR_SEQ_CONTENT_TYPE);
  if (
    !(compactSeq || matchesContentType(contentType, CBOR_SEQ_CONTENT_TYPE)) ||
    response.body === null
  ) {
    throw new CratestackRpcTransportError(
      `streaming response had unsupported Content-Type "${contentType}"`,
    );
  }

  const scanner = new CborSeqBoundaryScanner();
  const reader = response.body.getReader();
  try {
    for (;;) {
      let chunk: ReadableStreamReadResult<Uint8Array>;
      try {
        chunk = await reader.read();
      } catch (error) {
        throw new CratestackRpcTransportError(
          `network error while reading ${CBOR_SEQ_CONTENT_TYPE} stream: ${(error as Error).message}`,
        );
      }
      if (chunk.done) {
        break;
      }
      let items: Uint8Array[];
      try {
        items = scanner.feedChunk(chunk.value);
      } catch (error) {
        throw new CratestackRpcTransportError(
          `malformed ${CBOR_SEQ_CONTENT_TYPE} response: ${(error as Error).message}`,
        );
      }
      for (const itemBytes of items) {
        const compact = compactSeq ? request.compact : undefined;
        const frame = classifyCborSeqItem(
          itemBytes,
          request.codec,
          compact === undefined ? undefined : (item) => compact.decodeResponse(item),
        );
        yield frame;
        if (frame.kind === "error") {
          // The sentinel is always the last item (rpc-transport.md
          // §3.3) — stop reading rather than polling a body that has
          // nothing more to say, regardless of what a buggy server
          // might send after it.
          return;
        }
      }
    }
    if (scanner.pendingLength > 0) {
      throw new CratestackRpcTransportError(
        `${CBOR_SEQ_CONTENT_TYPE} response ended with ${scanner.pendingLength} bytes buffered ` +
          "(truncated final item — the connection likely dropped mid-stream)",
      );
    }
  } finally {
    reader.releaseLock();
  }
};

/** `POST /rpc/batch` with an `application/cbor-seq` body (cratestack#1000):
 *  one CBOR `RpcRequest` per item, answered one `RpcResponseFrame` per item
 *  as the server produces them. Needs the CBOR codec (a cbor-seq body is
 *  CBOR items). A non-2xx answer throws {@link CratestackRpcError}; an
 *  in-band error item (the item or byte limit, a malformed body) throws
 *  {@link CratestackRpcStreamError} after the frames answered before it,
 *  which stand. The request is signed, if at all, against an empty body: the
 *  server authenticates before the body arrives. */
export async function* postBatchSeq(request: {
  url: string;
  headers: Headers;
  codec: CratestackRpcCodec;
  requests: RpcRequest[];
  signal: AbortSignal | null;
  fetchFn: typeof fetch;
}): AsyncIterable<RpcResponseFrame> {
  if (request.codec.contentType !== "application/cbor") {
    throw new CratestackRpcTransportError(
      `a ${CBOR_SEQ_CONTENT_TYPE} batch needs the CBOR codec, not ${request.codec.contentType}`,
    );
  }
  const parts = request.requests.map((frame) => {
    const part = request.codec.encode(encodeWireFields(frame));
    if (!(part instanceof Uint8Array)) {
      throw new CratestackRpcTransportError("the CBOR codec did not encode a frame to bytes");
    }
    return part;
  });
  const body = new Uint8Array(parts.reduce((total, part) => total + part.length, 0));
  let at = 0;
  for (const part of parts) {
    body.set(part, at);
    at += part.length;
  }
  const headers = new Headers(request.headers);
  headers.set("Content-Type", CBOR_SEQ_CONTENT_TYPE);
  headers.set("Accept", CBOR_SEQ_CONTENT_TYPE);
  const response = await request.fetchFn(request.url, {
    method: "POST",
    headers,
    body,
    signal: request.signal,
  });
  if (!response.ok) {
    throw new CratestackRpcError(
      response.status,
      await readErrorBody(response, request.codec),
      response.headers,
    );
  }
  const contentType = response.headers.get("Content-Type") ?? "";
  if (!matchesContentType(contentType, CBOR_SEQ_CONTENT_TYPE) || response.body === null) {
    throw new CratestackRpcTransportError(
      `batch response had unsupported Content-Type "${contentType}"`,
    );
  }
  const scanner = new CborSeqBoundaryScanner();
  const reader = response.body.getReader();
  try {
    for (;;) {
      const chunk = await reader.read().catch((error: Error) => {
        throw new CratestackRpcTransportError(
          `network error while reading ${CBOR_SEQ_CONTENT_TYPE} batch response: ${error.message}`,
        );
      });
      if (chunk.done) {
        break;
      }
      let items: Uint8Array[];
      try {
        items = scanner.feedChunk(chunk.value);
      } catch (error) {
        throw new CratestackRpcTransportError(
          `malformed ${CBOR_SEQ_CONTENT_TYPE} batch response: ${(error as Error).message}`,
        );
      }
      for (const itemBytes of items) {
        const frame = classifyCborSeqItem<RpcResponseFrame>(itemBytes, request.codec);
        if (frame.kind === "error") {
          throw new CratestackRpcStreamError(frame.error);
        }
        yield frame.output;
      }
    }
    if (scanner.pendingLength > 0) {
      throw new CratestackRpcTransportError(
        `${CBOR_SEQ_CONTENT_TYPE} batch response ended with ${scanner.pendingLength} bytes buffered ` +
          "(truncated final item)",
      );
    }
  } finally {
    reader.releaseLock();
  }
}