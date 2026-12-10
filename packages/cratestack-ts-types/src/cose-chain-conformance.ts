// The signed-stream and pinned-key-set half of the COSE conformance suite
// (issue #1010): `chain.json` and `keyset.json` of
// `crates/cratestack-cose/tests/vectors`, which Rust derived and the wasm and
// napi hosts check byte for byte. Called by `defineCoseConformance`. As there,
// no signing or hashing code is in here: every verdict is the module's (Rust).

import {
  CoseFailure,
  type CoseModule,
  type CoseResumeCheckpoint,
  type CoseStreamEvent,
} from "./cose.js";
import type { CoseVectors, TestApi } from "./cose-conformance.js";
import { CoseChunkFeeder } from "./cose-stream.js";

const hex = (text: string): Uint8Array =>
  Uint8Array.from(text.match(/../g) ?? [], (byte) => Number.parseInt(byte, 16));
const toHex = (bytes: Uint8Array): string =>
  Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");

interface ChainEvent {
  kind: "item" | "covers" | "end";
  covered?: number;
  failed?: string;
}
interface ChainStream {
  name: string;
  status: number;
  frames: string[];
  events: ChainEvent[];
  refused_at?: number | null;
}
/** `chain.json`'s `resume` section (cratestack#1019): a dropped stream, the
 *  checkpoint kept from it, and the continuation sealed for the resumed call. */
interface ResumeToken {
  frame: string;
  seq: number;
  hash: string;
}
export interface ResumeVectors {
  /** The resumed call's sealed request (the unary request sealed at `request_iat`). */
  request: string;
  request_iat: number;
  first: { frames: string[]; resumable_after: (number | null)[] };
  kept: ResumeToken;
  kept_early: ResumeToken;
  positive: ChainStream;
  negative: (ChainStream & { seeded: boolean })[];
}
export interface ChainVectors {
  key: string;
  request: string;
  positive: ChainStream[];
  negative: ChainStream[];
  resume: ResumeVectors;
}
export interface KeysetVectors {
  keyset: string;
  pins: Record<string, string>;
}

const shown = (event: CoseStreamEvent): ChainEvent => ({
  kind: event.kind,
  ...("covered" in event ? { covered: event.covered } : {}),
  ...("failed" in event && event.failed !== undefined ? { failed: toHex(event.failed) } : {}),
});

