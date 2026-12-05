import { describe, expect, it } from "vitest";
import { createCratestackDataProvider } from "../src/index.js";
import { createCratestackRpcDataProvider } from "../src/rpc-provider.js";
import { RefineFixtureClientClient } from "./fixtures/generated-client/src/client.js";
import { cratestackRefineProcedures as restProcedures } from "./fixtures/generated-client/src/refine.js";
import { RefineFixtureRpcClientClient } from "./fixtures/generated-client-rpc/src/client.js";
import { cratestackRefineProcedures as rpcProcedures } from "./fixtures/generated-client-rpc/src/refine.js";
import { jsonRpcCodec } from "./fixtures/generated-client-rpc/src/runtime.js";

/** `cratestack generate-typescript --refine` also emits `cratestackRefineProcedures(client)`
 *  (typed `procedures` map for refine's `custom`). This file is the *runtime* half: the
 *  generated map, handed to the real providers, reaches the generated client's procedure
 *  methods, on both transports. The compile-time half (assignability to the providers'
 *  `procedures` option, and the typed arguments and result) is
 *  `tests/typecheck/generated-procedures.ts`. */

interface Seen {
  url: string;
  body: string;
}

/** Answers every call with `{ echoed: <the request's name> }` and records what was sent. */
function echoingFetch(seen: Seen[]): typeof fetch {
  return async (input, init) => {
    const body = typeof init?.body === "string" ? init.body : "";
    seen.push({ url: String(input), body });
    const name = (JSON.parse(body || "{}") as { args?: { name?: string } }).args?.name ?? "";
    return new Response(JSON.stringify({ echoed: name }), {
      status: 200,
      headers: { "content-type": "application/json" },
    });
  };
}

describe("the generated --refine procedures map (REST)", () => {
  function setup() {
    const seen: Seen[] = [];
    const client = new RefineFixtureClientClient("https://example.test", {
      basePath: "/api",
      fetch: echoingFetch(seen),
    });
    return { seen, client, procedures: restProcedures(client) };
  }

  it("names one entry per procedure, like client.procedures", () => {
    const { procedures } = setup();
    expect(Object.keys(procedures).sort()).toEqual(["echoName", "shout"]);
  });

  it("is what refine's custom() needs, with no glue written", async () => {
    const { seen, procedures } = setup();
    const provider = createCratestackDataProvider({}, { procedures });

    const result = await provider.custom!({
      url: "",
      method: "post",
      meta: { procedure: "echoName" },
      payload: { args: { name: "hi" } },
    });

    expect(result.data).toEqual({ echoed: "hi" });
    expect(seen).toHaveLength(1);
    expect(seen[0]?.url).toContain("echoName");
    expect(JSON.parse(seen[0]?.body ?? "{}")).toEqual({ args: { name: "hi" } });
  });

  it("reaches a mutation procedure too", async () => {
    const { procedures } = setup();
    await expect(procedures.shout({ args: { name: "loud" } })).resolves.toEqual({ echoed: "loud" });
  });
});

describe("the generated --refine procedures map (RPC)", () => {
  function setup() {
    const seen: Seen[] = [];
    const client = new RefineFixtureRpcClientClient("https://example.test", {
      basePath: "/api",
      fetch: echoingFetch(seen),
      codec: jsonRpcCodec,
    });
    return { seen, client, procedures: rpcProcedures(client) };
  }

  it("names one entry per procedure, like client.procedures", () => {
    const { procedures } = setup();
    expect(Object.keys(procedures).sort()).toEqual(["echoName", "shout"]);
  });

  it("is what the RPC provider's custom() needs, with no glue written", async () => {
    const { seen, procedures } = setup();
    const provider = createCratestackRpcDataProvider({}, { procedures });

    const result = await provider.custom!({
      url: "",
      method: "post",
      meta: { procedure: "echoName" },
      payload: { args: { name: "hi" } },
    });

    expect(result.data).toEqual({ echoed: "hi" });
    expect(seen).toHaveLength(1);
    expect(seen[0]?.url).toContain("procedure.echoName");
    expect(JSON.parse(seen[0]?.body ?? "{}")).toEqual({ args: { name: "hi" } });
  });
});
