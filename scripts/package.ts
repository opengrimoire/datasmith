/**
 * Makes the package of the app for this system: `pnpm run package`.
 *
 * Linux gets a `.deb` and Windows an installer. Both have the program `datasmith` beside the app and one file with the
 * licenses of the included packages. The programs are built without the folders of the build computer in their texts.
 */
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  realpathSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { homedir } from "node:os";
import { dirname, join, resolve } from "node:path";

const IS_WINDOWS = process.platform === "win32";
const ROOT = resolve(import.meta.dirname, "..");
const DESKTOP = join(ROOT, "apps", "desktop");
/** The packages of the workspace whose programs ship. */
const SHIPPED = ["datasmith-desktop", "ds-cli"];
/** The programs that ship, as cargo names them. */
const PROGRAMS = ["datasmith-app", "datasmith"];
/** A package of the interface that ships although it is only needed to build. */
const COMPILED_IN = ["svelte"];
/** Names of files that carry a license or a notice. */
const LICENSE_FILE = /^(licen[cs]e|copying|notice|unlicense|copyright)/i;

/** Checks that a value from another program is an object. */
function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** Reads a value as a list of objects, and stops when it is something else. */
function records(value: unknown, what: string): Record<string, unknown>[] {
  if (!Array.isArray(value)) throw new Error(`${what} is not a list`);
  return value.map((item: unknown) => {
    if (!isRecord(item)) throw new Error(`${what} has an item that is not an object`);
    return item;
  });
}

/** Reads a value as text, and stops when it is something else. */
function text(value: unknown, what: string): string {
  if (typeof value !== "string") throw new Error(`${what} is not text`);
  return value;
}

/** Runs a program and stops when it fails. */
function run(program: string, args: readonly string[], env: NodeJS.ProcessEnv): void {
  console.log(`\n== ${program} ${args.join(" ")}`);
  const result = spawnSync(program, args, { cwd: ROOT, env, stdio: "inherit", shell: IS_WINDOWS });
  if (result.status !== 0) process.exit(result.status ?? 1);
}

/** Gives the output of a program. */
function output(program: string, args: readonly string[]): string {
  return execFileSync(program, args, {
    cwd: ROOT,
    encoding: "utf8",
    shell: IS_WINDOWS,
    maxBuffer: 256 * 1024 * 1024,
  });
}

/** A package that ships, with the folder of its files. */
interface Included {
  name: string;
  version: string;
  license: string;
  folder: string;
}

/** The Rust packages inside the programs: what the shipped packages need to run, not to build or to test. */
function rustPackages(metadata: Record<string, unknown>): Included[] {
  const packages = new Map(
    records(metadata["packages"], "packages").map((item) => [text(item["id"], "id"), item]),
  );
  const resolved = isRecord(metadata["resolve"]) ? metadata["resolve"] : {};
  const nodes = new Map(records(resolved["nodes"], "nodes").map((node) => [text(node["id"], "id"), node]));
  const open = [...packages.values()]
    .filter((item) => SHIPPED.includes(text(item["name"], "name")))
    .map((item) => text(item["id"], "id"));
  const seen = new Set<string>(open);
  for (let id = open.pop(); id !== undefined; id = open.pop()) {
    for (const dependency of records(nodes.get(id)?.["deps"] ?? [], "deps")) {
      const kinds = records(dependency["dep_kinds"], "dep_kinds");
      const next = text(dependency["pkg"], "pkg");
      if (kinds.some((kind) => kind["kind"] === null) && !seen.has(next)) {
        seen.add(next);
        open.push(next);
      }
    }
  }
  return [...seen].flatMap((id) => {
    const item = packages.get(id);
    // The packages of this workspace have the license of the project, which stands first in the file.
    if (item === undefined || item["source"] === null) return [];
    return [
      {
        name: text(item["name"], "name"),
        version: text(item["version"], "version"),
        license: typeof item["license"] === "string" ? item["license"] : "see the files of the package",
        folder: dirname(text(item["manifest_path"], "manifest_path")),
      },
    ];
  });
}

/** The packages of the interface inside the app: what the app names, and what those packages need. */
function webPackages(): Included[] {
  const manifest: unknown = JSON.parse(readFileSync(join(DESKTOP, "package.json"), "utf8"));
  const named = isRecord(manifest) && isRecord(manifest["dependencies"]) ? manifest["dependencies"] : {};
  const open = [...Object.keys(named), ...COMPILED_IN].map((name) =>
    realpathSync(join(DESKTOP, "node_modules", name)),
  );
  const found = new Map<string, Included>();
  for (let folder = open.pop(); folder !== undefined; folder = open.pop()) {
    if (found.has(folder)) continue;
    const own: unknown = JSON.parse(readFileSync(join(folder, "package.json"), "utf8"));
    if (!isRecord(own)) throw new Error(`The package in ${folder} has no description`);
    const name = text(own["name"], "name");
    found.set(folder, {
      name,
      version: text(own["version"], "version"),
      license: typeof own["license"] === "string" ? own["license"] : "see the files of the package",
      folder,
    });
    // pnpm puts what a package needs beside it. A scoped name has two folders.
    const beside = resolve(folder, ...name.split("/").map(() => ".."));
    for (const needed of Object.keys(isRecord(own["dependencies"]) ? own["dependencies"] : {})) {
      const place = join(beside, needed);
      if (existsSync(place)) open.push(realpathSync(place));
    }
  }
  return [...found.values()];
}

