// Resolution-outcome tests for the `react-native` export condition
// (cratestack#902). They resolve the package's real `exports["."]` map the way
// a bundler does (first key, in object order, whose condition is enabled) and
// assert WHICH FILE is selected, not merely that a field exists. A
// present-but-misordered condition (e.g. after `browser`) fails here.
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const pkgDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const pkg = JSON.parse(readFileSync(path.join(pkgDir, "package.json"), "utf8"));

type Target = string | { [condition: string]: Target };

/** The exports-map algorithm shared by Node, Metro and Vite: first matching key wins. */
function resolveExport(target: Target, active: Set<string>): string | undefined {
  if (typeof target === "string") return target;
  for (const [condition, next] of Object.entries(target)) {
    if (condition === "default" || active.has(condition)) {
      const hit = resolveExport(next, active);
      if (hit !== undefined) return hit;
    }
  }
  return undefined;
}

const root = pkg.exports["."] as Target;
const resolve = (...conditions: string[]) => resolveExport(root, new Set(conditions));

describe("@cratestack/cbor exports resolution", () => {
  it("resolves the react-native condition to the React Native entry (Metro native)", () => {
    expect(resolve("react-native", "import")).toBe("./dist/react-native.js");
  });

  it("still prefers react-native when browser is enabled too", () => {
    expect(resolve("react-native", "browser", "import")).toBe("./dist/react-native.js");
  });

  it("leaves Node resolution unchanged", () => {
    expect(resolve("node", "import")).toBe("./dist/node.js");
  });

  it("leaves browser resolution unchanged", () => {
    expect(resolve("browser", "import")).toBe("./dist/web.js");
  });

  it("leaves the default fallback unchanged", () => {
    expect(resolve("import")).toBe("./dist/web.js");
  });

  it("agrees with Node's own resolver under --conditions=react-native", () => {
    const out = execFileSync(
      process.execPath,
      [
        "--conditions=react-native",
        "--input-type=module",
        "-e",
        "console.log(import.meta.resolve('@cratestack/cbor'))",
      ],
      { cwd: pkgDir, encoding: "utf8" },
    );
    expect(out.trim().endsWith("/dist/react-native.js")).toBe(true);
  });

  it("the React Native entry fails loudly, naming the package", async () => {
    const { createCborCodec } = await import("../dist/react-native.js");
    await expect(createCborCodec()).rejects.toThrow(/no React Native backend/);
  });
});
