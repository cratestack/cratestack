// A signed subscription open (ADR 0006, cratestack#1378): the open is sealed
// like any call, and the stream that answers carries plain frames, labelled
// `Cratestack-Frames: unsigned`. The generated client's subscription readers
// send the open through the `fetch` this builds; they never see a seal.
//
// RPC only: the open is a `POST` with the input as its CBOR body. A REST open
// would be a `GET` with a body, which `fetch` refuses (cratestack#1407), so a
// REST route is a `misuse` before any `fetch`. Only a subscription the schema
// marks `@frames(unsigned)` can be opened this way; the generated client
// checks the mark, the server checks it again.
//
// The frames are hints, not evidence. A response is accepted as the stream only
// when it carries the marker exactly once and the stream type that was asked
// for; a plain `200` a proxy forged, or one that lost its marker, is refused
// with {@link UnsignedFramesRefused}. Every refusal the server sends is
// sealed, and is opened and returned as the response it is.
import { CBOR_SEQ_MEDIA_TYPE, COSE_SEQ_MEDIA_TYPE, CoseFailure } from "@cratestack/ts-types";
import type { CoseClientSource, OpContracts } from "./sealed.js";
import { hexBytes, pick } from "./sealed.js";
import { verifiedStream } from "./sealed-chain.js";
import { mediaTypeOf, openAnswer, sealRequest } from "./sealed-request.js";
import { SealRequired } from "./sealed-required.js";

const FRAMES_HEADER = "cratestack-frames";
/** Set on the response the sealer returns for a refusal that was NOT sealed. A registered symbol,
 *  so the generated reader (which cannot import this package) finds it, and never a header, so
 *  nothing on the wire can forge or clear it. */
export const UNSIGNED_REFUSAL = Symbol.for("cratestack.unsignedRefusal");
const STREAMS = ["application/cbor-seq", "text/event-stream"];

/** The answer to a signed subscription open was not the unsigned stream that
 *  was asked for: it lacks `Cratestack-Frames: unsigned` (exactly once), or its
 *  `Content-Type` is not the stream type requested. Its body was not read as
 *  frames. A {@link CoseFailure} with code `rejected`. */
export class UnsignedFramesRefused extends CoseFailure {
  constructor() {
    super("rejected", "the answer is not the unsigned stream that was asked for");
    this.name = "UnsignedFramesRefused";
  }
}

/** The subscription op an open is for: the generated client's target. */
export interface SealedOpenTarget {
  readonly opId: string;
  readonly ssePath: string;
}

/** What the generated runtime's `subscriptions.seal` option takes. */
export interface SealedSubscriptions {
  /**
   * A `fetch` that seals the open of `target` and sends it through
   * `underlying`. Throws a {@link CoseFailure} `misuse` for a REST route, and a
   * {@link SealRequired} when `cose` declines the op or it has no contract:
   * a subscription that was meant to be sealed is never opened in plain.
   */
  fetchFor(target: SealedOpenTarget, underlying: typeof fetch): typeof fetch;
  /**
   * As `fetchFor`, for a subscription the schema does not mark `@frames(unsigned)`: the open
   * asks for `application/vnd.cratestack.cose-seq+cbor-seq` (cratestack#1020), and the `Response`
   * the returned `fetch` resolves to carries the stream's items as plain `application/cbor-seq`,
   * each released only after the checkpoint that covers it verified (`verifiedStream`, the Rust
   * verifier). A stream that does not verify, or ends without its terminal checkpoint, errors its
   * body with a {@link CoseFailure} `rejected`. Throws `misuse` for a Mac0 client (a Mac0 holder
   * could forge the chain), as for a REST route, before anything is sent. An answer that is not
   * the signed stream, a downgrade to plain frames included, rejects.
   */
  chainFetchFor(target: SealedOpenTarget, underlying: typeof fetch): typeof fetch;
}

/**
 * Seals the opens of a generated RPC client's subscriptions.
 *
 * ```ts
 * import { createCoseClient, createSealedSubscriptions } from "@cratestack/cbor/cose";
 * import { CratestackRpcRuntime, OP_CONTRACTS } from "./runtime";
 *
 * const runtime = new CratestackRpcRuntime(origin, {
 *   subscriptions: { seal: createSealedSubscriptions({ cose, contracts: OP_CONTRACTS }) },
 * });
 * ```
 */