/** The texts of the license files of a package. */
function licenseTexts(folder: string): string[] {
  return readdirSync(folder)
    .filter((name) => LICENSE_FILE.test(name) && statSync(join(folder, name)).isFile())
    .sort()
    .map((name) => readFileSync(join(folder, name), "utf8").replaceAll("\r\n", "\n").trim());
}

/** The components inside the sources of DuckDB, which its package for Rust brings without their license files. */
function engineParts(target: string): string[] {
  const sources = join(target, "duckdb-sources");
  if (!existsSync(sources)) return [];
  const parts = readdirSync(sources).flatMap((build) => {
    const folder = join(sources, build, "duckdb", "third_party");
    return existsSync(folder) ? readdirSync(folder) : [];
  });
  return [...new Set(parts)].sort();
}

/** Writes one text with the license of the project and of every included package. The same text stands one time. */
function licenses(target: string, host: string): string {
  const metadata: unknown = JSON.parse(
    output("cargo", ["metadata", "--format-version", "1", "--locked", "--filter-platform", host]),
  );
  if (!isRecord(metadata)) throw new Error("cargo gave its packages in another shape");
  const included = [...rustPackages(metadata), ...webPackages()];
  const byText = new Map<string, { text: string; users: string[] }>();
  const without: string[] = [];
  for (const item of included.sort(
    (a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version),
  )) {
    const label = `${item.name} ${item.version} (${item.license})`;
    const texts = licenseTexts(item.folder);
    if (texts.length === 0) without.push(label);
    for (const content of texts) {
      const key = createHash("sha256").update(content).digest("hex");
      const entry = byText.get(key) ?? { text: content, users: [] };
      entry.users.push(label);
      byText.set(key, entry);
    }
  }
  const line = "=".repeat(78);
  const parts = [
    `DataSmith\n\n${readFileSync(join(ROOT, "LICENSE"), "utf8").trim()}`,
    `DataSmith includes ${included.length} packages of other people. Their licenses follow.`,
    ...[...byText.values()].map((entry) => `${entry.users.join("\n")}\n\n${entry.text}`),
  ];
  if (without.length > 0) {
    parts.push(`These packages name their license and bring no file with its text:\n\n${without.join("\n")}`);
  }
  const inside = engineParts(target);
  if (inside.length > 0) {
    parts.push(
      `DuckDB includes these components, each with its own license. Their texts are in the folder third_party of the sources of DuckDB:\n\n${inside.join("\n")}`,
    );
  }
  const folder = join(target, "package");
  mkdirSync(folder, { recursive: true });
  const file = join(folder, "licenses.txt");
  writeFileSync(file, `${parts.join(`\n\n${line}\n\n`)}\n`);
  console.log(
    `\n${included.length} packages, ${byText.size} license texts, ${without.length} without a file`,
  );
  return file;
}

const home = homedir();
const target = resolve(ROOT, process.env["CARGO_TARGET_DIR"] ?? "target");
const host = /^host: (.+)$/m.exec(output("rustc", ["-vV"]))?.[1]?.trim();
if (host === undefined) throw new Error("rustc did not say the system");

// The place of a panic and the texts of other packages have the path of their source file. The folders of the build
// computer, with the name of its user, are replaced. The last rule that fits a path wins.
const remaps = [`${home}=~`, `${target}=target`, `${ROOT}=.`].map((rule) => `--remap-path-prefix=${rule}`);
const before = process.env["CARGO_ENCODED_RUSTFLAGS"];
const env: NodeJS.ProcessEnv = {
  ...process.env,
  CARGO_ENCODED_RUSTFLAGS: [...(before === undefined ? [] : [before]), ...remaps].join("\u{1f}"),
};
if (!IS_WINDOWS) {
  const map = `-ffile-prefix-map=${home}=~`;
  env["CFLAGS"] = [process.env["CFLAGS"], map].filter(Boolean).join(" ");
  env["CXXFLAGS"] = [process.env["CXXFLAGS"], map].filter(Boolean).join(" ");
}

run("pnpm", ["run", "build:web"], env);
// One build for both programs, so that the engine compiles one time with the same features.
run(
  "cargo",
  ["build", "--release", "--locked", "--workspace", "--features", "datasmith-desktop/custom-protocol"].concat(
    PROGRAMS.flatMap((program) => ["--bin", program]),
  ),
  env,
);

const built = (program: string): string => join(target, "release", IS_WINDOWS ? `${program}.exe` : program);
for (const program of PROGRAMS) {
  if (readFileSync(built(program)).includes(home)) {
    console.error(`The program ${program} has the home folder of this computer in its texts.`);
    process.exit(1);
  }
}

const licenseFile = licenses(target, host);
const runner = built("datasmith");
const extra = IS_WINDOWS
  ? { bundle: { resources: { [runner]: "datasmith.exe", [licenseFile]: "licenses.txt" } } }
  : {
      bundle: {
        linux: {
          deb: {
            files: { "/usr/bin/datasmith": runner, "/usr/share/datasmith/licenses.txt": licenseFile },
          },
        },
      },
    };
const config = join(target, "package", "tauri.json");
writeFileSync(config, JSON.stringify(extra));
const kind = IS_WINDOWS ? "nsis" : "deb";
run("pnpm", ["--dir", DESKTOP, "exec", "tauri", "bundle", "--bundles", kind, "--config", config], env);

const folder = join(target, "release", "bundle", kind);
for (const name of readdirSync(folder)) {
  const file = join(folder, name);
  if (statSync(file).isFile()) console.log(`${file}: ${(statSync(file).size / 1024 / 1024).toFixed(1)} MB`);
}
