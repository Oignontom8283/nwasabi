import { defineConfig } from "vitest/config";
import { fileURLToPath } from "node:url";
import vue from "@vitejs/plugin-vue";

// Tests of the interface under Node.js, in a simulated DOM (no browser). `vite.config.ts` is not reused: it requires the WebAssembly module.
export default defineConfig({
  plugins: [vue()],
  define: { __NWASABI_INFO__: JSON.stringify(""), __NWASABI_INFO_TITLE__: JSON.stringify(""), __NWASABI_VERSION__: JSON.stringify("0.0.0") },
    // The WebAssembly module is not run by these tests: a dummy address is enough to resolve the import.
  resolve: { alias: [{ find: /^nwasabi\.wasm(\?.*)?$/, replacement: fileURLToPath(new URL("./tests/wasm-url.ts", import.meta.url)) }] },
  test: { environment: "happy-dom", include: ["tests/**/*.test.ts"] },
});
