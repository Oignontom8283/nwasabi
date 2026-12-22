// Copies into the package root what it publishes without versioning it: the module built by `just build-wasm`
// (`NWASABI_WASM` points to another file), and the repository's license texts (the module is the compiled nwasabi
// core: it has the same license, AGPL-3.0 with the linking exception).
import { copyFileSync, existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "../../..");
const wasm = process.env.NWASABI_WASM ?? join(root, "target/wasm32-unknown-unknown/wasm/nwasabi.wasm");
if (!existsSync(wasm)) {
  console.error(`module not found: ${wasm}\nRun \`just build-wasm\` first.`);
  process.exit(1);
}
const copies = [
  [wasm, "nwasabi.wasm"],
  [join(root, "LICENSE"), "LICENSE"],
  [join(root, "LINKING-EXCEPTION"), "LINKING-EXCEPTION"],
];
for (const [source, name] of copies) {
  copyFileSync(source, join(here, "..", name));
  console.log(`copied: ${source}`);
}
