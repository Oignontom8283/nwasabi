// Copie à la racine du paquet ce qu'il publie sans le versionner : le module compilé par `just build-wasm`
// (`NWASABI_WASM` désigne un autre fichier), et les textes de licence du dépôt (le module est le cœur de nwasabi
// compilé : il a la même licence que lui, l'AGPL-3.0 avec l'exception de liaison).
import { copyFileSync, existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "../../..");
const wasm = process.env.NWASABI_WASM ?? join(root, "target/wasm32-unknown-unknown/wasm/nwasabi.wasm");
if (!existsSync(wasm)) {
  console.error(`module introuvable : ${wasm}\nLancer d'abord « just build-wasm ».`);
  process.exit(1);
}
const copies = [
  [wasm, "nwasabi.wasm"],
  [join(root, "LICENSE"), "LICENSE"],
  [join(root, "LINKING-EXCEPTION"), "LINKING-EXCEPTION"],
];
for (const [source, name] of copies) {
  copyFileSync(source, join(here, "..", name));
  console.log(`copié : ${source}`);
}
