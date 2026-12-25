import { spawnSync } from "node:child_process";

/**
 * Runs every check of the repository, in the order that finds a cheap problem first.
 *
 * `--skip a,b` leaves out steps by name. CI on Windows uses it for the checks that do not depend on the system.
 */
const STEPS = [
  { name: "format", script: "check:format" },
  { name: "rules", script: "check:rules" },
  { name: "types", script: "check:types" },
  { name: "lint", script: "check:lint" },
  { name: "web", script: "build:web" },
  { name: "test-web", script: "test:web" },
  { name: "clippy", script: "check:clippy" },
  { name: "test-rust", script: "test:rust" },
  { name: "licenses", script: "check:licenses" },
  { name: "audit", script: "check:audit" },
] as const;

/** Reads the names after `--skip`, and stops for a name that does not exist. */
function skippedSteps(argv: readonly string[]): Set<string> {
  const position = argv.indexOf("--skip");
  const names = position < 0 ? [] : (argv[position + 1] ?? "").split(",");
  const known = new Set<string>(STEPS.map((step) => step.name));
  for (const name of names) {
    if (!known.has(name)) throw new Error(`Unknown step: ${name}`);
  }
  return new Set(names);
}

const skipped = skippedSteps(process.argv.slice(2));
const lines: string[] = [];
for (const step of STEPS) {
  if (skipped.has(step.name)) {
    lines.push(`skip  ${step.name}`);
    continue;
  }
  console.log(`\n== ${step.name}`);
  const start = performance.now();
  const result = spawnSync("pnpm", ["run", step.script], {
    stdio: "inherit",
    shell: process.platform === "win32",
  });
  const seconds = ((performance.now() - start) / 1000).toFixed(1);
  if (result.status !== 0) {
    console.error(`\n${lines.join("\n")}\nFAIL  ${step.name} (${seconds} s)`);
    process.exit(1);
  }
  lines.push(`ok    ${step.name} (${seconds} s)`);
}
console.log(`\n${lines.join("\n")}\nAll checks passed.`);
