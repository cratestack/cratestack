// Fetch-and-pin of the server's COSE keys at enrolment (ADR 0006 section 8,
// cratestack#1012), against the real Rust key set decoder (the native addon)
// and the shared keyset vector. The rules are the Rust client's
// (`crates/cratestack-client-rust/tests/cose_server_keys.rs`).
import { existsSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import keys from "../../../crates/cratestack-cose/tests/vectors/keys.json" with { type: "json" };
import keyset from "../../../crates/cratestack-cose/tests/vectors/keyset.json" with {
  type: "json",
};

const cborNodePkgDir = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "../node_modules/@cratestack/cbor-node",
);
const built =
  existsSync(path.join(cborNodePkgDir, "dist/cose.js")) &&
  existsSync(path.join(cborNodePkgDir, "native.mjs"));
if (!built) {
  console.warn("@cratestack/cbor-node isn't built — skipping the server-keys suite.");
}

const hex = (text: string): Uint8Array =>
  Uint8Array.from(text.match(/../g) ?? [], (byte) => Number.parseInt(byte, 16));
const SET = hex(keyset.keyset);
const MEDIA = "application/cose-key-set";
const PATH = "/.well-known/cratestack/cose-keys";

interface Stub {
  fetch: typeof fetch;
  asked: { url: string; init: RequestInit | undefined }[];
}
function stub(
  body: Uint8Array | ReadableStream<Uint8Array>,
  init: { status?: number; type?: string | null } = {},
): Stub {
  const asked: Stub["asked"] = [];
  const type = init.type === undefined ? MEDIA : init.type;
  const answer = (async (input: RequestInfo | URL, request?: RequestInit) => {
    asked.push({ url: String(input), init: request });
    return new Response(body as BodyInit, {
      status: init.status ?? 200,
      headers: type === null ? {} : { "content-type": type },
    });
  }) as typeof fetch;
  return { fetch: answer, asked };
}

