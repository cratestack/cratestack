// Fetch the server's published COSE keys and pin them at enrolment (ADR 0006
// section 8, cratestack#1012): the TypeScript twin of the Rust client's
// `fetch_pinned_server_keys`, with the same rules and the same refusals.
//
// The enrolment response carries the thumbprints of the keys the server signs
// responses with (`serverKeys`). The key set fetched from the well-known path
// is only a transport for key bytes: a key is trusted because its thumbprint
// was pinned, never because it was served. The thumbprint, the key set decoder
// and the pin match are `cratestack-cose`'s (Rust, through `pinnedServerKeys`);
// this file does the HTTP and the checks that precede and surround it.
import { CoseFailure, type CoseServerKey } from "@cratestack/ts-types";

/** Where a server publishes its response-signing keys. */
export const COSE_KEYS_WELL_KNOWN_PATH = "/.well-known/cratestack/cose-keys";
/** The media type of a COSE_KeySet (IANA). */
export const COSE_KEY_SET_MEDIA_TYPE = "application/cose-key-set";
/** The most bytes of key set read (a set holds at most 32 keys of under 100
 *  bytes each), as the Rust client's `MAX_KEY_SET_BYTES`. */
export const MAX_KEY_SET_BYTES = 16 * 1024;

/** Why fetching or pinning the server's keys failed. `bad-input`: nothing was
 *  pinned at enrolment, or the base URL is unusable. `invalid-response`: the
 *  answer is not a `200`-class `application/cose-key-set` within the size
 *  cap (nothing is pinned). `codec`: a pin is malformed, the key set is not a
 *  valid COSE_KeySet, or none of its keys is pinned. These are the Rust
 *  client's `BadInput`, `InvalidResponse` and `Codec`. */
export class ServerKeysError extends Error {
  readonly code: "bad-input" | "invalid-response" | "codec";

  constructor(code: ServerKeysError["code"], message: string) {
    super(message);
    this.name = "ServerKeysError";
    this.code = code;
  }
}

/** `CoseModule.pinnedServerKeys`: the Rust key set decoder and pin match. */
export type PinServerKeys = (
  keyset: Uint8Array,
  pins: readonly string[],
) => Promise<CoseServerKey[]>;

export interface FetchPinnedServerKeysOptions {
  /** The `fetch` to use; default the global one. */
  readonly fetch?: typeof fetch | undefined;
  /** Extra request init (a `signal`, a dispatcher). `method`, `headers` and
   *  `redirect` are not overridable: the request is a plain `GET` that asks for
   *  `application/cose-key-set` and follows no redirect. */
  readonly init?: Omit<RequestInit, "method" | "headers" | "redirect" | "body"> | undefined;
}

const PIN = /^[A-Za-z0-9_-]{43}$/;

/** A pin is a 32-byte thumbprint as 43 characters of unpadded base64url
 *  (43 characters carry 258 bits, so the last one must leave the two spare
 *  bits zero, as a strict decoder requires). */
function validPin(pin: string): boolean {
  return PIN.test(pin) && "AEIMQUYcgkosw048".includes(pin.charAt(42));
}

function checkPins(pins: readonly string[]): void {
  if (pins.length === 0) {
    throw new ServerKeysError("bad-input", "the enrolment response pinned no server keys");
  }
  if (!pins.every(validPin)) {
    throw new ServerKeysError("codec", "invalid key pin");
  }
}

/**
 * Pin `keyset` (the bytes served at the well-known path) to `pins` (the
 * enrolment response's server key thumbprints): the `serverKeys` for
 * `createCoseClient`. Refused with `bad-input` when `pins` is empty (the
 * server pinned nothing, so there is nothing to trust) and with `codec` when a
 * pin is malformed, the set is not a valid COSE_KeySet, or none of its keys is
 * pinned.
 */
export async function pinServerKeys(
  pin: PinServerKeys,
  keyset: Uint8Array,
  pins: readonly string[],
): Promise<CoseServerKey[]> {
  checkPins(pins);
  try {
    return await pin(keyset, pins);
  } catch (error) {
    if (error instanceof CoseFailure) {
      throw new ServerKeysError("codec", error.message);
    }
    throw error;
  }
}

/**
 * Fetch the key set from `baseUrl` (the service's origin and mount prefix, if
 * any) and pin it to `pins`. The answer must be a success of exactly
 * `application/cose-key-set` of at most {@link MAX_KEY_SET_BYTES}; anything
 * else is `invalid-response` and nothing is pinned. A redirect is not followed.
 * Bad pins are refused before any request is made.
 */
export async function fetchPinnedServerKeys(
  pin: PinServerKeys,
  baseUrl: string | URL,
  pins: readonly string[],
  options: FetchPinnedServerKeysOptions = {},
): Promise<CoseServerKey[]> {
  checkPins(pins);
  const base = new URL(baseUrl);
  if (!base.pathname.endsWith("/")) base.pathname = `${base.pathname}/`;
  const url = new URL(COSE_KEYS_WELL_KNOWN_PATH.slice(1), base);
  const fetchFn = options.fetch ?? fetch;
  const response = await fetchFn(url, {
    ...options.init,
    method: "GET",
    redirect: "manual",
    headers: { accept: COSE_KEY_SET_MEDIA_TYPE },
  });
  if (!response.ok) {
    throw new ServerKeysError(
      "invalid-response",
      `the key set request answered ${response.status}`,
    );
  }
  const mediaType = (response.headers.get("content-type") ?? "").split(";")[0]?.trim();
  if (mediaType !== COSE_KEY_SET_MEDIA_TYPE) {
    throw new ServerKeysError("invalid-response", "the key set is not application/cose-key-set");
  }
  return pinServerKeys(pin, await readCapped(response), pins);
}

async function readCapped(response: Response): Promise<Uint8Array> {
  const tooBig = () =>
    new ServerKeysError("invalid-response", `the key set exceeds ${MAX_KEY_SET_BYTES} bytes`);
  if (response.body === null) return new Uint8Array();
  const reader = response.body.getReader();
  const chunks: Uint8Array[] = [];
  let length = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    length += value.length;
    if (length > MAX_KEY_SET_BYTES) {
      await reader.cancel().catch(() => undefined);
      throw tooBig();
    }
    chunks.push(value);
  }
  const bytes = new Uint8Array(length);
  let at = 0;
  for (const chunk of chunks) {
    bytes.set(chunk, at);
    at += chunk.length;
  }
  return bytes;
}
