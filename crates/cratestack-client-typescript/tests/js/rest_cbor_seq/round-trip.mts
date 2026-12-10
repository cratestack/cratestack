// The generated REST client's `<procedure>Stream` against a real HTTP server on
// the real `@cratestack/cbor` (cratestack#997). The server holds item 2 back
// until the client has seen item 1, so a client that buffers would deadlock
// (and time out); it also covers the in-band error item, a truncated body,
// garbage bytes, a refusal before the first item, a buffered fallback, an early
// stop, an abort and a `Bytes[]` list. `LAYOUT=swr` runs the `--swr` layout's
// plain `ticksStream(runtime, ...)` over its own runtime copy.
import { createServer, type IncomingMessage, type ServerResponse } from "node:http";
import type { AddressInfo } from "node:net";
import { createCborCodec } from "@cratestack/cbor";
import { Decimal } from "decimal.js";

const swr = process.env["LAYOUT"] === "swr";
const runtimeModule = (await import(swr ? "./src/swr/runtime.js" : "./src/runtime.js")) as typeof import("./src/runtime.js");
const { CratestackHttpError, CratestackRestStreamError, CratestackRestTransportError, CratestackRuntime } = runtimeModule;
type Runtime = InstanceType<typeof CratestackRuntime>;
const procedures = swr
  ? ((await import("./src/swr/procedures.js")) as unknown as Record<string, (runtime: Runtime, args: unknown, options?: object) => AsyncIterable<unknown>>)
  : undefined;
const clientModule = swr ? undefined : ((await import("./src/client.js")) as typeof import("./src/client.js"));

function check(condition: unknown, message: string): asserts condition {
  if (!condition) {
    throw new Error(message);
  }
}

const cbor = await createCborCodec();
const enc = (value: unknown): Buffer => Buffer.from(cbor.encode(value) as Uint8Array);
// `Tag(48900, {code, message})`: header 0xd9 0xbf 0x04, then the body.
const errorItem = (code: string, message: string): Buffer => Buffer.concat([Buffer.from([0xd9, 0xbf, 0x04]), enc({ code, message })]);
const item = (id: number): Buffer => enc({ id, label: `item-${id}`, amount: String(id) + ".50" });
const tick = (): Promise<void> => new Promise((resolve) => setTimeout(resolve, 10));

/** Call the streamed procedure through whichever surface this layout has. */
function stream(runtime: Runtime, name: string, args: unknown, options: object = {}): AsyncIterable<any> {
  if (procedures !== undefined) {
    return procedures[`${name}Stream`]!(runtime, args, options);
  }
  const api = new clientModule!.ProceduresApi(runtime) as unknown as Record<string, (a: unknown, o: object) => AsyncIterable<unknown>>;
  return api[`${name}Stream`]!(args, options);
}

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

interface Seen {
  url: string;
  accept: string;
  contentType: string;
  body: string;
}
const seen: Seen[] = [];
// A scenario is picked by the last path segment (`/ticks` -> the `scenario` set
// by the test just before the call).
let scenario = "";
let firstItemSeen: () => void = () => undefined;
let clientGone: () => void = () => undefined;

async function readBody(request: IncomingMessage): Promise<string> {
  const chunks: Buffer[] = [];
  for await (const chunk of request) {
    chunks.push(chunk as Buffer);
  }
  return Buffer.concat(chunks).toString();
}

const seqHead = { "Content-Type": "application/cbor-seq" };

