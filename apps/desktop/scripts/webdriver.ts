/**
 * Opens the real app without a screen, through the WebDriver of WebKit. It works only on Linux.
 *
 * It needs `xvfb-run` and `WebKitWebDriver` (package `webkit2gtk-driver`). `WEBKIT_DRIVER` can name another path.
 */
import { type ChildProcess, spawn } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";

const HOST = "127.0.0.1";
const START_TIMEOUT = 20_000;
/** Longest time of one script in the page. */
const SCRIPT_TIMEOUT = 300_000;

/** One open window of the app. */
export interface Window {
  /** Runs the body of a function in the page and gives its result, which must be JSON. A promise is awaited. */
  run(body: string, ...values: unknown[]): Promise<unknown>;
  /** Clicks an element, as a person does. */
  click(selector: string): Promise<void>;
  /** Presses keys at the same time, as a person does. */
  press(...keys: string[]): Promise<void>;
  /** Writes a picture of the page. */
  picture(file: string): Promise<void>;
  /** Changes the size of the window. */
  resize(width: number, height: number): Promise<void>;
  /** The process of the driver. The app is one of its children. */
  driver: number;
}

/** A port that is free now. */
async function freePort(): Promise<number> {
  return new Promise((resolve, reject) => {
    const server = createServer();
    server.once("error", reject);
    server.listen(0, HOST, () => {
      const address = server.address();
      server.close(() => {
        if (address !== null && typeof address === "object") resolve(address.port);
        else reject(new Error("There is no free port"));
      });
    });
  });
}

/** The part of an answer of the driver that matters. */
function valueOf(answer: unknown): unknown {
  if (typeof answer === "object" && answer !== null && "value" in answer) return answer.value;
  throw new Error("The driver sent an answer without a value");
}

async function send(address: string, method: string, body?: unknown): Promise<unknown> {
  const response = await fetch(address, {
    method,
    ...(body === undefined
      ? {}
      : { body: JSON.stringify(body), headers: { "content-type": "application/json" } }),
  });
  const value = valueOf(await response.json());
  if (!response.ok) throw new Error(`The driver refused ${method}: ${JSON.stringify(value)}`);
  return value;
}

async function ready(address: string, driver: ChildProcess): Promise<void> {
  const end = Date.now() + START_TIMEOUT;
  while (Date.now() < end) {
    if (driver.exitCode !== null) throw new Error("The driver of WebKit stopped. Is it installed?");
    try {
      await send(`${address}/status`, "GET");
      return;
    } catch {
      await new Promise((done) => setTimeout(done, 100));
    }
  }
  throw new Error("The driver of WebKit did not start");
}

/** Stops the driver with everything that it started. */
async function stop(driver: ChildProcess): Promise<void> {
  if (driver.pid === undefined || driver.exitCode !== null) return;
  const ended = new Promise((done) => driver.once("exit", done));
  process.kill(-driver.pid, "SIGTERM");
  await Promise.race([ended, new Promise((done) => setTimeout(done, 5000))]);
}

/**
 * Opens the app with an empty home, uses it, and closes everything that it started.
 *
 * @param binary - The path of the app.
 * @param use - What to do with the window.
 */
export async function withApp(binary: string, use: (window: Window) => Promise<void>): Promise<void> {
  const home = mkdtempSync(join(tmpdir(), "datasmith-home-"));
  const port = await freePort();
  const program = process.env["WEBKIT_DRIVER"] ?? "WebKitWebDriver";
  const driver = spawn(
    "xvfb-run",
    ["-a", "-s", "-screen 0 1600x1000x24", program, `--host=${HOST}`, `--port=${port}`],
    {
      detached: true,
      stdio: ["ignore", "ignore", "inherit"],
      env: {
        PATH: process.env["PATH"],
        LANG: process.env["LANG"] ?? "C.UTF-8",
        HOME: home,
        XDG_CACHE_HOME: join(home, "cache"),
        XDG_CONFIG_HOME: join(home, "config"),
        XDG_DATA_HOME: join(home, "data"),
        XDG_RUNTIME_DIR: home,
        TAURI_AUTOMATION: "true",
        TAURI_WEBVIEW_AUTOMATION: "true",
        LIBGL_ALWAYS_SOFTWARE: "1",
        DBUS_SESSION_BUS_ADDRESS: "disabled:",
      },
    },
  );
  let failure: Error | undefined;
  driver.once("error", (error) => {
    failure = error;
  });
  const address = `http://${HOST}:${port}`;
  try {
    await ready(address, driver);
    const session = await send(`${address}/session`, "POST", {
      capabilities: { alwaysMatch: { "webkitgtk:browserOptions": { binary, args: [] } } },
    });
    if (typeof session !== "object" || session === null || !("sessionId" in session)) {
      throw new Error("The driver did not open the app");
    }
    const page = `${address}/session/${String(session.sessionId)}`;
    await send(`${page}/timeouts`, "POST", { script: SCRIPT_TIMEOUT });
    await use({
      driver: driver.pid ?? 0,
      run: (body, ...values) => send(`${page}/execute/sync`, "POST", { script: body, args: values }),
      click: async (selector) => {
        const found = await send(`${page}/element`, "POST", { using: "css selector", value: selector });
        if (typeof found !== "object" || found === null) throw new Error(`The page has no ${selector}`);
        await send(`${page}/element/${String(Object.values(found)[0])}/click`, "POST", {});
      },
      press: async (...keys) => {
        const actions = [
          ...keys.map((value) => ({ type: "keyDown", value })),
          ...keys.toReversed().map((value) => ({ type: "keyUp", value })),
        ];
        await send(`${page}/actions`, "POST", { actions: [{ type: "key", id: "keys", actions }] });
      },
      picture: async (file) => {
        const picture = await send(`${page}/screenshot`, "GET");
        writeFileSync(file, Buffer.from(String(picture), "base64"));
      },
      resize: async (width, height) => {
        await send(`${page}/window/rect`, "POST", { width, height });
      },
    });
    await send(page, "DELETE");
  } catch (error) {
    throw failure ?? error;
  } finally {
    await stop(driver);
    rmSync(home, { recursive: true, force: true });
  }
}
