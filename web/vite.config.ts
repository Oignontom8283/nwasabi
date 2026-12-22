import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";

// The paths come from `build.rs` (server build):
//   NWASABI_WASM     the compiled WebAssembly module;
//   NWASABI_WEB_OUT  the folder where to write the site (embedded afterwards in the binary).
// Outside cargo (`npm run dev`, `npm run build` by hand), the usual locations are used:
// the module built by `just build-wasm` and a local `dist/` folder.
const here = (path: string) => fileURLToPath(new URL(path, import.meta.url));
const wasm = process.env.NWASABI_WASM ?? here("../target/wasm32-unknown-unknown/wasm/nwasabi.wasm");
const outDir = process.env.NWASABI_WEB_OUT ?? here("./dist");
// The version of Nwasabi, shown in "About": that of `package.json`, which `just version` keeps in line with the crate.
const version: string = JSON.parse(readFileSync(here("./package.json"), "utf8")).version;

// Text specific to whoever builds the site, shown in the "i" window of the top bar (simple Markdown):
//   NWASABI_INFO       the text itself;
//   NWASABI_INFO_FILE  or the path of a Markdown file;
//   NWASABI_INFO_TITLE the window's title (by default "Information").
// Without text, the "i" button does not appear.
const infoFile = process.env.NWASABI_INFO_FILE;
const info = infoFile ? readFileSync(infoFile, "utf8") : (process.env.NWASABI_INFO ?? "");

// Relative paths so the site can be served from anywhere.
export default defineConfig({
  base: "./",
  plugins: [vue()],
  define: {
    __NWASABI_VERSION__: JSON.stringify(version),
    __NWASABI_INFO__: JSON.stringify(info.trim()),
    __NWASABI_INFO_TITLE__: JSON.stringify(process.env.NWASABI_INFO_TITLE ?? ""),
  },
    // `import "nwasabi.wasm?url"` designates the built module (the `?url` query is kept).
  resolve: { alias: [{ find: /^nwasabi\.wasm(\?.*)?$/, replacement: `${wasm}$1` }] },
    // `allowedHosts: true`: the dev server answers whatever domain name is used (tunnel, local name...).
  server: { allowedHosts: true, fs: { allow: [here(".."), here("../target")] } },
    // The emulator is a single page: its code (Vue, the translations, the interface) fits in one file of about 600 KiB.
  build: { outDir, emptyOutDir: true, assetsInlineLimit: 0, chunkSizeWarningLimit: 700 },
});
