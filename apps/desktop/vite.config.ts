import { svelte } from "@sveltejs/vite-plugin-svelte";
import tailwindcss from "@tailwindcss/vite";
import { type ProxyOptions, defineConfig } from "vite";

/** Passes the commands of a browser to the example `bridge` of `ds-app`, with the token that the page never sees. */
function bridge(): Record<string, ProxyOptions> {
  const { DATASMITH_BRIDGE_TOKEN: token, DATASMITH_BRIDGE_PORT: port } = process.env;
  if (token === undefined || port === undefined) return {};
  return {
    "/bridge": {
      target: `http://127.0.0.1:${port}`,
      headers: { authorization: `Bearer ${token}` },
      rewrite: (path) => path.replace(/^\/bridge/, ""),
    },
  };
}

export default defineConfig({
  plugins: [tailwindcss(), svelte()],
  clearScreen: false,
  server: {
    host: "127.0.0.1",
    port: 5273,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
    proxy: bridge(),
  },
  build: { target: "es2022", chunkSizeWarningLimit: 900 },
});