describe.skipIf(!built)("fetchPinnedServerKeys (native addon)", () => {
  const load = () => import("@cratestack/cbor/cose");
  const base = "https://api.example.com/v1";
  const pins = (...names: (keyof typeof keyset.pins)[]) => names.map((name) => keyset.pins[name]);
  const refused = async (
    attempt: Promise<unknown>,
    code: "bad-input" | "invalid-response" | "codec",
    label: string,
  ) => {
    const { ServerKeysError } = await load();
    const error = await attempt.then(
      () => undefined,
      (thrown: unknown) => thrown,
    );
    expect(error, label).toBeInstanceOf(ServerKeysError);
    expect((error as InstanceType<typeof ServerKeysError>).code, label).toBe(code);
  };

  it("fetches the well-known path under the base, asking for a key set, and follows no redirect", async () => {
    const { fetchPinnedServerKeys } = await load();
    const stubbed = stub(SET);
    const pinned = await fetchPinnedServerKeys(base, pins("ed25519"), { fetch: stubbed.fetch });
    expect(stubbed.asked.map((call) => call.url)).toEqual([`https://api.example.com/v1${PATH}`]);
    const init = stubbed.asked[0]?.init;
    expect(init?.method).toBe("GET");
    expect(init?.redirect).toBe("manual");
    expect(init?.headers).toEqual({ accept: MEDIA });
    expect(pinned).toEqual([{ alg: "ed25519", bytes: hex(keys.ed25519.public) }]);
  });

  it("keeps only the pinned keys of a published set, both across a rotation", async () => {
    const { fetchPinnedServerKeys } = await load();
    const one = await fetchPinnedServerKeys(base, pins("p256"), { fetch: stub(SET).fetch });
    expect(one.map((key) => key.alg)).toEqual(["esp256"]);
    const both = await fetchPinnedServerKeys(base, pins("ed25519", "ed25519_other"), {
      fetch: stub(SET).fetch,
    });
    expect(both.map((key) => key.bytes)).toEqual([
      hex(keys.ed25519.public),
      hex(keys.ed25519_other.public),
    ]);
  });

  it("accepts a charset parameter on the media type", async () => {
    const { fetchPinnedServerKeys } = await load();
    const pinned = await fetchPinnedServerKeys(base, pins("ed25519"), {
      fetch: stub(SET, { type: `${MEDIA}; charset=binary` }).fetch,
    });
    expect(pinned).toHaveLength(1);
  });

  it("refuses a set with no pinned key", async () => {
    const { fetchPinnedServerKeys } = await load();
    // The vectors' set holds ed25519, p256 and ed25519_other, not this one.
    const stranger = "A".repeat(43);
    await refused(
      fetchPinnedServerKeys(base, [stranger], { fetch: stub(SET).fetch }),
      "codec",
      "unpinned",
    );
  });

  it("refuses a tampered set", async () => {
    const { fetchPinnedServerKeys } = await load();
    // Flip one bit of the first key's x coordinate: its kid no longer matches.
    const flipped = SET.slice();
    flipped[40] = (flipped[40] as number) ^ 1;
    await refused(
      fetchPinnedServerKeys(base, pins("ed25519"), { fetch: stub(flipped).fetch }),
      "codec",
      "flipped",
    );
    await refused(
      fetchPinnedServerKeys(base, pins("ed25519"), { fetch: stub(SET.slice(0, -1)).fetch }),
      "codec",
      "truncated",
    );
    await refused(
      fetchPinnedServerKeys(base, pins("ed25519"), {
        fetch: stub(new Uint8Array([...SET, 0])).fetch,
      }),
      "codec",
      "trailing byte",
    );
    await refused(
      fetchPinnedServerKeys(base, pins("ed25519"), {
        fetch: stub(new Uint8Array(12).fill(0xff)).fetch,
      }),
      "codec",
      "garbage",
    );
  });

  it("refuses no pins or a malformed pin before any request", async () => {
    const { fetchPinnedServerKeys, pinServerKeys } = await load();
    const stubbed = stub(SET);
    await refused(fetchPinnedServerKeys(base, [], { fetch: stubbed.fetch }), "bad-input", "none");
    for (const bad of ["not-a-pin", `${keyset.pins.ed25519}=`, keyset.pins.ed25519.slice(1)]) {
      await refused(fetchPinnedServerKeys(base, [bad], { fetch: stubbed.fetch }), "codec", bad);
    }
    expect(stubbed.asked).toEqual([]);
    await refused(pinServerKeys(SET, []), "bad-input", "pinServerKeys none");
  });

  it("refuses an HTTP error, a wrong content type and an oversized set", async () => {
    const { fetchPinnedServerKeys, MAX_KEY_SET_BYTES } = await load();
    const pin = pins("ed25519");
    const cases: [string, Stub][] = [
      ["404", stub(SET, { status: 404 })],
      ["500", stub(SET, { status: 500 })],
      ["redirect", stub(new Uint8Array(), { status: 302 })],
      ["html", stub(SET, { type: "text/html" })],
      ["no content type", stub(SET, { type: null })],
      ["cbor", stub(SET, { type: "application/cbor" })],
      ["oversized", stub(new Uint8Array(MAX_KEY_SET_BYTES + 1))],
    ];
    for (const [name, stubbed] of cases) {
      await refused(
        fetchPinnedServerKeys(base, pin, { fetch: stubbed.fetch }),
        "invalid-response",
        name,
      );
    }
    // At the cap exactly, the size is not the refusal (the content is).
    await refused(
      fetchPinnedServerKeys(base, pin, { fetch: stub(new Uint8Array(MAX_KEY_SET_BYTES)).fetch }),
      "codec",
      "at the cap",
    );
  });

  it("stops reading an endless body at the cap", async () => {
    const { fetchPinnedServerKeys, MAX_KEY_SET_BYTES } = await load();
    let cancelled = false;
    const endless = new ReadableStream<Uint8Array>({
      pull: (controller) => controller.enqueue(new Uint8Array(4096)),
      cancel: () => {
        cancelled = true;
      },
    });
    await refused(
      fetchPinnedServerKeys(base, pins("ed25519"), { fetch: stub(endless).fetch }),
      "invalid-response",
      "endless",
    );
    expect(cancelled).toBe(true);
    expect(MAX_KEY_SET_BYTES).toBe(16 * 1024);
  });

  it("builds the url from a base with or without a trailing slash or a mount prefix", async () => {
    const { fetchPinnedServerKeys } = await load();
    for (const [given, expected] of [
      ["https://a.example", `https://a.example${PATH}`],
      ["https://a.example/", `https://a.example${PATH}`],
      ["https://a.example/api/", `https://a.example/api${PATH}`],
    ] as const) {
      const stubbed = stub(SET);
      await fetchPinnedServerKeys(given, pins("ed25519"), { fetch: stubbed.fetch });
      expect(stubbed.asked[0]?.url).toBe(expected);
    }
  });

  it("a response signed by a published but unpinned key is not trusted by the pinned set", async () => {
    const { fetchPinnedServerKeys } = await load();
    const pinned = await fetchPinnedServerKeys(base, pins("ed25519"), { fetch: stub(SET).fetch });
    // The trust root holds exactly the pinned key; the set also published p256.
    expect(pinned.map((key) => key.alg)).toEqual(["ed25519"]);
  });
});