async function respond(response: ServerResponse): Promise<void> {
  switch (scenario) {
    case "incremental": {
      const gate = new Promise<void>((resolve) => (firstItemSeen = resolve));
      response.writeHead(200, seqHead);
      response.write(item(1));
      await gate; // released by the client once it has item 1
      response.write(item(2));
      response.end();
      return;
    }
    case "split": {
      // One item cut in the middle of its map, then the rest with the next item.
      const bytes = Buffer.concat([item(1), item(2)]);
      response.writeHead(200, seqHead);
      for (let i = 0; i < bytes.length; i += 3) {
        response.write(bytes.subarray(i, i + 3));
        await tick();
      }
      response.end();
      return;
    }
    case "error-item": {
      response.writeHead(200, seqHead);
      response.write(Buffer.concat([item(1), item(2), errorItem("INTERNAL", "boom"), item(3)]));
      response.end();
      return;
    }
    case "truncated": {
      const second = item(2);
      response.writeHead(200, seqHead);
      response.write(Buffer.concat([item(1), second.subarray(0, second.length - 2)]));
      response.end();
      return;
    }
    case "reset": {
      response.writeHead(200, seqHead);
      response.write(item(1));
      await tick();
      response.socket?.destroy();
      return;
    }
    case "garbage": {
      response.writeHead(200, seqHead);
      response.write(Buffer.concat([item(1), Buffer.from([0xff, 0xff, 0xff])]));
      response.end();
      return;
    }
    case "reserved-header": {
      response.writeHead(200, seqHead);
      response.end(Buffer.from([0x1c, 0x00]));
      return;
    }
    case "bad-text": {
      response.writeHead(200, seqHead);
      response.end(Buffer.from([0x62, 0xff, 0xfe]));
      return;
    }
    case "refused": {
      // What the server sends for a refusal when cbor-seq was asked for.
      response.writeHead(403, seqHead);
      response.end(enc({ code: "FORBIDDEN", message: "no" }));
      return;
    }
    case "refused-json": {
      response.writeHead(500, { "Content-Type": "application/json" });
      response.end(JSON.stringify({ code: "INTERNAL", message: "down" }));
      return;
    }
    case "buffered-json": {
      response.writeHead(200, { "Content-Type": "application/json" });
      response.end(JSON.stringify([{ id: 1, label: "a", amount: "1.50" }, { id: 2, label: "b", amount: "2.50" }]));
      return;
    }
    case "buffered-cbor": {
      response.writeHead(200, { "Content-Type": "application/cbor" });
      response.end(enc([{ id: 1, label: "a", amount: "1.50" }]));
      return;
    }
    case "empty": {
      response.writeHead(204);
      response.end();
      return;
    }
    case "not-a-list": {
      response.writeHead(200, { "Content-Type": "application/json" });
      response.end(JSON.stringify({ id: 1 }));
      return;
    }
    case "no-end": {
      // Never ends: the client stops after item 1 and the server sees the close.
      response.writeHead(200, seqHead);
      response.on("close", () => clientGone());
      response.write(item(1));
      return;
    }
    case "bytes": {
      response.writeHead(200, seqHead);
      response.end(Buffer.concat([enc(new Uint8Array([1, 2])), enc(new Uint8Array([3]))]));
      return;
    }
    default:
      response.writeHead(500);
      response.end();
  }
}

const server = createServer(async (request, response) => {
  seen.push({
    url: request.url ?? "",
    accept: String(request.headers["accept"] ?? ""),
    contentType: String(request.headers["content-type"] ?? ""),
    body: await readBody(request),
  });
  if (String(request.headers["accept"]) === "application/json") {
    // The buffered call, to prove it is unchanged.
    response.writeHead(200, { "Content-Type": "application/json" });
    response.end(JSON.stringify([{ id: 1, label: "a", amount: "1.50" }]));
    return;
  }
  await respond(response);
});
await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
const origin = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
const runtime = new CratestackRuntime(origin);

