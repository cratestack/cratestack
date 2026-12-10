// The generated RPC client's `batchSeq()` (cratestack#1000) against a real HTTP
// server on the real `@cratestack/cbor`. The server decodes the request body as
// a CBOR sequence (one `RpcRequest` per item, `Content-Type: application/cbor-seq`),
// holds the second answer back until the client has the first (a client that
// buffers deadlocks), and covers a partial failure, the in-band limit error
// after answered frames, a refusal, a truncated answer and a buffered answer.
import { createServer, type IncomingMessage, type ServerResponse } from "node:http";
import type { AddressInfo } from "node:net";
import { createCborCodec } from "@cratestack/cbor";

// `LAYOUT=swr` runs the `--swr` layout's own copy of the runtime.
const dir = process.env["LAYOUT"] === "swr" ? "./src/swr" : "./src";
const { CborSeqBoundaryScanner } = (await import(`${dir}/cbor-seq.js`)) as typeof import("./src/cbor-seq.js");
const { CratestackRpcError, CratestackRpcRuntime, CratestackRpcStreamError, CratestackRpcTransportError } = (await import(
  `${dir}/runtime.js`
)) as typeof import("./src/runtime.js");

function check(condition: unknown, message: string): asserts condition {
  if (!condition) {
    throw new Error(message);
  }
}

const cbor = await createCborCodec();
const enc = (value: unknown): Buffer => Buffer.from(cbor.encode(value) as Uint8Array);
const errorItem = (code: string, message: string): Buffer => Buffer.concat([Buffer.from([0xd9, 0xbf, 0x04]), enc({ code, message })]);
const answer = (id: number): Buffer => enc({ id, output: { echoed: id } });

async function collect<T>(iterable: AsyncIterable<T>): Promise<T[]> {
  const out: T[] = [];
  for await (const value of iterable) {
    out.push(value);
  }
  return out;
}

async function rejects(promise: Promise<unknown>): Promise<unknown> {
  try {
    await promise;
  } catch (error) {
    return error;
  }
  throw new Error("expected a rejection");
}

let scenario = "";
let release: () => void = () => undefined;
const seen: { contentType: string; accept: string; frames: any[]; pending: number; url: string }[] = [];

async function readBody(request: IncomingMessage): Promise<Buffer> {
  const chunks: Buffer[] = [];
  for await (const chunk of request) {
    chunks.push(chunk as Buffer);
  }
  return Buffer.concat(chunks);
}

const seq = { "Content-Type": "application/cbor-seq" };

async function respond(response: ServerResponse): Promise<void> {
  switch (scenario) {
    case "incremental": {
      const gate = new Promise<void>((resolve) => (release = resolve));
      response.writeHead(200, seq);
      response.write(answer(1));
      await gate; // released by the client once it has answer 1
      response.write(answer(2));
      response.end();
      return;
    }
    case "limit": {
      response.writeHead(200, seq);
      response.end(Buffer.concat([answer(1), answer(2), errorItem("invalid_argument", "batch exceeds maximum of 1000 items")]));
      return;
    }
    case "truncated": {
      const second = answer(2);
      response.writeHead(200, seq);
      response.end(Buffer.concat([answer(1), second.subarray(0, second.length - 2)]));
      return;
    }
    case "refused": {
      response.writeHead(401, { "Content-Type": "application/cbor" });
      response.end(enc({ code: "unauthenticated", message: "no" }));
      return;
    }
    case "buffered": {
      response.writeHead(200, { "Content-Type": "application/cbor" });
      response.end(enc([{ id: 1, output: { echoed: 1 } }]));
      return;
    }
    default: {
      response.writeHead(200, seq);
      response.end(Buffer.concat(seen.at(-1)!.frames.map((frame) => answer(frame.id))));
    }
  }
}

const server = createServer(async (request, response) => {
  const body = await readBody(request);
  const scanner = new CborSeqBoundaryScanner();
  const frames = scanner.feedChunk(new Uint8Array(body)).map((item) => cbor.decode(item) as any);
  seen.push({
    contentType: String(request.headers["content-type"] ?? ""),
    accept: String(request.headers["accept"] ?? ""),
    frames,
    pending: scanner.pendingLength,
    url: request.url ?? "",
  });
  await respond(response);
});
await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
const origin = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
const runtime = new CratestackRpcRuntime(origin, { codec: cbor });
const frames = [1, 2, 3].map((id) => ({ id, op: "procedure.ping", input: { args: { message: `m${id}` } } }));

try {
  // The body is one CBOR item per frame, with the cbor-seq type both ways.
  scenario = "echo";
  const echoed = await collect(runtime.batchSeq(frames));
  check(echoed.map((f) => f.id).join() === "1,2,3", `answers in order: ${JSON.stringify(echoed)}`);
  const sent = seen.at(-1)!;
  check(sent.url === "/api/rpc/batch", `posted to the batch route, got ${sent.url}`);
  check(sent.contentType === "application/cbor-seq", `Content-Type ${sent.contentType}`);
  check(sent.accept === "application/cbor-seq", `Accept ${sent.accept}`);
  check(sent.pending === 0 && sent.frames.length === 3, "three whole items, nothing left over");
  check(sent.frames[2].op === "procedure.ping" && sent.frames[2].input.args.message === "m3", "frames carry op and input");

  // An empty batch sends an empty body and gets an empty sequence.
  scenario = "echo";
  check((await collect(runtime.batchSeq([]))).length === 0, "empty batch");

  // The first answer is yielded before the server has sent the second.
  scenario = "incremental";
  const seen1: number[] = [];
  for await (const frame of runtime.batchSeq(frames)) {
    seen1.push(frame.id);
    if (frame.id === 1) {
      release();
    }
  }
  check(seen1.join() === "1,2", `incremental answers: ${seen1}`);

  // An in-band error ends the stream after the frames answered before it.
  scenario = "limit";
  const got: number[] = [];
  const limitError = await rejects(
    (async () => {
      for await (const frame of runtime.batchSeq(frames)) {
        got.push(frame.id);
      }
    })(),
  );
  check(got.join() === "1,2", `frames before the error stand: ${got}`);
  check(limitError instanceof CratestackRpcStreamError, `typed stream error, got ${limitError}`);
  check((limitError as CratestackRpcStreamError).message.includes("maximum of 1000"), "the server's message");

  scenario = "truncated";
  const truncated = await rejects(collect(runtime.batchSeq(frames)));
  check(truncated instanceof CratestackRpcTransportError, `truncated answer: ${truncated}`);

  scenario = "refused";
  const refused = await rejects(collect(runtime.batchSeq(frames)));
  check(refused instanceof CratestackRpcError && refused.status === 401, `refusal: ${refused}`);

  scenario = "buffered";
  const buffered = await rejects(collect(runtime.batchSeq(frames)));
  check(buffered instanceof CratestackRpcTransportError, `a buffered answer is not a sequence: ${buffered}`);

  // The buffered array form is untouched.
  scenario = "buffered";
  const array = await runtime.batch(frames);
  check(array.length === 1 && array[0]!.id === 1, "batch() still reads an array");
  check(seen.at(-1)!.contentType === "application/cbor", "batch() still sends application/cbor");
  console.log("RPC_BATCH_SEQ_OK");
} finally {
  server.close();
}
