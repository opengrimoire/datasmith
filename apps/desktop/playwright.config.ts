import { defineConfig } from "@playwright/test";

const address = "http://127.0.0.1:5273";

export default defineConfig({
  testDir: "tests",
  workers: 1,
  forbidOnly: process.env["CI"] !== undefined,
  use: { baseURL: address, trace: "retain-on-failure" },
  webServer: { command: "pnpm run dev", url: address, reuseExistingServer: false, timeout: 60_000 },
});
