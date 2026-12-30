import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { BUILD_PROGRAMS, RELEASE_BUILD, release } from "./release.ts";

/**
 * Runs the complete path without a window: `pnpm run scenario`.
 *
 * First a small company goes from its files to a database, with an empty home. The program of its pipeline folder does
 * the next month without the app, and the local API serves the result. Then the lab makes all its messy files
 * and counts the ones that are wrong without a warning. Both programs run without a network and without a key of a
 * service. Postgres is there through a socket in the file system.
 *
 * `pnpm run scenario --packaged` does the same with the build of the packages: release mode, and the program
 * `datasmith` built with the same words as for the package. The parts of the test are built after it, in a second
 * call, because their test dependencies would change the program.
 */
interface Metadata {
  readonly target_directory: string;
}

/** The build of the packages is used in place of the build for development. */
const PACKAGED = process.argv.includes("--packaged");
/** The parts that only the test needs. */
const TEST_PARTS = ["--example", "scenario", "--bin", "ds-lab"];
/** The calls of cargo, in their order. */
const BUILDS: readonly (readonly string[])[] = PACKAGED
  ? [BUILD_PROGRAMS, [...RELEASE_BUILD, ...TEST_PARTS]]
  : [["build", "--workspace", "--locked", ...TEST_PARTS, "--bin", "datasmith"]];
/** Only the own computer can be reached. */
const OWN = "ip link set lo up && exec";
/** Names of variables that give access to a service. */
const KEY = /(_API_KEY|_AUTH_TOKEN|_ACCESS_TOKEN)$/;

/** The code of a program that ran to its end. */
function code(program: string, args: readonly string[], env = process.env): number {
  const result = spawnSync(program, args, { stdio: "inherit", env });
  if (result.error) throw result.error;
  return result.status ?? 1;
}

/** The folder with the finished programs. */
function programs(): string {
  const args = ["metadata", "--format-version", "1", "--no-deps", "--locked"];
  const result = spawnSync("cargo", args, { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
  if (result.status !== 0) throw new Error(`cargo metadata failed:\n${result.stderr}`);
  const metadata = JSON.parse(result.stdout) as Metadata;
  return join(metadata.target_directory, PACKAGED ? "release" : "debug");
}

/** The words before a command that take the network away, or nothing when this system has no way. */
function withoutNetwork(): readonly string[] {
  if (process.platform !== "linux") return [];
  const [user, group] = [process.getuid?.() ?? 0, process.getgid?.() ?? 0].map(String);
  const own = ["sh", "-c", `${OWN} "$@"`, "sh"];
  const person = `setpriv --reuid=${user ?? ""} --regid=${group ?? ""} --clear-groups "$@"`;
  const ways = [
    ["unshare", "--map-root-user", "--net", ...own],
    ["podman", "unshare", "unshare", "--net", ...own],
  ];
  // Only the computers of CI let a script do this.
  if (process.env["CI"] !== undefined) {
    ways.push([
      "sudo",
      "--non-interactive",
      "--preserve-env",
      "unshare",
      "--net",
      "sh",
      "-c",
      `${OWN} ${person}`,
      "sh",
    ]);
  }
  const works = ways.find(([program = "", ...args]) => {
    return spawnSync(program, [...args, "true"], { stdio: "ignore" }).status === 0;
  });
  if (works === undefined && process.env["CI"] !== undefined) {
    throw new Error("The scenario needs a way to run without a network.");
  }
  return works ?? [];
}

/** Runs the scenario, and gives the first code that is not 0. */
function run(): number {
  const buildEnv = PACKAGED ? release(resolve(import.meta.dirname, "..")).env : process.env;
  for (const build of BUILDS) {
    const built = code("cargo", [...build], buildEnv);
    if (built !== 0) return built;
  }
  const folder = programs();
  const end = process.platform === "win32" ? ".exe" : "";
  const env = Object.fromEntries(Object.entries(process.env).filter(([name]) => !KEY.test(name)));
  const cut = withoutNetwork();
  const path = [...cut, join(folder, "examples", `scenario${end}`)];
  const company = code(process.execPath, ["scripts/postgres.ts", ...path], env);
  if (company !== 0) return company;
  const files = mkdtempSync(join(tmpdir(), "datasmith-lab-"));
  try {
    const [program, ...args] = [...cut, join(folder, `ds-lab${end}`), "check", files];
    return code(program, args, env);
  } finally {
    rmSync(files, { recursive: true, force: true });
  }
}

process.exitCode = run();
if (process.exitCode === 0) console.log("Scenario: every check passed.");
