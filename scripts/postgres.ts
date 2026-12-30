import { spawn, spawnSync } from "node:child_process";
import { randomBytes } from "node:crypto";
import { chmodSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as pause } from "node:timers/promises";

/**
 * Runs a command with a Postgres server for its tests: `node scripts/postgres.ts cargo test --workspace`.
 *
 * The server lives in a container that only this computer can reach, with its own certificate, and it goes away at the
 * end. Without a tool for containers the command runs too, and the tests of Postgres say that they did nothing. On the
 * Linux computers of CI that is an error, so these tests never disappear from there without a word.
 */
const IMAGE =
  "docker.io/library/postgres:18-alpine@sha256:8b91ad9fee480dd9c050dd82285299bd6922db2a7cf19afb00fdb936ec561ce5";
const MEMORY = "512m";
const PATIENCE_SECONDS = 90;

/** What the tests read. The names are also in `crates/ds-postgres/src/testing.rs`. */
interface Settings {
  DATASMITH_TEST_POSTGRES_PORT: string;
  DATASMITH_TEST_POSTGRES_PASSWORD: string;
  DATASMITH_TEST_POSTGRES_AUTHORITY: string;
  DATASMITH_TEST_POSTGRES_SOCKET: string;
}

/** Runs a program and gives what it printed, or stops with what went wrong. */
function output(program: string, args: readonly string[]): string {
  const result = spawnSync(program, args, { encoding: "utf8" });
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(`${program} ${args[0] ?? ""} failed:\n${result.stderr}`);
  return result.stdout.trim();
}

/** Finds a tool for containers. */
function findTool(): string | undefined {
  return ["podman", "docker"].find((tool) => spawnSync(tool, ["info"], { stdio: "ignore" }).status === 0);
}

/** Makes an authority and a certificate of it for `localhost`, both only for this run. */
function makeCertificate(folder: string): void {
  const at = (name: string): string => join(folder, name);
  const key = ["-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes"];
  const authority = ["-x509", "-days", "2", "-subj", "/CN=Test authority"];
  output("openssl", [
    "req",
    ...authority,
    ...key,
    "-keyout",
    at("authority.key"),
    "-out",
    at("authority.pem"),
  ]);
  output("openssl", [
    "req",
    "-subj",
    "/CN=localhost",
    ...key,
    "-keyout",
    at("server.key"),
    "-out",
    at("server.csr"),
  ]);
  writeFileSync(at("names"), "subjectAltName=DNS:localhost\nbasicConstraints=CA:FALSE\n");
  const signed = ["-CA", at("authority.pem"), "-CAkey", at("authority.key"), "-CAcreateserial", "-days", "2"];
  output("openssl", [
    "x509",
    "-req",
    "-in",
    at("server.csr"),
    ...signed,
    "-extfile",
    at("names"),
    "-out",
    at("server.pem"),
  ]);
}

/** Starts the server and waits until it answers. */
async function start(tool: string, name: string, folder: string): Promise<Settings> {
  const password = randomBytes(16).toString("hex");
  const socket = join(folder, "socket");
  mkdirSync(socket);
  chmodSync(socket, 0o777);
  const certificates = "/tmp/certificates";
  const command = [
    `mkdir ${certificates}`,
    `cp /given/server.pem /given/server.key ${certificates}`,
    `chown -R postgres ${certificates}`,
    `chmod 600 ${certificates}/server.key`,
    `exec docker-entrypoint.sh postgres -c ssl=on -c ssl_cert_file=${certificates}/server.pem ` +
      `-c ssl_key_file=${certificates}/server.key -c fsync=off -c shared_buffers=64MB -c max_prepared_transactions=2`,
  ].join(" && ");
  output(tool, [
    "run",
    "--detach",
    "--rm",
    `--name=${name}`,
    `--memory=${MEMORY}`,
    "--publish=127.0.0.1::5432",
    `--env=POSTGRES_PASSWORD=${password}`,
    `--volume=${folder}:/given:ro`,
    `--volume=${socket}:/var/run/postgresql`,
    "--entrypoint=sh",
    IMAGE,
    "-c",
    command,
  ]);
  const port = /:(\d+)$/m.exec(output(tool, ["port", name, "5432/tcp"]))?.[1];
  if (port === undefined) throw new Error("The container has no port.");
  // The first start prepares the server without a port, so only an answer at the port counts.
  for (let second = 0; second < PATIENCE_SECONDS; second++) {
    if (spawnSync(tool, ["exec", name, "pg_isready", "--host=127.0.0.1"], { stdio: "ignore" }).status === 0) {
      return {
        DATASMITH_TEST_POSTGRES_PORT: port,
        DATASMITH_TEST_POSTGRES_PASSWORD: password,
        DATASMITH_TEST_POSTGRES_AUTHORITY: join(folder, "authority.pem"),
        DATASMITH_TEST_POSTGRES_SOCKET: socket,
      };
    }
    await pause(1000);
  }
  throw new Error(
    `Postgres did not answer:\n${spawnSync(tool, ["logs", name], { encoding: "utf8" }).stderr}`,
  );
}

/** Runs the command, and gives its code. A signal reaches the command first, so the server still goes away. */
async function run(command: readonly string[], settings: Partial<Settings>): Promise<number> {
  const [program, ...args] = command;
  if (program === undefined) throw new Error("Say which command needs a server.");
  const child = spawn(program, args, {
    stdio: "inherit",
    env: { ...process.env, ...settings },
    shell: process.platform === "win32",
  });
  for (const signal of ["SIGINT", "SIGTERM"] as const) process.on(signal, () => child.kill(signal));
  return new Promise((resolve, reject) => {
    child.on("error", reject);
    child.on("exit", (code) => {
      resolve(code ?? 1);
    });
  });
}

const command = process.argv.slice(2);
// The image is for Linux, and on other systems a server is not part of the checks.
const tool = process.platform === "linux" ? findTool() : undefined;
if (tool === undefined) {
  if (process.platform === "linux" && process.env["CI"] !== undefined) {
    throw new Error("The tests of Postgres need podman or docker.");
  }
  console.log("Postgres: skipped. Its tests need Linux with podman or docker.");
  process.exitCode = await run(command, {});
} else {
  const folder = mkdtempSync(join(tmpdir(), "datasmith-postgres-"));
  const name = `datasmith-test-${process.pid.toString()}`;
  try {
    makeCertificate(folder);
    const settings = await start(tool, name, folder);
    console.log(`Postgres: ready in the container ${name}.`);
    process.exitCode = await run(command, settings);
  } finally {
    spawnSync(tool, ["rm", "--force", "--volumes", name], { stdio: "ignore" });
    // The socket belongs to a user of the container.
    if (tool === "podman") spawnSync(tool, ["unshare", "rm", "-rf", folder], { stdio: "ignore" });
    else rmSync(folder, { recursive: true, force: true });
  }
}
