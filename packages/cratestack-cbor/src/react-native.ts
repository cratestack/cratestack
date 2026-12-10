// React Native entry (resolved by the `"react-native"` condition of this
// package's root `exports["."]`). Metro checks that condition before
// `"browser"`/`"default"`, so without it a React Native app silently receives
// the wasm build and fails on device with a raw
// `ReferenceError: Property 'WebAssembly' doesn't exist` (cratestack#902).
//
// This is a deliberate stub: there is no React Native backend yet (#899
// decides how CBOR reaches React Native, #900 builds it). Until then the
// failure is loud and names the package: `createCborCodec()` rejects with a
// clear message. Replace the stub with the real backend when #900 lands.
import type { CratestackRpcCodec } from "@cratestack/ts-types";

export type { CborCodecOptions, CompactDirection, CompactKeys } from "@cratestack/cbor-web";

import type { CborCodecOptions, CompactKeys } from "@cratestack/cbor-web";

const UNSUPPORTED =
  "@cratestack/cbor has no React Native backend yet: its browser build needs WebAssembly, " +
  "which React Native / Expo Go does not provide, and its Node build needs native N-API. " +
  "See docs/react-native-compatibility.md in the cratestack repository, and cratestack#899 " +
  "for React Native support.";

/** Always rejects: there is no React Native CBOR backend yet. */
export function createCborCodec(_options?: CborCodecOptions): Promise<CratestackRpcCodec> {
  return Promise.reject(new Error(UNSUPPORTED));
}

/** Always rejects: there is no React Native CBOR backend yet. */
export function createCompactKeys(_tables: Uint8Array): Promise<CompactKeys> {
  return Promise.reject(new Error(UNSUPPORTED));
}
