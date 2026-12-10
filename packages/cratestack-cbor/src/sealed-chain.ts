// A signed `@stream` call at the `fetch` boundary (issue #1010, ADR 0006
// section 6): the request is sealed like any call and asks for
// `application/vnd.cratestack.cose-seq+cbor-seq`; the answer is bare items and
// signed checkpoints. Framing is the cbor-seq boundary scanner's (TypeScript);
// every hash and every checkpoint signature is the `CoseClient`'s (Rust,
// through `openStream`). This file holds no crypto: it moves bytes.
//
// What the reader downstream sees is the stream the unsigned path would have
// produced: `application/cbor-seq` items, and at the end either nothing (the
// producer finished) or the `Tag(48900)` error sentinel (it failed, and the
// error body inside it is the signed one). Checkpoints are consumed here.
//
// Items are released only after the checkpoint that covers them verified (the
// Rust client's default `Verified` consumption), so a reader never acts on an
// item that was tampered with, dropped, reordered or injected. A stream that
// does not verify errors the body with a `CoseFailure` `rejected`, and the
// items since the last checkpoint are never delivered. A stream cut short, with
// or without a clean close, errors the same way: it never ends as a success.
import {
  CBOR_SEQ_MEDIA_TYPE,
  type CoseCallBinding,
  CoseChunkFeeder,
  type CoseClient,
  CoseFailure,
  RPC_STREAM_ERROR_TAG,
} from "@cratestack/ts-types";
import { recordResume, type SealedResume } from "./sealed-resume.js";

const PAYLOAD_TYPE_HEADER = "cratestack-payload-type";
/** `Tag(48900)`, the head of the mid-stream error sentinel (`d9 bf 04`). */
const ERROR_SENTINEL = Uint8Array.of(0xd9, RPC_STREAM_ERROR_TAG >> 8, RPC_STREAM_ERROR_TAG & 0xff);
/** The most item bytes held waiting for a checkpoint, as the Rust client's
 *  `MAX_UNVERIFIED_BYTES`: a stream that never checkpoints is refused, not
 *  buffered without bound. */
const MAX_UNVERIFIED_BYTES = 16 * 1024 * 1024;

/**
 * The stream `response` (the answer to the sealed `sealed`, bound as `binding`)
 * as a `Response` of verified cbor-seq items. `resume.from` is the checkpoint the
 * request resumed (the chain continues from it); `resume.tracker` is told of each
 * resumable checkpoint once it verified and its items were released.
 */
export function verifiedStream(
  cose: CoseClient,
  response: Response,
  binding: CoseCallBinding,
  sealed: Uint8Array,
  resume?: SealedResume,
): Response {
  const source = response.body;
  if (source === null) {
    throw new CoseFailure("rejected", "");
  }
  const opener = cose.openStream(
    binding,
    sealed,
    response.status,
    response.headers.get(PAYLOAD_TYPE_HEADER) ?? undefined,
    resume?.from?.checkpoint,
  );
  const feeder = new CoseChunkFeeder(opener);
  const reader = source.getReader();
  let pending: Uint8Array[] = [];
  let held = 0;
  const body = new ReadableStream<Uint8Array>({
    async pull(controller) {
      try {
        // Read until something is delivered, or the body ends (a pull that
        // enqueues nothing is never called again).
        for (;;) {
          const chunk = await reader.read();
          if (chunk.done) {
            feeder.finish();
            controller.close();
            return;
          }
          let delivered = false;
          let checkpointed = false;
          for (const { item, event } of feeder.feed(chunk.value)) {
            if (event.kind === "item") {
              held += item.length;
              if (held > MAX_UNVERIFIED_BYTES) throw new CoseFailure("rejected", "");
              pending.push(item);
              continue;
            }
            checkpointed = true;
            for (const covered of pending) controller.enqueue(covered);
            delivered ||= pending.length > 0;
            pending = [];
            held = 0;
            if (event.kind === "end" && event.failed !== undefined) {
              controller.enqueue(Uint8Array.of(...ERROR_SENTINEL, ...event.failed));
              delivered = true;
            }
          }
          // After the items a checkpoint covers were handed over; only a
          // checkpoint that verified is ever the opener's.
          const kept = checkpointed ? opener.resumeCheckpoint : undefined;
          if (resume?.tracker !== undefined && kept !== undefined) {
            recordResume(resume.tracker, kept);
          }
          if (delivered) return;
        }
      } catch (error) {
        await reader.cancel().catch(() => undefined);
        controller.error(error instanceof CoseFailure ? error : new CoseFailure("rejected", ""));
      }
    },
    cancel: (reason) => reader.cancel(reason),
  });
  const headers = new Headers(response.headers);
  for (const name of ["content-length", "content-encoding", PAYLOAD_TYPE_HEADER]) {
    headers.delete(name);
  }
  headers.set("content-type", CBOR_SEQ_MEDIA_TYPE);
  return new Response(body, {
    status: response.status,
    statusText: response.statusText,
    headers,
  });
}
