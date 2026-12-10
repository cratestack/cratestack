// Resuming a signed stream at the fetch boundary (cratestack#1019): the real
// Rust verifier (the native addon) judges a fake server's streams. The `resume`
// section of `chain.json` holds a stream a link dropped, the checkpoint the
// client kept from it, and the continuation the server sealed for the resumed
// call. What is checked here is the plumbing: the tracker records only a
// checkpoint that verified, the resumed call sends `Cratestack-Resume` and
// seeds the verifier, and a continuation that is not the right one is refused.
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
  console.warn("@cratestack/cbor-node isn't built — skipping the sealed-resume suite.");
}

const hex = (text: string): Uint8Array =>
  Uint8Array.from(text.match(/../g) ?? [], (byte) => Number.parseInt(byte, 16));
const toHex = (bytes: Uint8Array): string =>
  Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
const OP = "model.Payment.create";
const { resume } = chain;
const request = unary.cases.find((c) => c.name === chain.request) as (typeof unary.cases)[number];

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

const answer = (frames: string[], size = 5) =>
  new Response(body(frames, size), {
    headers: {
      "content-type": "application/vnd.cratestack.cose-seq+cbor-seq",
      "cratestack-payload-type": "application/cbor-seq",
    },
  });

/** What the covered items of a stream are: the items before each checkpoint. */
function covered(frames: string[], events: { kind: string }[]): string {
  let pending = "";
  let out = "";
  for (const [index, event] of events.entries()) {
    if (event.kind === "item") pending += frames[index];
    else {
      out += pending;
      pending = "";
    }
  }
  return out;
}

