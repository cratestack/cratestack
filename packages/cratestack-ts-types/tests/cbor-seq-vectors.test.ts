// Runs the shared `conformance/cbor-seq/*.json` vectors (also run by the
// Rust decoder's tests/cbor_seq_vectors.rs) through the boundary scanner.
// See `conformance/cbor-seq/README.md` for the format.
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import {
  CborSeqBoundaryScanner,
  CborSeqCheckpointError,
  classifyCborSeqFrame,
  classifyCborSeqItem,
  MalformedCborSeqError,
} from "../src/cbor-seq.js";
import type { CratestackRpcCodec } from "../src/index.js";

interface Vector {
  name: string;
  input: string;
  items?: string[];
  kinds?: string[];
  pending?: string;
  error?: string;
}

const vectorsDir = join(
  dirname(fileURLToPath(import.meta.url)),
  "..",
  "..",
  "..",
  "conformance",
  "cbor-seq",
);
const vectors: Vector[] = readdirSync(vectorsDir)
  .filter((file) => file.endsWith(".json"))
  .sort()
  .map((file) => JSON.parse(readFileSync(join(vectorsDir, file), "utf8")) as Vector);

// Vectors every framer must carry; a deleted file fails the suite.
const REQUIRED = [
  "empty-stream",
  "tag-48900-terminal",
  "tag-48900-mid-stream",
  "truncated-final-item",
  "cose-sign1-item",
  "cose-sign1-wrapping-48900",
  "tag-48901-checkpoint",
  "cose-sign1-wrapping-48901",
  "tag-48901-nested-in-array",
  "tag-48901-then-48900",
];

const hex = (bytes: Uint8Array): string => Buffer.from(bytes).toString("hex");
const fromHex = (text: string): Uint8Array => new Uint8Array(Buffer.from(text, "hex"));

// Identity codec: classification only looks at the leading tag.
const identity: CratestackRpcCodec = {
  contentType: "application/cbor",
  encode: (value: unknown) => value as Uint8Array,
  decode: (bytes: Uint8Array) => bytes,
} as unknown as CratestackRpcCodec;

/** Feeds `chunks` to a fresh scanner; returns items, pending bytes, or "malformed". */
function run(chunks: Uint8Array[]): { items: Uint8Array[]; pending: number } | "malformed" {
  const scanner = new CborSeqBoundaryScanner();
  const items: Uint8Array[] = [];
  try {
    for (const chunk of chunks) {
      items.push(...scanner.feedChunk(chunk));
    }
  } catch (error) {
    if (error instanceof MalformedCborSeqError) {
      return "malformed";
    }
    throw error;
  }
  return { items, pending: scanner.pendingLength };
}

function chunkings(input: Uint8Array): Uint8Array[][] {
  const out: Uint8Array[][] = [[input]];
  for (let at = 0; at <= input.length; at++) {
    out.push([input.slice(0, at), input.slice(at)]);
  }
  out.push(Array.from(input, (byte) => Uint8Array.of(byte)));
  return out;
}

describe("cbor-seq shared vectors", () => {
  it("loads the required vectors", () => {
    expect(vectors.length).toBeGreaterThanOrEqual(REQUIRED.length);
    const names = vectors.map((v) => v.name);
    for (const required of REQUIRED) {
      expect(names).toContain(required);
    }
  });

  for (const vector of vectors) {
    it(`${vector.name}: identical result for whole, byte-wise and every split`, () => {
      const input = fromHex(vector.input);
      for (const chunks of chunkings(input)) {
        const result = run(chunks);
        if (vector.error !== undefined) {
          expect(result).toBe("malformed");
          continue;
        }
        if (result === "malformed") {
          throw new Error(`unexpected malformed result for ${vector.name}`);
        }
        expect(result.items.map(hex)).toEqual(vector.items);
        expect(result.pending).toBe((vector.pending ?? "").length / 2);
        const kinds = result.items.map(classifyCborSeqFrame);
        expect(kinds).toEqual(vector.kinds);
        // `classifyCborSeqItem` agrees, except that a checkpoint is refused
        // rather than read as an item.
        for (const [index, item] of result.items.entries()) {
          if (vector.kinds?.[index] === "checkpoint") {
            expect(() => classifyCborSeqItem(item, identity)).toThrow(CborSeqCheckpointError);
          } else {
            expect(classifyCborSeqItem(item, identity).kind).toBe(vector.kinds?.[index]);
          }
        }
      }
    });
  }
});
