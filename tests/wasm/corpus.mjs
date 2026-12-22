// Folder of third-party .nwa files for the tests: argument, else NWASABI_CORPUS, else `local/nwa` if it exists.
// With none of the three, the tests that need it are skipped with a message; with NWASABI_REQUIRE_CORPUS=1, they fail.
import { existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

export function corpusDir() {
  const given = process.argv[2] || process.env.NWASABI_CORPUS;
  if (given) return given;
  const fallback = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "local", "nwa");
  if (existsSync(fallback)) return fallback;
  const required = process.env.NWASABI_REQUIRE_CORPUS;
  if (required && required !== "0") {
    console.error("NWASABI_REQUIRE_CORPUS is set but no corpus is available (argument, NWASABI_CORPUS or local/nwa)");
    process.exit(1);
  }
  console.error("test skipped: no application corpus (argument, NWASABI_CORPUS or local/nwa)");
  return undefined;
}
