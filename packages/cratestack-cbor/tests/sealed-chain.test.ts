// Signed `@stream` calls at the fetch boundary against the shared chain
// vectors (issue #1010, ADR 0006 section 6): the real Rust verifier (the native
// addon) judges a fake server's stream, and the plumbing around it must release
// items only after the checkpoint that covers them verified, end a bad stream
// with a `CoseFailure`, and never believe an unsigned one.
import { existsSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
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
  console.warn("@cratestack/cbor-node isn't built — skipping the sealed-chain suite.");
}

const hex = (text: string): Uint8Array =>
  Uint8Array.from(text.match(/../g) ?? [], (byte) => Number.parseInt(byte, 16));
const toHex = (bytes: Uint8Array): string =>
  Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
const COSE = 'application/cose; cose-type="cose-sign1"';
const COSE_SEQ = "application/vnd.cratestack.cose-seq+cbor-seq";
const OP = "model.Payment.create";

const request = unary.cases.find((c) => c.name === chain.request) as (typeof unary.cases)[number];

type Vector = (typeof chain.positive)[number];

/** `vector`'s frames as a streamed body, `size` bytes a chunk. */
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

describe.skipIf(!built)("signed streams through the sealed stream link (native addon)", () => {
  async function client(audience = "payments") {
    const { createCoseClient } = await import("@cratestack/cbor/cose");
    return createCoseClient({
      signer: { type: "ed25519-seed", seed: hex(keys.ed25519.seed) },
      serverKeys: [{ alg: "ed25519", bytes: hex(keys.ed25519.public) }],
      audience,
      fixedIat: request.iat as number,
      fixedCti: hex(request.cti as string),
    });
  }

  /** Opens the stream the way the generated terminal link does, against a fake server. */
  async function open(answer: () => Response, cose?: Awaited<ReturnType<typeof client>>) {
    const { createSealedStreamLink } = await import("@cratestack/cbor/cose");
    const seen: { headers: Headers; body: string }[] = [];
    const fetchFn = (async (_url: unknown, init?: RequestInit) => {
      seen.push({ headers: new Headers(init?.headers), body: toHex(init?.body as Uint8Array) });
      return answer();
    }) as typeof fetch;
    const link = createSealedStreamLink({
      cose: cose ?? (await client()),
      contracts: { [OP]: request.binding.contract_sha },
    });
    const response = link({ opId: OP, fetchFn }, (next) =>
      next.fetchFn(`https://pay.example/rpc/${OP}`, {
        method: "POST",
        headers: {
          "content-type": "application/cbor",
          accept: "application/cbor-seq, application/cbor",
        },
        body: hex(request.payload) as BodyInit,
      }),
    );
    return { seen, response: await response };
  }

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

  it("seals the call, asks for a chain, and delivers the verified items as plain cbor-seq", async () => {
    const [complete] = chain.positive as Vector[];
    const { seen, response } = await open(
      () => new Response(body(complete?.frames ?? [], 5), { headers: streamHeaders() }),
    );
    // The request is the vector's request, byte for byte, and asks for a signed stream.
    expect(seen[0]?.body).toBe(request.cose);
    expect(seen[0]?.headers.get("accept")).toBe(`${COSE_SEQ}, ${COSE}`);
    expect(response.headers.get("content-type")).toBe("application/cbor-seq");
    expect(response.headers.has("cratestack-payload-type")).toBe(false);
    const { delivered, error } = await drain(response);
    expect(error).toBeUndefined();
    // The three items, no checkpoint: what an unsigned stream would have carried.
    expect(delivered).toBe("01a1616102" + "63616263");
  });

  it("delivers a failed producer's signed error body as the error sentinel", async () => {
    const failed = (chain.positive as Vector[])[1] as Vector;
    const { response } = await open(
      () => new Response(body(failed.frames, 1), { headers: streamHeaders() }),
    );
    const { delivered, error } = await drain(response);
    expect(error).toBeUndefined();
    const end = failed.events.at(-1) as { failed?: string };
    expect(delivered).toBe(`01a1616102${"63616263"}d9bf04${end.failed}`);
    // The unsigned reader must see the last item as the error sentinel.
    const { CborSeqBoundaryScanner, classifyCborSeqFrame } = await import("@cratestack/ts-types");
    const items = new CborSeqBoundaryScanner().feedChunk(hex(delivered));
    expect(items.map(classifyCborSeqFrame)).toEqual(["output", "output", "output", "error"]);
  });

  it("refuses a stream that holds more than 16 MiB of items without a checkpoint", async () => {
    const { CoseFailure } = await import("@cratestack/cbor/cose");
    // One 16 MiB + 1 byte string: a CBOR head (5a = bstr, 4-byte length) and zeros.
    const size = 16 * 1024 * 1024 + 1;
    const big = new Uint8Array(5 + size);
    big.set([0x5a, size >>> 24, (size >>> 16) & 0xff, (size >>> 8) & 0xff, size & 0xff]);
    // The body never ends: only the cap can end the read.
    const stream = new ReadableStream({
      start(controller) {
        controller.enqueue(big);
      },
    });
    const { response } = await open(() => new Response(stream, { headers: streamHeaders() }));
    const hung = new Promise<"hung">((resolve) => setTimeout(() => resolve("hung"), 1000));
    const outcome = await Promise.race([drain(response), hung]);
    expect(outcome).not.toBe("hung");
    expect(outcome).toMatchObject({ delivered: "" });
    expect((outcome as { error: unknown }).error).toBeInstanceOf(CoseFailure);
  });

  it("releases items only once a checkpoint covers them, and ends a bad stream with CoseFailure", async () => {
    const { CoseFailure } = await import("@cratestack/cbor/cose");
    // A non-2xx answer is no stream (it is opened as a refusal), so the vector
    // that re-binds the status is the conformance suite's, not this one's.
    const refused = (chain.negative as (Vector & { refused_at: number | null })[]).filter(
      (vector) => vector.status === 200,
    );
    expect(refused.length).toBeGreaterThan(10);
    for (const vector of refused) {
      const { response } = await open(
        () => new Response(body(vector.frames, 3), { headers: streamHeaders() }),
        undefined,
      ).catch((error: unknown) => ({ response: error as Response }));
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

  it("never believes an unsigned stream, and refuses a Mac0 client before sending", async () => {
    const { CoseFailure, createCoseClient } = await import("@cratestack/cbor/cose");
    const plain = open(
      () => new Response(body(["01"], 1), { headers: { "content-type": "application/cbor-seq" } }),
    );
    await expect(plain).rejects.toBeInstanceOf(CoseFailure);
    const mac0 = await createCoseClient({
      signer: { type: "hmac", alg: "hmac256-64", secret: hex(keys["hmac-256-64"].secret) },
      serverKeys: [],
      audience: "payments",
    });
    const sent = { count: 0 };
    const refused = open(() => {
      sent.count++;
      return new Response(null);
    }, mac0);
    await expect(refused).rejects.toMatchObject({ code: "misuse" });
    expect(sent.count).toBe(0);
  });

  it("REST: a sealed fetch asks for a chain too, and an unsigned answer is refused", async () => {
    const { createSealedFetch, CoseFailure } = await import("@cratestack/cbor/cose");
    const seen: Headers[] = [];
    const fetchFn = (async (_url: unknown, init?: RequestInit) => {
      seen.push(new Headers(init?.headers));
      return new Response(body(["01"], 1), { headers: { "content-type": "application/cbor-seq" } });
    }) as typeof fetch;
    const sealed = createSealedFetch({
      cose: await client(),
      contracts: { "POST /payments/export": request.binding.contract_sha },
      fetch: fetchFn,
    });
    await expect(
      sealed("https://pay.example/payments/export", {
        method: "POST",
        headers: { "content-type": "application/cbor", accept: "application/cbor-seq" },
        body: hex(request.payload) as BodyInit,
      }),
    ).rejects.toBeInstanceOf(CoseFailure);
    expect(seen[0]?.get("accept")).toBe(`${COSE_SEQ}, ${COSE}`);
    // An event stream still cannot be sealed.
    await expect(
      sealed("https://pay.example/payments/export", {
        method: "POST",
        headers: { accept: "text/event-stream" },
        body: hex(request.payload) as BodyInit,
      }),
    ).rejects.toMatchObject({ code: "misuse" });
  });
});
