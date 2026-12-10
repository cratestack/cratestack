// Browser entry of `@cratestack/cbor/cose` (resolved by the `"browser"` and `"default"` conditions):
// the COSE signed transport over WASM. See
// `@cratestack/cbor-web/cose` for the API; `@cratestack/ts-types` has its types.

export { createCoseClient, pinnedServerKeys } from "@cratestack/cbor-web/cose";
export type {
  CoseAlgName,
  CoseCallBinding,
  CoseClient,
  CoseClientOptions,
  CoseExternalSign,
  CoseOpened,
  CoseServerKey,
  CoseSignerOptions,
  CoseStreamEvent,
  CoseStreamOpener,
} from "@cratestack/ts-types";
export { CoseChunkFeeder, CoseFailure } from "@cratestack/ts-types";
export type { CoseClientSource, OpContracts, SealedSubscriptions } from "./sealed.js";
export {
  createSealedFetch,
  createSealedLink,
  createSealedStreamLink,
  createSealedSubscriptions,
  SealRequired,
  UnsignedFramesRefused,
} from "./sealed.js";
