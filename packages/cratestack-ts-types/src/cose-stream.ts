// Feeding a signed (chain-mode) stream to its verifier chunk by chunk (issue
// #1010, ADR 0006 section 11). Framing is TypeScript's, as the ADR says: the
// cbor-seq boundary scanner splits whatever a `fetch` body hands over into
// top-level items. Everything that decides whether an item is authentic, the
// hashes and the checkpoint signatures, is the `CoseStreamOpener`'s (Rust).
import { CborSeqBoundaryScanner } from "./cbor-seq.js";
import { CoseFailure, type CoseStreamEvent, type CoseStreamOpener } from "./cose.js";

/** The media type that asks for a signed stream and names one: the request's
 *  `Accept` carries it beside the COSE type, and the answer's `Content-Type`
 *  is it. Mirrors `cratestack_core::COSE_SEQ_MEDIA_TYPE`. */
export const COSE_SEQ_MEDIA_TYPE = "application/vnd.cratestack.cose-seq+cbor-seq";

/** The type of the items a chain covers. */
export const CBOR_SEQ_MEDIA_TYPE = "application/cbor-seq";

/** One item, with what the verifier made of it. */
export interface FedItem {
  readonly item: Uint8Array;
  readonly event: CoseStreamEvent;
}

/** Splits chunks into items and hands each to the opener. */
export class CoseChunkFeeder {
  private readonly scanner = new CborSeqBoundaryScanner();

  constructor(private readonly opener: CoseStreamOpener) {}

  /** Feed the next chunk (any size, a boundary may fall inside an item). Every
   *  complete item is verified in order; the result lists them. Throws a
   *  {@link CoseFailure} `rejected` at the first one that is not authentic. A
   *  chunk that is not valid cbor-seq framing rejects the same way: it cannot
   *  be what the server signed. */
  feed(chunk: Uint8Array): FedItem[] {
    let items: Uint8Array[];
    try {
      items = this.scanner.feedChunk(chunk);
    } catch {
      throw new CoseFailure("rejected", "");
    }
    return items.map((item) => ({ item, event: this.opener.frame(item) }));
  }

  /** The body ended. Throws `rejected` when it stopped inside an item, or
   *  before the terminal checkpoint verified. */
  finish(): void {
    if (this.scanner.pendingLength !== 0) {
      throw new CoseFailure("rejected", "");
    }
    this.opener.finish();
  }
}
