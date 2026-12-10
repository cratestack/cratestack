// A signed subscription opened in chain mode at the `fetch` boundary (issue
// #1020, ADR 0006 section 6): the real Rust verifier (the native addon) judges a
// fake server's stream against the shared chain vectors. `chainFetchFor` must
// release items only after the checkpoint that covers them verified, end a bad
// or cut stream with a `CoseFailure`, refuse a Mac0 client before anything is
// sent, and never believe an answer that is not the signed stream.
//
// The vectors answer the unary request case, whose route is
// `model.Payment.create`; a subscription open is bound to `subscribe/<op>`, so
// the client under test seals the vector's request (the route is renamed on
// the way into the addon, and nowhere else).
import { existsSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import type { CoseClient } from "@cratestack/ts-types";
import { describe, expect, it } from "vitest";
import chain from "../../../crates/cratestack-cose/tests/vectors/chain.json" with { type: "json" };
import keys from "../../../crates/cratestack-cose/tests/vectors/keys.json" with { type: "json" };
import unary from "../../../crates/cratestack-cose/tests/vectors/unary.json" with { type: "json" };

const cborNodePkgDir = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "../node_modules/@cratestack/cbor-node",
);
const built =
  existsSync(path.join(cborNodePkgDir, "dist/cose.js")) &&
  existsSync(path.join(cborNodePkgDir, "native.mjs"));
if (!built) {
  console.warn("@cratestack/cbor-node isn't built — skipping the sealed-subscription-chain suite.");
}

const hex = (text: string): Uint8Array =>
  Uint8Array.from(text.match(/../g) ?? [], (byte) => Number.parseInt(byte, 16));
const toHex = (bytes: Uint8Array): string =>
  Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
const COSE = 'application/cose; cose-type="cose-sign1"';
const COSE_SEQ = "application/vnd.cratestack.cose-seq+cbor-seq";
const OP = "model.Payment.create";
const TARGET = { opId: OP, ssePath: `/rpc/subscribe/${OP}` };
const URL_ = `https://pay.example/rpc/subscribe/${OP}`;

const request = unary.cases.find((c) => c.name === chain.request) as (typeof unary.cases)[number];
type Vector = (typeof chain.positive)[number];

/** `frames` as a streamed body, `size` bytes a chunk. */
function body(frames: string[], size: number): ReadableStream<Uint8Array> {
  const bytes = hex(frames.join(""));
  let at = 0;
  return new ReadableStream({
    pull(controller) {
      if (at >= bytes.length) return controller.close();
      controller.enqueue(bytes.slice(at, at + size));
      at += size;
    },
  });
}

const streamHeaders = (extra: Record<string, string> = {}) => ({
  "content-type": COSE_SEQ,
  "cratestack-payload-type": "application/cbor-seq",
  ...extra,
});

/** Everything the reader gets, and how it ended. */
async function drain(response: Response) {
  const reader = (response.body as ReadableStream<Uint8Array>).getReader();
  let delivered = "";
  for (;;) {
    try {
      const chunk = await reader.read();
      if (chunk.done) return { delivered, error: undefined };
      delivered += toHex(chunk.value);
    } catch (error) {
      return { delivered, error };
    }
  }
}

