// The signed-stream and pinned-key-set half of the COSE conformance suite
// (issue #1010): `chain.json` and `keyset.json` of
// `crates/cratestack-cose/tests/vectors`, which Rust derived and the wasm and
// napi hosts check byte for byte. Called by `defineCoseConformance`. As there,
// no signing or hashing code is in here: every verdict is the module's (Rust).

import { CoseFailure, type CoseModule, type CoseStreamEvent } from "./cose.js";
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
export interface ChainVectors {
  key: string;
  request: string;
  positive: ChainStream[];
  negative: ChainStream[];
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