export function createSealedSubscriptions(options: {
  cose: CoseClientSource;
  contracts: OpContracts;
}): SealedSubscriptions {
  return {
    fetchFor: (target, underlying) => sealedOpen(options, target, underlying, false),
    chainFetchFor: (target, underlying) => sealedOpen(options, target, underlying, true),
  };
}

function sealedOpen(
  options: { cose: CoseClientSource; contracts: OpContracts },
  target: SealedOpenTarget,
  underlying: typeof fetch,
  chain: boolean,
): typeof fetch {
  if (target.ssePath !== `/rpc/subscribe/${target.opId}`) {
    throw new CoseFailure(
      "misuse",
      `a REST subscription cannot be opened sealed (fetch sends no body on a GET): use transport rpc for "${target.opId}"`,
    );
  }
  const cose = pick(options.cose, target.opId, "POST");
  const contract = options.contracts[target.opId];
  if (cose === undefined || contract === undefined) {
    throw new SealRequired(target.opId, contract === undefined ? "no-contract" : "declined");
  }
  if (chain && cose.mode !== "sign1") {
    // A Mac0 holder could forge the chain: it cannot verify one, so none is asked for.
    throw new CoseFailure(
      "misuse",
      "a signed subscription stream needs a COSE_Sign1 client, not Mac0",
    );
  }
  const route = {
    route: `subscribe/${target.opId}`,
    pathParams: [],
    contractSha: hexBytes(contract),
  };
  return (async (input: RequestInfo | URL, init: RequestInit = {}) => {
    const stream = mediaTypeOf(new Headers(init.headers).get("accept") ?? "");
    const asked = chain ? [CBOR_SEQ_MEDIA_TYPE] : STREAMS;
    if (!asked.includes(stream) || (init.method ?? "GET").toUpperCase() !== "POST") {
      throw new CoseFailure("misuse", "a signed subscription open is a POST asking for a stream");
    }
    // A chain is asked for with its own media type beside the seal's (`sealRequest` names it).
    const { url, sealed, headers, binding } = await sealRequest(
      cose,
      route,
      input,
      init,
      chain ? COSE_SEQ_MEDIA_TYPE : stream,
    );
    // A sealed open is never redirected: the seal binds this route, and a hop would send the
    // signed request to somewhere it was not signed for. `redirect: "error"` stops it in a
    // runtime that honours it; the `redirected` check below stops one that does not.
    const response = await underlying(url, {
      ...init,
      headers,
      body: sealed as BodyInit,
      redirect: "error",
    });
    if (response.redirected) {
      await response.body?.cancel().catch(() => undefined);
      throw new CoseFailure(
        "rejected",
        "a signed subscription open was redirected, which is never followed",
      );
    }
    const contentType = response.headers.get("content-type") ?? "";
    if (chain && response.ok && mediaTypeOf(contentType) === COSE_SEQ_MEDIA_TYPE) {
      // One `Content-Type`, exactly: a repeated header is not the stream asked for.
      if (contentType.includes(",")) {
        await response.body?.cancel().catch(() => undefined);
        throw new CoseFailure("rejected", "");
      }
      return verifiedStream(cose, response, binding, sealed);
    }
    if (mediaTypeOf(contentType) === mediaTypeOf(cose.mediaType)) {
      // A sealed answer is a refusal, opened; a sealed success is no stream.
      const answer = await openAnswer(cose, response, binding, sealed);
      if (answer.ok)
        throw new CoseFailure("rejected", "a subscription answered with a sealed success");
      return answer;
    }
    // An unsigned refusal is a hint, never the server's word: it is returned as a status with
    // no body, tagged, so the reader reports `unsigned_refusal` and never reads a code from it.
    if (!response.ok) {
      await response.body?.cancel().catch(() => undefined);
      const refusal = new Response(null, {
        status: response.status,
        statusText: response.statusText,
        headers: response.headers,
      });
      Object.defineProperty(refusal, UNSIGNED_REFUSAL, { value: true });
      return refusal;
    }
    if (chain) {
      // Anything but the signed stream is a downgrade, `Cratestack-Frames: unsigned` included.
      await response.body?.cancel().catch(() => undefined);
      throw new CoseFailure(
        "rejected",
        "a signed subscription was answered without a signature chain",
      );
    }
    if (response.headers.get(FRAMES_HEADER) !== "unsigned" || mediaTypeOf(contentType) !== stream) {
      await response.body?.cancel().catch(() => undefined);
      throw new UnsignedFramesRefused();
    }
    return response;
  }) as typeof fetch;
}
