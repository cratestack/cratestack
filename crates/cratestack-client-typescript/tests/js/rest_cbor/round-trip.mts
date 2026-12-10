// The generated REST runtime against a real HTTP server on the real
// `@cratestack/cbor`: `codec: "cbor"` round-trips a model (a `Bytes` field as
// a CBOR byte string) in both directions, a CBOR error body is decoded into a
// `CratestackHttpError`, a custom codec object is honoured, and the default
// runtime still speaks JSON.
import { createServer, type IncomingMessage } from "node:http";
import type { AddressInfo } from "node:net";
import { createCborCodec } from "@cratestack/cbor";
import { BlobApi } from "./src/client.js";

// `RUNTIME` picks the `--swr` layout's own copy of the runtime.
const runtimePath = process.env["RUNTIME"] ?? "./src/runtime.js";
const { CratestackHttpError, CratestackRuntime } = (await import(runtimePath)) as typeof import("./src/runtime.js");

function check(condition: unknown, message: string): asserts condition {
  if (!condition) {
    throw new Error(message);
  }
}

const cbor = await createCborCodec();

interface Seen {
  method: string;
  url: string;
  accept: string;
  contentType: string;
  body: Uint8Array;
}
const seen: Seen[] = [];

async function readBody(request: IncomingMessage): Promise<Uint8Array> {
  const chunks: Buffer[] = [];
  for await (const chunk of request) {
    chunks.push(chunk as Buffer);
  }
  return new Uint8Array(Buffer.concat(chunks));
}

const server = createServer(async (request, response) => {
  const record: Seen = {
    method: request.method ?? "",
    url: request.url ?? "",
    accept: String(request.headers["accept"] ?? ""),
    contentType: String(request.headers["content-type"] ?? ""),
    body: await readBody(request),
  };
  seen.push(record);
  const wantsCbor = record.accept === "application/cbor";
  const send = (status: number, value: unknown): void => {
    if (wantsCbor) {
      response.writeHead(status, { "Content-Type": "application/cbor" });
      response.end(Buffer.from(cbor.encode(value) as Uint8Array));
    } else {
      response.writeHead(status, { "Content-Type": "application/json" });
      response.end(JSON.stringify(value));
    }
  };
  if (record.url.endsWith("/missing")) {
    send(404, { code: "NOT_FOUND", message: "no such blob" });
  } else if (record.method === "POST") {
    const input = (wantsCbor ? cbor.decode(record.body) : JSON.parse(Buffer.from(record.body).toString())) as {
      id: number;
      name: string;
      data?: unknown;
    };
    // Echo the model back; a CBOR client's bytes arrive here as a byte string.
    send(201, { id: input.id, name: input.name, data: input.data ?? null });
  } else {
    send(200, { id: 7, name: "seven", data: wantsCbor ? new Uint8Array([9, 8, 7]) : [9, 8, 7] });
  }
});
await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
const origin = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;

try {
  // CBOR on the wire, both ways.
  const api = new BlobApi(new CratestackRuntime(origin, { codec: "cbor" }));
  const created = await api.create({ id: 1, name: "one", data: new Uint8Array([1, 2, 3]) });
  const post = seen.at(-1)!;
  check(post.accept === "application/cbor", `Accept was ${post.accept}`);
  check(post.contentType === "application/cbor", `Content-Type was ${post.contentType}`);
  const sentBody = cbor.decode(post.body) as { data: unknown };
  check(sentBody.data instanceof Uint8Array, "request Bytes must travel as a CBOR byte string");
  check(post.body[0]! >> 5 === 5, "request body must be a CBOR map, not JSON text");
  check(created.id === 1 && created.name === "one", `created decoded as ${JSON.stringify(created)}`);
  check(
    created.data instanceof Uint8Array && Array.from(created.data).join() === "1,2,3",
    `response Bytes decoded as ${String(created.data)}`,
  );

  const got = await api.get("7");
  check(seen.at(-1)!.accept === "application/cbor", "GET must ask for CBOR");
  check(got.name === "seven" && Array.from(got.data as Uint8Array).join() === "9,8,7", "GET decoded wrongly");

  // A CBOR error body becomes a typed error.
  try {
    await api.get("missing");
    check(false, "a 404 must throw");
  } catch (error) {
    check(error instanceof CratestackHttpError, `threw ${String(error)}`);
    check(error.status === 404 && error.code === "NOT_FOUND", `error was ${error.status} ${error.code}`);
  }

  // A custom codec object is used as is.
  let encoded = 0;
  const counting = {
    contentType: "application/cbor",
    encode: (value: unknown) => {
      encoded++;
      return cbor.encode(value);
    },
    decode: (bytes: Uint8Array) => cbor.decode(bytes),
  };
  await new BlobApi(new CratestackRuntime(origin, { codec: counting })).create({ id: 2, name: "two" });
  check(encoded === 1, `custom codec encoded ${encoded} times`);

  // The default is JSON, byte for byte as before.
  const json = new BlobApi(new CratestackRuntime(origin));
  await json.create({ id: 3, name: "three" });
  const jsonPost = seen.at(-1)!;
  check(jsonPost.accept === "application/json", `default Accept was ${jsonPost.accept}`);
  check(jsonPost.contentType === "application/json", `default Content-Type was ${jsonPost.contentType}`);
  check(Buffer.from(jsonPost.body).toString().startsWith("{"), "default body must be JSON text");
  console.log("REST_CBOR_ROUND_TRIP_OK");
} finally {
  server.close();
}