describe.skipIf(!built)("a signed subscription in chain mode (native addon)", () => {
  /** The vector's client, its subscription route renamed to the vector's. */
  async function client(mode: "sign1" | "mac0" = "sign1"): Promise<CoseClient> {
    const { createCoseClient } = await import("@cratestack/cbor/cose");
    if (mode === "mac0") {
      return createCoseClient({
        signer: { type: "hmac", alg: "hmac256-64", secret: hex(keys["hmac-256-64"].secret) },
        serverKeys: [],
        audience: "payments",
      });
    }
    const real = await createCoseClient({
      signer: { type: "ed25519-seed", seed: hex(keys.ed25519.seed) },
      serverKeys: [{ alg: "ed25519", bytes: hex(keys.ed25519.public) }],
      audience: "payments",
      fixedIat: request.iat as number,
      fixedCti: hex(request.cti as string),
    });
    const renamed = <T extends { route: string }>(binding: T): T => ({ ...binding, route: OP });
    return {
      ...real,
      sealRequest: (payload, binding) => real.sealRequest(payload, renamed(binding)),
      openStream: (binding, sealed, status, type) =>
        real.openStream(renamed(binding), sealed, status, type),
    };
  }

  /** Opens the subscription the way the generated reader does, against a fake server. */
  async function open(answer: () => Response, cose?: CoseClient) {
    const { createSealedSubscriptions } = await import("@cratestack/cbor/cose");
    const seen: { headers: Headers; body: string; redirect: unknown; method: unknown }[] = [];
    const underlying = (async (_url: unknown, init?: RequestInit) => {
      seen.push({
        headers: new Headers(init?.headers),
        body: toHex(init?.body as Uint8Array),
        redirect: init?.redirect,
        method: init?.method,
      });
      return answer();
    }) as typeof fetch;
    const sealer = createSealedSubscriptions({
      cose: cose ?? (await client()),
      contracts: { [OP]: request.binding.contract_sha },
    });
    const send = (fetchFn: typeof fetch) =>
      fetchFn(URL_, {
        method: "POST",
        headers: { "content-type": "application/cbor", accept: "application/cbor-seq" },
        body: hex(request.payload) as BodyInit,
      });
    return { seen, sealer, underlying, send };
  }

  const complete = () => (chain.positive as Vector[])[0] as Vector;

  it("seals the open, asks for a chain, and delivers the verified items as plain cbor-seq", async () => {
    const { seen, sealer, underlying, send } = await open(
      () => new Response(body(complete().frames, 5), { headers: streamHeaders() }),
    );
    const response = await send(sealer.chainFetchFor(TARGET, underlying));
    expect(seen[0]?.body).toBe(request.cose);
    expect(seen[0]?.method).toBe("POST");
    expect(seen[0]?.redirect).toBe("error");
    expect(seen[0]?.headers.get("accept")).toBe(`${COSE_SEQ}, ${COSE}`);
    expect(response.headers.get("content-type")).toBe("application/cbor-seq");
    expect(response.headers.has("cratestack-payload-type")).toBe(false);
    const { delivered, error } = await drain(response);
    expect(error).toBeUndefined();
    // The three items, no checkpoint: what the unsigned stream would have carried.
    expect(delivered).toBe("01a1616102" + "63616263");
  });

  it("releases items only once a checkpoint covers them, and ends a tampered or cut stream with CoseFailure", async () => {
    const { CoseFailure } = await import("@cratestack/cbor/cose");
    // A non-2xx answer is no stream (it is opened as a refusal), so the vector
    // that re-binds the status is the conformance suite's, not this one's.
    const refused = (chain.negative as (Vector & { refused_at: number | null })[]).filter(
      (vector) => vector.status === 200,
    );
    // Tampered, dropped, reordered, injected, repeated, trailing, forged, spliced, and five cuts.
    expect(refused.map((vector) => vector.name)).toEqual(
      expect.arrayContaining([
        "tampered-item",
        "dropped-item",
        "injected-item",
        "cut-after-4-frames",
      ]),
    );
    for (const vector of refused) {
      const { seen, sealer, underlying, send } = await open(
        () => new Response(body(vector.frames, 3), { headers: streamHeaders() }),
      );
      const response = await send(sealer.chainFetchFor(TARGET, underlying));
      expect(seen).toHaveLength(1);
      const { delivered, error } = await drain(response);
      expect(error, vector.name).toBeInstanceOf(CoseFailure);
      expect(error, vector.name).toMatchObject({ code: "rejected", message: "" });
      // Exactly the items a verified checkpoint covered before the refusal.
      let pending = "";
      let expected = "";
      for (const [index, event] of vector.events.entries()) {
        if (event.kind === "item") pending += vector.frames[index];
        else {
          expected += pending;
          pending = "";
        }
      }
      expect(delivered, vector.name).toBe(expected);
    }
  });

  it("a stream cut right after its last item, before the terminal checkpoint, is an error and not an end", async () => {
    // Everything but the terminal checkpoint, closed cleanly.
    const frames = complete().frames.slice(0, 4);
    const { sealer, underlying, send } = await open(
      () => new Response(body(frames, 7), { headers: streamHeaders() }),
    );
    const { delivered, error } = await drain(await send(sealer.chainFetchFor(TARGET, underlying)));
    expect(error).toMatchObject({ code: "rejected" });
    // The first two items were covered by the interval checkpoint; the third never was.
    expect(delivered).toBe("01a1616102");
  });

  it("refuses a Mac0 client before anything is sent, and a REST route", async () => {
    const { seen, sealer, underlying } = await open(() => new Response(null), await client("mac0"));
    expect(() => sealer.chainFetchFor(TARGET, underlying)).toThrowError(
      expect.objectContaining({ code: "misuse" }),
    );
    // A Mac0 client still opens the schema's unsigned frames (`fetchFor`): unchanged.
    expect(() => sealer.fetchFor(TARGET, underlying)).not.toThrow();
    const signed = await open(() => new Response(null));
    expect(() =>
      signed.sealer.chainFetchFor({ opId: OP, ssePath: "/payments/stream" }, signed.underlying),
    ).toThrowError(expect.objectContaining({ code: "misuse" }));
    expect(seen).toHaveLength(0);
    expect(signed.seen).toHaveLength(0);
  });

  it("never believes an answer that is not the signed stream", async () => {
    const { CoseFailure } = await import("@cratestack/cbor/cose");
    const downgrades: Record<string, () => Response> = {
      "plain cbor-seq": () =>
        new Response(body(["01"], 1), { headers: { "content-type": "application/cbor-seq" } }),
      "plain cbor-seq that says it is unsigned": () =>
        new Response(body(["01"], 1), {
          headers: { "content-type": "application/cbor-seq", "cratestack-frames": "unsigned" },
        }),
      "event stream": () =>
        new Response("event: ready\n\n", { headers: { "content-type": "text/event-stream" } }),
      "a repeated Content-Type": () =>
        new Response(body(complete().frames, 5), {
          headers: streamHeaders({ "content-type": `${COSE_SEQ}, application/cbor-seq` }),
        }),
    };
    for (const [name, answer] of Object.entries(downgrades)) {
      const { sealer, underlying, send } = await open(answer);
      await expect(send(sealer.chainFetchFor(TARGET, underlying)), name).rejects.toBeInstanceOf(
        CoseFailure,
      );
    }
    // An unsigned refusal is returned as a bodiless, tagged status, never as the server's word.
    const { sealer, underlying, send } = await open(
      () => new Response('{"code":"forged"}', { status: 403 }),
    );
    const refusal = await send(sealer.chainFetchFor(TARGET, underlying));
    expect(refusal.status).toBe(403);
    expect(await refusal.text()).toBe("");
    expect(
      (refusal as unknown as Record<symbol, unknown>)[Symbol.for("cratestack.unsignedRefusal")],
    ).toBe(true);
  });

  it("leaves a marked subscription alone: fetchFor takes unsigned frames, and never a chain", async () => {
    const { UnsignedFramesRefused } = await import("@cratestack/cbor/cose");
    const marked = await open(
      () =>
        new Response(body(["01"], 1), {
          headers: { "content-type": "application/cbor-seq", "cratestack-frames": "unsigned" },
        }),
    );
    const response = await marked.send(marked.sealer.fetchFor(TARGET, marked.underlying));
    expect(marked.seen[0]?.headers.get("accept")).toBe(`application/cbor-seq, ${COSE}`);
    expect((await drain(response)).delivered).toBe("01");
    // Frames without the marker are refused there, as before.
    const bare = await open(
      () => new Response(body(["01"], 1), { headers: { "content-type": "application/cbor-seq" } }),
    );
    await expect(bare.send(bare.sealer.fetchFor(TARGET, bare.underlying))).rejects.toBeInstanceOf(
      UnsignedFramesRefused,
    );
    // And a chain is not a marked subscription's stream.
    const signed = await open(
      () => new Response(body(complete().frames, 5), { headers: streamHeaders() }),
    );
    await expect(
      signed.send(signed.sealer.fetchFor(TARGET, signed.underlying)),
    ).rejects.toBeInstanceOf(UnsignedFramesRefused);
  });
});