try {
  // 1. The first item is seen before the server has produced the last.
  scenario = "incremental";
  const ids: number[] = [];
  for await (const value of stream(runtime, "ticks", { count: 2 })) {
    ids.push(value.id);
    if (ids.length === 1) {
      firstItemSeen();
      check(value.amount instanceof Decimal && value.amount.toString() === "1.5", `Decimal not revived: ${String(value.amount)}`);
    }
  }
  check(ids.join() === "1,2", `incremental ids ${ids.join()}`);
  const request = seen.at(-1)!;
  check(request.accept === "application/cbor-seq", `Accept was ${request.accept}`);
  check(request.contentType === "application/json", `Content-Type was ${request.contentType}`);
  check(JSON.parse(request.body).count === 2, `body was ${request.body}`);
  check(request.url.endsWith("/ticks"), `url was ${request.url}`);

  // 2. Chunk boundaries that fall inside an item.
  scenario = "split";
  check((await collect(stream(runtime, "ticks", { count: 2 }))).map((v) => v.id).join() === "1,2", "split chunks");

  // 3. An in-band error item: earlier items arrive, then a typed error, and the
  //    item after the sentinel is never read.
  scenario = "error-item";
  const got: number[] = [];
  let failure: unknown;
  try {
    for await (const value of stream(runtime, "ticks", { count: 3 })) {
      got.push(value.id);
    }
  } catch (error) {
    failure = error;
  }
  check(got.join() === "1,2", `items before the error: ${got.join()}`);
  check(failure instanceof CratestackRestStreamError, `error was ${String(failure)}`);
  check(failure.code === "INTERNAL" && failure.body.message === "boom", `error body ${JSON.stringify(failure.body)}`);

  // 4. A body that stops inside an item, a reset connection and garbage.
  scenario = "truncated";
  const truncated = await rejects(collect(stream(runtime, "ticks", { count: 2 })));
  check(truncated instanceof CratestackRestTransportError && /truncated/.test(truncated.message), `truncated: ${String(truncated)}`);
  scenario = "reset";
  const reset = await rejects(collect(stream(runtime, "ticks", { count: 2 })));
  check(reset instanceof CratestackRestTransportError, `reset: ${String(reset)}`);
  for (const bad of ["garbage", "reserved-header", "bad-text"]) {
    scenario = bad;
    const error = await rejects(collect(stream(runtime, "ticks", { count: 2 })));
    check(error instanceof CratestackRestTransportError && /malformed/.test(error.message), `${bad}: ${String(error)}`);
  }

  // 5. A refusal before the first item is the same error a buffered call throws.
  for (const [name, status, code] of [["refused", 403, "FORBIDDEN"], ["refused-json", 500, "INTERNAL"]] as const) {
    scenario = name;
    const error = await rejects(collect(stream(runtime, "ticks", { count: 1 })));
    check(error instanceof CratestackHttpError && error.status === status && error.code === code, `${name}: ${String(error)}`);
  }

  // 6. A server that answers with one buffered array is replayed.
  scenario = "buffered-json";
  const fromJson = await collect(stream(runtime, "listItems", { limit: 2 }));
  check(fromJson.map((v) => v.id).join() === "1,2" && fromJson[0].amount instanceof Decimal, "buffered JSON replay");
  scenario = "buffered-cbor";
  check((await collect(stream(runtime, "listItems", { limit: 1 }))).length === 1, "buffered CBOR replay");
  scenario = "empty";
  check((await collect(stream(runtime, "ticks", { count: 0 }))).length === 0, "204 yields nothing");
  scenario = "not-a-list";
  check((await rejects(collect(stream(runtime, "ticks", { count: 1 })))) instanceof CratestackRestTransportError, "non-array body");

  // 7. Stopping early cancels the response.
  scenario = "no-end";
  const closed = new Promise<void>((resolve) => (clientGone = resolve));
  for await (const value of stream(runtime, "ticks", { count: 1 })) {
    check(value.id === 1, "first item");
    break;
  }
  await Promise.race([closed, new Promise((_, reject) => setTimeout(() => reject(new Error("server never saw the close")), 5000))]);

  // 8. An abort passes through as the abort, not as a transport error.
  scenario = "no-end";
  const controller = new AbortController();
  const aborted = await rejects(
    (async () => {
      for await (const _ of stream(runtime, "ticks", { count: 1 }, { signal: controller.signal })) {
        controller.abort();
      }
    })(),
  );
  check(!(aborted instanceof CratestackRestTransportError) && (aborted as Error).name === "AbortError", `abort: ${String(aborted)}`);

  // 9. `Bytes[]` items are single byte strings.
  scenario = "bytes";
  const blobs = await collect(stream(runtime, "blobs", { count: 2 }));
  check(blobs.length === 2 && blobs[0] instanceof Uint8Array && Array.from(blobs[1]).join() === "3", "Bytes[] items");

  // 10. A CBOR codec on the request still streams, and sends a CBOR body.
  scenario = "split";
  const cborRuntime = new CratestackRuntime(origin, { codec: "cbor" });
  check((await collect(stream(cborRuntime, "ticks", { count: 2 }))).length === 2, "codec cbor stream");
  check(seen.at(-1)!.contentType === "application/cbor" && seen.at(-1)!.accept === "application/cbor-seq", "codec cbor headers");

  // 11. The buffered call is unchanged: JSON in, JSON out.
  if (!swr) {
    const listed = await new clientModule!.ProceduresApi(runtime).listItems({ limit: 1 });
    check(seen.at(-1)!.accept === "application/json" && listed.length === 1, "buffered call changed");
  }
  console.log("REST_CBOR_SEQ_OK");
} finally {
  server.closeAllConnections();
  server.close();
}
