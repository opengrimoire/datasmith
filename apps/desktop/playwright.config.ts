import { randomBytes } from "node:crypto";
import { defineConfig } from "@playwright/test";

const address = "http://127.0.0.1:5273";
const port = 5274;
/** The page works with the real commands. A built bridge starts faster than one that Cargo looks at first. */
const bridge = process.env["DATASMITH_BRIDGE"] ?? "cargo run --quiet --example bridge";
const env = {
  DATASMITH_BRIDGE_TOKEN: randomBytes(24).toString("hex"),
  DATASMITH_BRIDGE_ORIGIN: address,
  DATASMITH_BRIDGE_PORT: String(port),
};

export default defineConfig({
  testDir: "tests",
  workers: 1,
  // Each path makes pictures at three widths and looks for barriers in each one.
  timeout: 90_000,
  // The engine of the development build is slow on a busy computer.
  expect: { timeout: 15_000 },
  forbidOnly: process.env["CI"] !== undefined,
  use: { baseURL: address, trace: "retain-on-failure" },
  webServer: [
    { command: "pnpm run dev", url: address, env, reuseExistingServer: false, timeout: 60_000 },
    { command: bridge, port, env, cwd: "../..", reuseExistingServer: false, timeout: 600_000 },
  ],
});
