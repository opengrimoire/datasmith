import { execFileSync } from "node:child_process";

/** Licenses that can ship: permissive, or weak copyleft by file. */
const ALLOWED = new Set([
  "0BSD",
  "Apache-2.0",
  "Apache-2.0 OR MIT",
  "BlueOak-1.0.0",
  "BSD-2-Clause",
  "BSD-3-Clause",
  "CC0-1.0",
  "CC-BY-4.0",
  "ISC",
  "MIT",
  "MIT OR Apache-2.0",
  "(MIT OR Apache-2.0)",
  "(MIT OR CC0-1.0)",
  "MIT-0",
  "MPL-2.0",
  "OFL-1.1",
  "Python-2.0",
  "Unlicense",
]);

/** Checks that a value from another program is an object. */
function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

const output: unknown = JSON.parse(
  execFileSync("pnpm", ["licenses", "list", "--json", "--recursive"], {
    encoding: "utf8",
    shell: process.platform === "win32",
    maxBuffer: 64 * 1024 * 1024,
  }),
);
if (!isRecord(output)) throw new Error("pnpm gave a list of licenses in another shape");
const refused = Object.keys(output).filter((license) => !ALLOWED.has(license));
for (const license of refused) {
  console.error(`License that is not allowed: ${license}: ${JSON.stringify(output[license]).slice(0, 400)}`);
}
if (refused.length > 0) process.exit(1);
