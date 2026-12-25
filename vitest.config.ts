import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [svelte()],
  test: { include: ["scripts/**/*.test.ts", "apps/desktop/src/**/*.test.ts"], environment: "node" },
});
