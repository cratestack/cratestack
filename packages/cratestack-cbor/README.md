# @cratestack/cbor

A thin umbrella package that auto-selects the right CBOR backend for
CrateStack's generated TypeScript RPC clients: `@cratestack/cbor-node`
(#286, native N-API) in Node, `@cratestack/cbor-web` (#287, WASM) in the
browser — one `npm install`, one import path, the environment picks the
implementation. The final piece of [epic #285](https://github.com/cratestack/cratestack/issues/285).

React Native compatibility evidence is tracked in
[`docs/react-native-compatibility.md`](../../docs/react-native-compatibility.md).

```sh
npm install @cratestack/cbor
```

```ts
import { createCborCodec } from "@cratestack/cbor";

const codec = await createCborCodec();

const bytes = codec.encode({ hello: "world" });
const value = codec.decode(bytes);
```

Node projects never download the WASM binary; browser bundles never pull
in native `.node` files — each platform's `dependencies` (`@cratestack/cbor-node`
or `@cratestack/cbor-web`) is only actually loaded once the matching
`exports` condition resolves.

## How auto-selection works

This package's `package.json` declares conditional
[`exports`](https://nodejs.org/api/packages.html#conditional-exports) for
its `"."` entry:

```json
{
  "exports": {
    ".": {
      "node": { "types": "./dist/node.d.ts", "import": "./dist/node.js" },
      "browser": { "types": "./dist/web.d.ts", "import": "./dist/web.js" },
      "default": { "types": "./dist/web.d.ts", "import": "./dist/web.js" }
    }
  }
}
```

- Node's own module resolver (and any bundler/test runner that sets the
  `"node"` condition — e.g. Vitest's default `environment: "node"`,
  webpack's `target: "node"`) picks `dist/node.js`, which re-exports
  `@cratestack/cbor-node`.
- A browser-targeting bundler (Vite's client build, webpack's default `web`
  target, Next.js client bundles) sets the `"browser"` condition and picks
  `dist/web.js`, which re-exports `@cratestack/cbor-web`.
- `"default"` is the fallback for resolvers that set neither condition — it
  points at the WASM build (`dist/web.js`), the more broadly portable of
  the two: it only needs `fetch`/`URL`/`WebAssembly`, all present in every
  modern JS runtime (Node, browsers, edge/worker runtimes), whereas the
  Node build depends on a native `.node` binary that plainly cannot load
  outside Node. The same reasoning is why the package-level `"main"`/`"types"`
  fields (read by tooling that ignores `exports` entirely) also point at
  the WASM build.

## Escape hatch: explicit subpaths

Conditional `exports` resolution isn't perfectly consistent across every
bundler/SSR setup — some SSR frameworks resolve the `"node"` condition even
for a module that will also ship to the client (their SSR build sets
`"node"` because the code _runs_ under Node during the server render, even
though the same module graph gets bundled for the browser too). When
automatic resolution doesn't do what you need, import the platform build
directly:

```ts
// Force the native Node build, regardless of which condition the
// resolver would otherwise pick:
import { createCborCodec } from "@cratestack/cbor/node";

// Force the WASM build — e.g. from an SSR entry point whose bundler
// resolves "node" but whose output actually needs to run in the browser:
import { createCborCodec } from "@cratestack/cbor/web";
```

Both subpaths export the exact same `createCborCodec()` shape as the root
entry point — they're what the root entry point's `"node"`/`"browser"`
conditions point at internally, just addressable directly.

## Sync vs. async: one uniform API

`@cratestack/cbor-node`'s own export (`cborCodec`) is a plain synchronous
object — native N-API modules load synchronously via Node's
`require`/ESM interop, so there's no async step to wait on.
`@cratestack/cbor-web`'s own export is necessarily async
(`createCborCodec(): Promise<CratestackRpcCodec>`) — one-time WASM
instantiation has no synchronous equivalent in a browser.

This package normalizes **both** platforms to the same async-factory
shape: `createCborCodec()` everywhere, always returning a `Promise`. On
Node that Promise resolves immediately (the underlying codec is already
loaded and synchronous by the time the module's `import` completes) — it's
strictly unnecessary async ceremony for that platform alone, but it buys a
single, genuinely platform-agnostic call site. `await createCborCodec()`
behaves identically no matter which condition resolved; nothing in
consuming code needs to branch on environment. Once resolved, every
`encode`/`decode` call is synchronous on both platforms — the async cost,
real or nominal, is paid exactly once.

The alternative — exposing the platform difference directly (a sync export
on Node, an async factory in the browser) and documenting it — was
considered and rejected: it would force every consumer of this umbrella
package to either branch on environment or always `await` a value that's
sometimes a real async boundary and sometimes not, which defeats the
purpose of an umbrella package that's supposed to hide exactly that kind
of platform difference.

## Error handling

Malformed CBOR input on `decode`, or a value `encode` can't represent,
throws a catchable JS `Error` on both platforms — see
`@cratestack/cbor-node`'s and `@cratestack/cbor-web`'s own READMEs for the
platform-specific mechanism (native panic-to-exception conversion vs. a
non-poisoning WASM trap boundary).

## Null handling

Both backends translate every JSON `null` (top-level or nested) to the
real CBOR null byte (`0xf6`), matching `cratestack-codec-cbor`'s own
`Option::None` encoding — not the empty-array quirk (`0x80`) some CBOR
backends produce for a bare unit type. See either platform package's
README for detail.

## Contributing to this package (monorepo-local dev)

This package's own build (`tsc`) is pure TypeScript — it never needs a Rust
or wasm toolchain. But its `dependencies` are `@cratestack/cbor-node` and
`@cratestack/cbor-web`, which do. Within this monorepo, this package's
turbo `build` task deliberately does **not** build those two siblings
automatically (see `turbo.json`'s `@cratestack/cbor#build` override) — a
default dependency edge would force every toolchain-free environment
(including this repo's own `js` CI job) to compile native/wasm code just
to typecheck a thin re-export wrapper.

Practical effect: `pnpm turbo run build test lint --filter='./packages/cratestack-cbor'`
type-checks cleanly and passes lint anywhere, but its Node round-trip
tests (`tests/node.test.ts`) only run for real if `@cratestack/cbor-node`
is _already_ built — otherwise they skip (not fail) with a console
warning. For real coverage while developing, build the sibling first:

```sh
pnpm turbo run build --filter='./packages/cratestack-cbor-node'
pnpm turbo run build test lint --filter='./packages/cratestack-cbor'
```

Or just run the full unfiltered `pnpm turbo run build test lint` at the
repo root — that builds every package as its own top-level target
regardless of this edge, so the siblings are present and the tests run
for real.

## See Also

- `@cratestack/cbor-node` — the Node/native implementation (napi-rs). Its
  README lists the prebuilt platforms; glibc **and musl** (Alpine) Linux
  x64/arm64 are both covered since cratestack#850, so `createCborCodec()`
  under the `"node"` condition no longer fails to initialize on an Alpine
  base image. `win32-arm64` remains uncovered.
- `@cratestack/cbor-web` — the browser/WASM implementation (wasm-bindgen).
- `crates/cratestack-codec-cbor` — the underlying, unchanged Rust codec
  both implementations wrap.

## License

MIT

## Signed mode (`@cratestack/cbor/cose`)

`createCoseClient` seals requests and opens responses as COSE (ADR 0006), through `cratestack-cose`
compiled to WASM (browser) or the native addon (Node): all signing, hashing and the canonical query are
Rust's. The signer is a COSE_Mac0 session key (`{ type: "hmac" }`), an in-memory Ed25519 or P-256 key, or
an external callback for a non-extractable key:

```ts
import { createCoseClient, createSealedLink } from "@cratestack/cbor/cose";

const cose = await createCoseClient({
  audience: "payments",
  serverKeys: [{ alg: "ed25519", bytes: serverPublicKey }], // the static trust root
  signer: {
    type: "external",
    alg: "esp256",
    publicKey, // SEC1 point
    sign: async (toBeSigned) =>
      new Uint8Array(
        await crypto.subtle.sign({ name: "ECDSA", hash: "SHA-256" }, privateKey, toBeSigned),
      ),
  },
});
// RPC: new CratestackRpcRuntime(origin, { links: [createSealedLink({ cose, contracts: OP_CONTRACTS })] })
// REST: new CratestackRuntime(origin, { fetch: createSealedFetch({ cose, contracts: OP_CONTRACTS }) })
```

`cose` may be a function `({ route, method }) => CoseClient | undefined` to seal with Sign1 before a session,
Mac0 after it, and not at all for anonymous calls. Every failed verification rejects with a `CoseFailure`
whose `code` is `rejected` and whose message is empty.

**Pinning the server's keys at enrolment.** The enrolment response lists the thumbprints of the keys the server
signs responses with (`serverKeys`). Fetch the published key set and keep only those keys:

```ts
import { createCoseClient, fetchPinnedServerKeys } from "@cratestack/cbor/cose";

const serverKeys = await fetchPinnedServerKeys(origin, enrolment.serverKeys);
const cose = await createCoseClient({ signer, serverKeys, audience: "payments" });
```

It is the Rust client's `fetch_pinned_server_keys`: a `GET` of `/.well-known/cratestack/cose-keys`, no redirect, exactly
`application/cose-key-set`, at most 16 KiB. It throws a `ServerKeysError` (`bad-input`, `invalid-response` or `codec`)
for no pins, a malformed pin, a bad answer, a tampered set or a set with none of the pinned keys. A key that was
published but not pinned is never trusted.

**A sealed REST `GET` or `HEAD` is refused**, with a `CoseFailure` of code `misuse` before any `fetch`: the server
expects the COSE message as the request body, and `fetch` (browsers, Node) refuses a body on those methods
(cratestack#1407). Use the RPC transport for reads that must be sealed from TypeScript.
