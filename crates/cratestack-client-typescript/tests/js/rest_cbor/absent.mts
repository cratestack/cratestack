// `codec: "cbor"` without `@cratestack/cbor` installed fails the call with a
// clear error, and the next call retries the load instead of replaying it.
import { BlobApi } from "./src/client.js";

const { CratestackRuntime } = (await import(process.env["RUNTIME"] ?? "./src/runtime.js")) as typeof import("./src/runtime.js");

let fetched = 0;
const fetchFn: typeof fetch = async () => {
  fetched++;
  return new Response("{}", { headers: { "Content-Type": "application/json" } });
};
const api = new BlobApi(new CratestackRuntime("http://example.invalid", { codec: "cbor", fetch: fetchFn }));
for (let attempt = 0; attempt < 2; attempt++) {
  try {
    await api.get("1");
    throw new Error("the call must reject without @cratestack/cbor");
  } catch (error) {
    if (!(error instanceof Error) || !error.message.includes("@cratestack/cbor")) {
      throw error;
    }
  }
}
if (fetched !== 0) {
  throw new Error(`nothing may be sent without a codec, saw ${fetched} requests`);
}
console.log("REST_CBOR_ABSENT_OK");
