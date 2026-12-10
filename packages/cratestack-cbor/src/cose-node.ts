// Node entry of `@cratestack/cbor/cose` (resolved by the `"node"` condition):
// the COSE signed transport over the native addon. See
// `@cratestack/cbor-node/cose` for the API; `@cratestack/ts-types` has its types.

export { createCoseClient, pinnedServerKeys } from "@cratestack/cbor-node/cose";
export type {
  CoseAlgName,
  CoseCallBinding,
  CoseClient,
  CoseClientOptions,
  CoseExternalSign,
  CoseOpened,
  CoseResumeCheckpoint,
  CoseServerKey,
  CoseSignerOptions,
  CoseStreamEvent,
  CoseStreamOpener,
} from "@cratestack/ts-types";
export { CoseChunkFeeder, CoseFailure } from "@cratestack/ts-types";
export type {
  CoseClientSource,
  OpContracts,
  SealedResume,
  SealedSubscriptions,
} from "./sealed.js";
export {
  createSealedFetch,
  createSealedLink,
  createSealedStreamLink,
  createSealedSubscriptions,
  RESUME_HEADER,
  ResumeToken,
  ResumeTracker,
  SealRequired,
  UnsignedFramesRefused,
} from "./sealed.js";