describe.skipIf(!built)("resuming a signed stream (native addon)", () => {
  /** A client signing the vector's request: the first call, or the resumed one. */
  async function client(iat: number = request.iat as number) {
    const { createCoseClient } = await import("@cratestack/cbor/cose");
    return createCoseClient({
      signer: { type: "ed25519-seed", seed: hex(keys.ed25519.seed) },
      serverKeys: [{ alg: "ed25519", bytes: hex(keys.ed25519.public) }],
      audience: "payments",
      fixedIat: iat,
      fixedCti: hex(request.cti as string),
    });
  }

  /** The stream call through the sealed stream link, against a fake server. */
  async function call(
    reply: () => Response,
    options: {
      tracker?: InstanceType<Awaited<typeof import("@cratestack/cbor/cose")>["ResumeTracker"]>;
      from?: InstanceType<Awaited<typeof import("@cratestack/cbor/cose")>["ResumeToken"]>;
      iat?: number;
    } = {},
  ) {
    const { createSealedStreamLink } = await import("@cratestack/cbor/cose");
    const seen: { headers: Headers; body: string }[] = [];
    const fetchFn = (async (_url: unknown, init?: RequestInit) => {
      seen.push({ headers: new Headers(init?.headers), body: toHex(init?.body as Uint8Array) });
      return reply();
    }) as typeof fetch;
    const link = createSealedStreamLink({
      cose: await client(options.iat),
      contracts: { [OP]: request.binding.contract_sha },
      resume: { tracker: options.tracker, from: options.from },
    });
    const response = await link({ opId: OP, fetchFn }, (next) =>
      next.fetchFn(`https://pay.example/rpc/${OP}`, {
        method: "POST",
        headers: { "content-type": "application/cbor", accept: "application/cbor-seq" },
        body: hex(request.payload) as BodyInit,
      }),
    );
    return { seen, response };
  }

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

  it("records the latest checkpoint that verified, though the stream was cut", async () => {
    const { ResumeTracker, CoseFailure } = await import("@cratestack/cbor/cose");
    const tracker = new ResumeTracker();
    expect(tracker.latest()).toBeUndefined();
    // Items 1..5, checkpoints over 2 and 4, then the link drops: no terminal.
    const { response } = await call(() => answer(resume.first.frames), { tracker });
    const { delivered, error } = await drain(response);
    expect(error).toBeInstanceOf(CoseFailure);
    expect(error).toMatchObject({ code: "rejected" });
    // Item 5 was never covered by a checkpoint: it is not delivered, and not counted.
    expect(delivered).toBe("01020304");
    const token = tracker.latest();
    expect(token?.seq).toBe(4);
    expect(toHex(token?.checkpoint.frame ?? new Uint8Array())).toBe(resume.kept.frame);
    expect(toHex(token?.checkpoint.hash ?? new Uint8Array())).toBe(resume.kept.hash);
    // `Cratestack-Resume` is the checkpoint frame in unpadded base64url.
    expect(token?.headerValue()).toBe(Buffer.from(hex(resume.kept.frame)).toString("base64url"));
    expect(token?.headerValue()).not.toMatch(/[=+/]/);
  });

  it("never records a checkpoint that did not verify", async () => {
    const { ResumeTracker } = await import("@cratestack/cbor/cose");
    const forge = (frames: string[], at: number) =>
      frames.map((frame, index) => {
        if (index !== at) return frame;
        const bytes = hex(frame);
        bytes[bytes.length - 1] = (bytes[bytes.length - 1] ?? 0) ^ 1;
        return toHex(bytes);
      });
    // The checkpoint over 2 is forged: nothing is kept, nothing is delivered.
    const first = new ResumeTracker();
    const early = await call(() => answer(forge(resume.first.frames, 2)), { tracker: first });
    expect(await drain(early.response)).toMatchObject({
      delivered: "",
      error: { code: "rejected" },
    });
    expect(first.latest()).toBeUndefined();
    // The checkpoint over 4 is forged: the one over 2 stays the latest.
    const second = new ResumeTracker();
    const late = await call(() => answer(forge(resume.first.frames, 5)), { tracker: second });
    expect(await drain(late.response)).toMatchObject({
      delivered: "0102",
      error: { code: "rejected" },
    });
    expect(second.latest()?.seq).toBe(2);
  });

  it("resumes: sends the checkpoint, and yields only the later items of a chain that verifies", async () => {
    const { ResumeTracker, ResumeToken } = await import("@cratestack/cbor/cose");
    const dropped = new ResumeTracker();
    await drain((await call(() => answer(resume.first.frames), { tracker: dropped })).response);
    const from = dropped.latest() as InstanceType<typeof ResumeToken>;
    // Kept across a restart as plain data, and back.
    const restored = ResumeToken.fromCheckpoint(from.checkpoint);
    const tracker = new ResumeTracker();
    const { seen, response } = await call(() => answer(resume.positive.frames), {
      from: restored,
      tracker,
      iat: resume.request_iat,
    });
    // The resumed call is a new sealed request, carrying the checkpoint beside it.
    expect(seen[0]?.body).toBe(resume.request);
    expect(seen[0]?.headers.get("cratestack-resume")).toBe(from.headerValue());
    const { delivered, error } = await drain(response);
    expect(error).toBeUndefined();
    expect(delivered).toBe("0506");
    expect(tracker.latest()?.seq).toBe(6);
  });

  it("a first call sends no Cratestack-Resume", async () => {
    const { seen, response } = await call(() => answer(resume.first.frames));
    await drain(response);
    expect(seen[0]?.headers.has("cratestack-resume")).toBe(false);
  });

  it("refuses a continuation that is not the one asked for, and never records what did not verify", async () => {
    const { ResumeToken, ResumeTracker, CoseFailure } = await import("@cratestack/cbor/cose");
    const from = ResumeToken.fromCheckpoint({
      frame: hex(resume.kept.frame),
      seq: resume.kept.seq,
      hash: hex(resume.kept.hash),
    });
    expect(resume.negative.length).toBeGreaterThan(5);
    for (const vector of resume.negative) {
      const tracker = new ResumeTracker();
      const { response } = await call(() => answer(vector.frames, 3), {
        from: vector.seeded ? from : undefined,
        tracker,
        iat: resume.request_iat,
      });
      const { delivered, error } = await drain(response);
      expect(error, vector.name).toBeInstanceOf(CoseFailure);
      expect(error, vector.name).toMatchObject({ code: "rejected", message: "" });
      // Exactly the items a verified checkpoint covered before the refusal.
      expect(delivered, vector.name).toBe(covered(vector.frames, vector.events));
      // And a checkpoint is the tracker's only if it verified.
      const verified = vector.events.filter((event) => event.kind === "covers");
      expect(tracker.latest()?.seq, vector.name).toBe(
        (verified.at(-1) as { covered?: number } | undefined)?.covered,
      );
    }
  });

  it("refuses to resume a call that asks for no signed stream, before sending", async () => {
    const { createSealedFetch, ResumeToken } = await import("@cratestack/cbor/cose");
    const sent = { count: 0 };
    const sealed = createSealedFetch({
      cose: await client(),
      contracts: { "POST /payments/export": request.binding.contract_sha },
      fetch: (async () => {
        sent.count++;
        return new Response(null);
      }) as typeof fetch,
      resume: {
        from: ResumeToken.fromCheckpoint({
          frame: hex(resume.kept.frame),
          seq: resume.kept.seq,
          hash: hex(resume.kept.hash),
        }),
      },
    });
    await expect(
      sealed("https://pay.example/payments/export", {
        method: "POST",
        headers: { "content-type": "application/cbor", accept: "application/cbor" },
        body: hex(request.payload) as BodyInit,
      }),
    ).rejects.toMatchObject({ code: "misuse" });
    expect(sent.count).toBe(0);
  });

  it("REST: a sealed fetch sends the checkpoint too", async () => {
    const { createSealedFetch, ResumeToken } = await import("@cratestack/cbor/cose");
    const seen: Headers[] = [];
    const sealed = createSealedFetch({
      cose: await client(resume.request_iat),
      contracts: { "POST /payments/export": request.binding.contract_sha },
      fetch: (async (_url: unknown, init?: RequestInit) => {
        seen.push(new Headers(init?.headers));
        // The vectors are bound to the RPC call, so a REST route cannot verify
        // them: this test is about what the REST fetch sends.
        return new Response(null, { status: 500 });
      }) as typeof fetch,
      resume: {
        from: ResumeToken.fromCheckpoint({
          frame: hex(resume.kept.frame),
          seq: resume.kept.seq,
          hash: hex(resume.kept.hash),
        }),
      },
    });
    await sealed("https://pay.example/payments/export", {
      method: "POST",
      headers: { "content-type": "application/cbor", accept: "application/cbor-seq" },
      body: hex(request.payload) as BodyInit,
    });
    expect(seen[0]?.get("cratestack-resume")).toBe(
      Buffer.from(hex(resume.kept.frame)).toString("base64url"),
    );
  });
});