export function defineCoseChainConformance(
  cose: CoseModule,
  { keys, unary, chain, keyset }: CoseVectors,
  { describe, it, expect }: TestApi,
): void {
  const entry = keys[chain.key] as { seed: string; public: string };
  const request = unary.cases.find((c) => c.name === chain.request);
  if (request === undefined) throw new Error("chain.json names a request unary.json lacks");
  const binding = {
    method: request.binding.method,
    route: request.binding.route,
    pathParams: request.binding.path_params,
    query: request.binding.query ?? undefined,
    contractSha: hex(request.binding.contract_sha),
  };
  const sealed = hex(request.cose);
  const client = (serverKey = entry.public) =>
    cose.createCoseClient({
      signer: { type: "ed25519-seed", seed: hex(entry.seed) },
      serverKeys: [{ alg: "ed25519", bytes: hex(serverKey) }],
      audience: "payments",
    });
  const open = async (status: number, type: string | undefined = "application/cbor-seq") =>
    (await client()).openStream(binding, sealed, status, type);
  const rejected = (attempt: () => unknown, why: string) => {
    let thrown: unknown;
    try {
      attempt();
    } catch (error) {
      thrown = error;
    }
    expect(thrown, `${why} must be refused`).toBeInstanceOf(CoseFailure);
    expect(thrown).toMatchObject({ code: "rejected", message: "" });
  };

  describe("COSE chain vectors", () => {
    it("verifies every signed stream item by item, to the events Rust derived", async () => {
      for (const vector of chain.positive) {
        const opener = await open(vector.status);
        const events = vector.frames.map((frame) => shown(opener.frame(hex(frame))));
        expect(events, vector.name).toEqual(vector.events);
        expect(opener.items, vector.name).toBe(3);
        opener.finish();
      }
    });

    it("verifies the same stream fed in chunks of any size, items split across chunks", async () => {
      for (const vector of chain.positive) {
        const body = hex(vector.frames.join(""));
        for (const size of [1, 3, 7, body.length]) {
          const feeder = new CoseChunkFeeder(await open(vector.status));
          const events: ChainEvent[] = [];
          for (let at = 0; at < body.length; at += size) {
            events.push(...feeder.feed(body.slice(at, at + size)).map(({ event }) => shown(event)));
          }
          feeder.finish();
          expect(events, `${vector.name} in chunks of ${size}`).toEqual(vector.events);
        }
      }
    });

    it("refuses what Rust refused: tampered, dropped, reordered, injected, spliced, cut, trailing", async () => {
      for (const vector of chain.negative) {
        const opener = await open(vector.status);
        let refused: number | null = null;
        for (const [index, frame] of vector.frames.entries()) {
          try {
            opener.frame(hex(frame));
          } catch (error) {
            expect(error, vector.name).toMatchObject({ code: "rejected", message: "" });
            refused = index;
            break;
          }
        }
        if (refused === null) rejected(() => opener.finish(), `${vector.name}, cut short`);
        expect(refused, vector.name).toBe(vector.refused_at);
      }
    });

    it("takes nothing more once a stream was refused, and a body that stops inside an item is cut", async () => {
      const [first] = chain.positive;
      const opener = await open(200);
      rejected(() => opener.frame(hex("d9bf04a0")), "an unsigned error item");
      await expect(async () => opener.frame(hex("01"))).rejects.toMatchObject({ code: "misuse" });
      const feeder = new CoseChunkFeeder(await open(200));
      feeder.feed(hex((first as ChainStream).frames.join("")).slice(0, -1));
      rejected(() => feeder.finish(), "a body cut inside its last item");
    });

    it("refuses an answer that does not name application/cbor-seq, and a Mac0 client", async () => {
      for (const named of [undefined, "application/cbor", "application/cbor-seq; q=1"]) {
        const refused = await client().then((mine) => {
          try {
            mine.openStream(binding, sealed, 200, named);
            return undefined;
          } catch (error) {
            return error;
          }
        });
        expect(refused, String(named)).toMatchObject({ code: "rejected", message: "" });
      }
      const mac0 = await cose.createCoseClient({
        signer: { type: "hmac", alg: "hmac256-64", secret: new Uint8Array(32).fill(7) },
        serverKeys: [],
        audience: "payments",
      });
      let thrown: unknown;
      try {
        mac0.openStream(binding, sealed, 200, "application/cbor-seq");
      } catch (error) {
        thrown = error;
      }
      expect(thrown).toMatchObject({ code: "misuse" });
    });

    it("refuses a stream signed by another key", async () => {
      const other = (keys.ed25519_other as { public: string }).public;
      const stranger = await client(other);
      const opener = stranger.openStream(binding, sealed, 200, "application/cbor-seq");
      const [first] = chain.positive;
      const frames = (first as ChainStream).frames.map(hex);
      opener.frame(frames[0] as Uint8Array);
      opener.frame(frames[1] as Uint8Array);
      rejected(() => opener.frame(frames[2] as Uint8Array), "a checkpoint of an untrusted key");
    });
  });

  describe("COSE resumable streams", () => {
    const { resume } = chain;
    const token = (vector: ResumeToken): CoseResumeCheckpoint => ({
      frame: hex(vector.frame),
      seq: vector.seq,
      hash: hex(vector.hash),
    });
    const shape = (kept: CoseResumeCheckpoint | undefined) =>
      kept === undefined
        ? undefined
        : { ...kept, frame: toHex(kept.frame), hash: toHex(kept.hash) };
    const resumed = async (from: CoseResumeCheckpoint | undefined) =>
      (await client()).openStream(binding, hex(resume.request), 200, "application/cbor-seq", from);

    it("keeps a checkpoint only once it verified: the opener's, after each frame, is what Rust held", async () => {
      const opener = await open(200);
      expect(opener.resumeCheckpoint).toBeUndefined();
      for (const [index, frame] of resume.first.frames.entries()) {
        opener.frame(hex(frame));
        const expected = resume.first.resumable_after[index];
        expect(opener.resumeCheckpoint?.seq, `after frame ${index}`).toBe(expected ?? undefined);
      }
      expect(shape(opener.resumeCheckpoint)).toEqual(resume.kept);
    });

    it("never keeps a checkpoint that was refused", async () => {
      const opener = await open(200);
      const frames = resume.first.frames.map(hex);
      for (const frame of frames.slice(0, 5)) opener.frame(frame);
      expect(opener.resumeCheckpoint?.seq).toBe(2);
      // The checkpoint over 4 items, a byte of its signature flipped.
      const forged = Uint8Array.from(frames[5] as Uint8Array);
      forged[forged.length - 1] = (forged[forged.length - 1] ?? 0) ^ 1;
      rejected(() => opener.frame(forged), "a checkpoint with a forged signature");
      expect(opener.resumeCheckpoint).toBeUndefined();
    });

    it("verifies a resumed stream from the kept checkpoint and yields only the later items", async () => {
      const opener = await resumed(token(resume.kept));
      expect(opener.items).toBe(resume.kept.seq);
      const events = resume.positive.frames.map((frame) => shown(opener.frame(hex(frame))));
      expect(events).toEqual(resume.positive.events);
      expect(events.filter((event) => event.kind === "item")).toHaveLength(2);
      expect(opener.items).toBe(6);
      opener.finish();
    });

    it("refuses what Rust refused: a continuation that is not the one asked for", async () => {
      for (const vector of resume.negative) {
        const opener = await resumed(vector.seeded ? token(resume.kept) : undefined);
        let refused: number | null = null;
        for (const [index, frame] of vector.frames.entries()) {
          try {
            opener.frame(hex(frame));
          } catch (error) {
            expect(error, vector.name).toMatchObject({ code: "rejected", message: "" });
            refused = index;
            break;
          }
        }
        if (refused === null) rejected(() => opener.finish(), `${vector.name}, cut short`);
        expect(refused, vector.name).toBe(vector.refused_at);
      }
    });

    it("refuses a continuation of a checkpoint with another hash or count", async () => {
      const kept = token(resume.kept);
      const flipped = Uint8Array.from(kept.hash);
      flipped[0] = (flipped[0] ?? 0) ^ 1;
      for (const from of [
        { ...kept, hash: flipped },
        { ...kept, seq: kept.seq + 1 },
        token(resume.kept_early),
      ]) {
        const opener = await resumed(from);
        let refused = false;
        for (const frame of resume.positive.frames) {
          try {
            opener.frame(hex(frame));
          } catch {
            refused = true;
            break;
          }
        }
        expect(refused, `seq ${from.seq}`).toBe(true);
      }
    });

    it("takes only a checkpoint of the right shape", async () => {
      const kept = token(resume.kept);
      for (const bad of [
        { ...kept, hash: kept.hash.slice(1) },
        { ...kept, seq: -1 },
        { ...kept, seq: 1.5 },
        { ...kept, frame: new Uint8Array() },
        { frame: kept.frame },
      ]) {
        await expect(async () => resumed(bad as CoseResumeCheckpoint)).rejects.toMatchObject({
          code: "misuse",
        });
      }
    });
  });

  describe("COSE key pinning", () => {
    const pins = (...names: string[]) => names.map((name) => keyset.pins[name] as string);

    it("keeps only the keys pinned at enrolment, with the bytes a client trusts", async () => {
      const got = await cose.pinnedServerKeys(hex(keyset.keyset), pins("ed25519", "p256"));
      expect(got.map((key) => [key.alg, toHex(key.bytes)])).toEqual([
        ["ed25519", (keys.ed25519 as { public: string }).public],
        ["esp256", (keys.p256 as { public_sec1_uncompressed: string }).public_sec1_uncompressed],
      ]);
      // The unpinned keys of the same set are not trusted, however well they verify.
      const one = await cose.pinnedServerKeys(hex(keyset.keyset), pins("ed25519_other"));
      expect(one.map((key) => key.alg)).toEqual(["ed25519"]);
      expect(toHex(one[0]?.bytes ?? new Uint8Array())).toBe(
        (keys.ed25519_other as { public: string }).public,
      );
    });

    it("trusts a pinned key to answer, and nothing else", async () => {
      const [pinned] = await cose.pinnedServerKeys(hex(keyset.keyset), pins("ed25519"));
      const mine = await cose.createCoseClient({
        signer: { type: "ed25519-seed", seed: hex(entry.seed) },
        serverKeys: pinned === undefined ? [] : [pinned],
        audience: "payments",
      });
      const opener = mine.openStream(binding, sealed, 200, "application/cbor-seq");
      const [first] = chain.positive;
      for (const frame of (first as ChainStream).frames) opener.frame(hex(frame));
      opener.finish();
    });

    it("refuses a malformed set, a malformed pin and a set with none of the pinned keys", async () => {
      const set = hex(keyset.keyset);
      for (const [bytes, given] of [
        [set, ["A".repeat(43)]],
        [set, ["not a pin"]],
        [set, []],
        [new Uint8Array([0xa0]), pins("ed25519")],
        [set.slice(0, -1), pins("ed25519")],
      ] as const) {
        await expect(cose.pinnedServerKeys(bytes, given)).rejects.toMatchObject({
          code: "misuse",
        });
      }
    });
  });
}
