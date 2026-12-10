// Browser entry of `@cratestack/cbor/cose` (resolved by the `"browser"` and `"default"` conditions):
// the COSE signed transport over WASM. See
// `@cratestack/cbor-web/cose` for the API; `@cratestack/ts-types` has its types.

import { pinnedServerKeys } from "@cratestack/cbor-web/cose";
import {
  type FetchPinnedServerKeysOptions,
  fetchPinnedServerKeys as fetchPinned,
  pinServerKeys as pinKeys,
} from "./server-keys.js";

export { createCoseClient, pinnedServerKeys } from "@cratestack/cbor-web/cose";
export {
  COSE_KEY_SET_MEDIA_TYPE,
  COSE_KEYS_WELL_KNOWN_PATH,
  type FetchPinnedServerKeysOptions,
  MAX_KEY_SET_BYTES,
  ServerKeysError,
} from "./server-keys.js";

/** Fetch the server's COSE key set from `baseUrl` and pin it to `pins` (the
 *  enrolment response's `serverKeys`): the `serverKeys` for `createCoseClient`.
 *  See `server-keys.ts` for the rules; they are the Rust client's. */
export const fetchPinnedServerKeys = (
  baseUrl: string | URL,
  pins: readonly string[],
  options?: FetchPinnedServerKeysOptions,
) => fetchPinned(pinnedServerKeys, baseUrl, pins, options);

/** Pin already-fetched key set bytes to `pins`, with the same refusals. */
export const pinServerKeys = (keyset: Uint8Array, pins: readonly string[]) =>
  pinKeys(pinnedServerKeys, keyset, pins);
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
