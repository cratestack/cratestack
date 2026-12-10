// Resuming a signed stream (ADR 0006 section 6, cratestack#1019). A
// `@stream(resumable)` server puts a resume token in its checkpoints. The
// client keeps the last one that verified (`ResumeTracker`) and, after a drop,
// sends it back in `Cratestack-Resume` (`from`); the answer continues the
// chain, so the verifier starts at that checkpoint's count and hash. The server
// keeps no state: the checkpoint is its own signature over the position.
//
// This mirrors the Rust client's `ResumeToken` / `ResumeTracker` / `resuming`.
// It holds no crypto and no hash: a checkpoint is `{ frame, seq, hash }` as the
// verifier (Rust) produced it, and the only work here is base64url.
import { CoseFailure, type CoseResumeCheckpoint } from "@cratestack/ts-types";

/** The request header that carries the checkpoint to resume from. */
export const RESUME_HEADER = "cratestack-resume";

const RECORD = Symbol("cratestack.resume.record");
const ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/** Unpadded base64url (RFC 4648 section 5). */
function base64Url(bytes: Uint8Array): string {
  let out = "";
  for (let at = 0; at < bytes.length; at += 3) {
    const [a = 0, b = 0, c = 0] = [bytes[at], bytes[at + 1], bytes[at + 2]];
    const left = bytes.length - at;
    out += ALPHABET[a >> 2];
    out += ALPHABET[((a & 3) << 4) | (b >> 4)];
    if (left > 1) out += ALPHABET[((b & 15) << 2) | (c >> 6)];
    if (left > 2) out += ALPHABET[c & 63];
  }
  return out;
}

/** A checkpoint of a signed stream that verified and that a server will take
 *  back to continue the stream from: items `1..=seq` were authentic. */
export class ResumeToken {
  private constructor(private readonly kept: CoseResumeCheckpoint) {}

  /** A token from a checkpoint kept earlier (`CoseStreamOpener.resumeCheckpoint`,
   *  or another token's {@link checkpoint}, across a restart). Nothing is
   *  checked here: a checkpoint the server did not sign for the call is
   *  refused by it, and one with another count or hash by the verifier. */
  static fromCheckpoint(checkpoint: CoseResumeCheckpoint): ResumeToken {
    return new ResumeToken({
      frame: new Uint8Array(checkpoint.frame),
      seq: checkpoint.seq,
      hash: new Uint8Array(checkpoint.hash),
    });
  }

  /** The number of items the checkpoint covers: a resumed stream yields the
   *  items after them. */
  get seq(): number {
    return this.kept.seq;
  }

  /** The checkpoint behind the token, to keep it across a restart. */
  get checkpoint(): CoseResumeCheckpoint {
    return this.kept;
  }

  /** The value of `Cratestack-Resume`: base64url, no padding. */
  headerValue(): string {
    return base64Url(this.kept.frame);
  }
}

/**
 * Remembers the latest resumable checkpoint that verified on the streams it
 * was given to (`resume.tracker`). A checkpoint is recorded only once it
 * verified, and after the items it covers were handed to the stream's reader,
 * which may not have read them yet: read {@link latest} once the stream failed
 * or ended. A caller that stops reading early compares {@link ResumeToken.seq}
 * with the items it consumed.
 */
export class ResumeTracker {
  private kept: ResumeToken | undefined;

  /** The latest resumable checkpoint that verified. */
  latest(): ResumeToken | undefined {
    return this.kept;
  }

  /** @internal Called by the stream verifier only. */
  [RECORD](checkpoint: CoseResumeCheckpoint): void {
    this.kept = ResumeToken.fromCheckpoint(checkpoint);
  }
}

/** Records `checkpoint`, a verified one, in `tracker`. */
export function recordResume(tracker: ResumeTracker, checkpoint: CoseResumeCheckpoint): void {
  tracker[RECORD](checkpoint);
}

/** What a sealed stream carries for resuming. */
export interface SealedResume {
  /** Told of each checkpoint a later request may resume from. */
  readonly tracker?: ResumeTracker | undefined;
  /** Continue the stream `from` was verified in: the call sends
   *  `Cratestack-Resume` and the chain it reads verifies from `from`'s count
   *  and hash on. Use it for the one call that repeats the dropped stream
   *  (same operation, arguments and identity): the server refuses a checkpoint
   *  of another operation, query or principal, and a procedure that is not
   *  `@stream(resumable)` refuses the header. */
  readonly from?: ResumeToken | undefined;
}

/** The `Cratestack-Resume` header of a call that resumes, set on `headers`; a
 *  resume on a call that asks for no signed stream is `misuse`. */
export function applyResume(headers: Headers, resume: SealedResume | undefined): void {
  if (resume?.from !== undefined) headers.set(RESUME_HEADER, resume.from.headerValue());
}

/** `misuse` when `resume` continues a stream but the call asks for none. */
export function requireStream(chain: boolean, resume: SealedResume | undefined): void {
  if (!chain && resume?.from !== undefined) {
    throw new CoseFailure("misuse", "only a signed stream can be resumed");
  }
}
