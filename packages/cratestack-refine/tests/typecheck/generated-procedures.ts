// Compile-only (see generated-manifest.ts): proves what `cratestackRefineProcedures(client)`
// promises that a runtime test cannot.
//
//  1. The whole map is assignable to each provider's `procedures` option, which types every entry
//     as `(args: unknown) => Promise<unknown>`.
//  2. Called with its own arguments, an entry returns the procedure's own result type: the
//     `@ts-expect-error` lines fail the build if the result type decays to `unknown`.
//  3. The map's keys are the procedure names, so a name that is not one is a compile error.

import type { CreateCratestackDataProviderOptions } from "../../src/index.js";
import type { CreateCratestackRpcDataProviderOptions } from "../../src/rpc-provider.js";
import type { RefineFixtureClientClient } from "../fixtures/generated-client/src/client.js";
import { cratestackRefineProcedures } from "../fixtures/generated-client/src/refine.js";
import type { RefineFixtureRpcClientClient } from "../fixtures/generated-client-rpc/src/client.js";
import { cratestackRefineProcedures as cratestackRefineRpcProcedures } from "../fixtures/generated-client-rpc/src/refine.js";

export function restProceduresFitTheProvidersOption(
  client: RefineFixtureClientClient,
): CreateCratestackDataProviderOptions["procedures"] {
  return cratestackRefineProcedures(client);
}

export function rpcProceduresFitTheProvidersOption(
  client: RefineFixtureRpcClientClient,
): CreateCratestackRpcDataProviderOptions["procedures"] {
  return cratestackRefineRpcProcedures(client);
}

export async function theResultTypeFlowsThrough(
  client: RefineFixtureClientClient,
): Promise<string> {
  const echo = await cratestackRefineProcedures(client).echoName({ args: { name: "hi" } });
  // @ts-expect-error `echoed` is a string, not a number: the result is typed, not `unknown`.
  const wrong: number = echo.echoed;
  void wrong;
  return echo.echoed;
}

export function aNameThatIsNotAProcedureIsAnError(client: RefineFixtureClientClient): void {
  // @ts-expect-error there is no procedure `nope`.
  cratestackRefineProcedures(client).nope;
}
