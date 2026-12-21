// The web UI's language files: same keys everywhere, no empty text, and every key
// hard-coded in the code (`t("...")`) exists.
//
//   node tests/web/locales.mjs

import { readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const web = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "web", "src");
const flatten = (object, prefix = "") =>
  Object.entries(object).flatMap(([key, value]) =>
    typeof value === "object" ? flatten(value, `${prefix}${key}.`) : [[`${prefix}${key}`, value]],
  );
const load = (code) => Object.fromEntries(flatten(JSON.parse(readFileSync(join(web, "locales", `${code}.json`), "utf8"))));
const locales = Object.fromEntries(readdirSync(join(web, "locales")).map((f) => [f.replace(".json", ""), load(f.replace(".json", ""))]));

const problems = [];
const codes = Object.keys(locales);
const all = new Set(codes.flatMap((c) => Object.keys(locales[c])));
for (const key of all) {
  for (const code of codes) {
    const text = locales[code][key];
    if (text === undefined) problems.push(`${code}: missing key \`${key}\``);
    else if (String(text).trim() === "") problems.push(`${code}: empty text \`${key}\``);
  }
}
// The {name} parameters must be the same in all languages.
for (const key of all) {
  const params = codes.map((c) => [...String(locales[c][key] ?? "").matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(","));
  if (new Set(params).size > 1) problems.push(`different parameters for \`${key}\`: ${params.join(" | ")}`);
}

// Keys used in the code: `t("a.b")`, `t('a.b')`; built keys (`t(\`a.${x}\`)`) are not checked.
const files = [];
const walk = (dir) => {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) walk(path);
    else if (/\.(vue|ts)$/.test(name)) files.push(path);
  }
};
walk(web);
const used = new Set();
for (const file of files) {
  for (const m of readFileSync(file, "utf8").matchAll(/\bt\(\s*["']([\w.]+)["']/g)) used.add(m[1]);
}
for (const key of used) if (!all.has(key)) problems.push(`used but missing from the languages: \`${key}\``);

// Keys that nobody uses: hard-coded somewhere (any quote), or covered by a built key
// (`a.b.${x}`, `${base}Hint`). The others are to be removed from the language files.
const source = files.map((f) => readFileSync(f, "utf8")).join("\n");
const prefixes = [...source.matchAll(/[`"']([\w.]+?)\.?\$\{/g)].map((m) => m[1]);
const suffixes = [...source.matchAll(/\}(\w+)`/g)].map((m) => m[1]);
// Groups read as a whole object, not key by key: `asm` (the tooltips of thumbDocs.ts, in AsmTable.vue).
prefixes.push("asm");
for (const key of all) {
  const written = source.includes(`"${key}"`) || source.includes(`'${key}'`) || source.includes(`\`${key}\``);
  const built = prefixes.some((p) => key === p || key.startsWith(`${p}.`)) || suffixes.some((s) => key.endsWith(s));
  if (!written && !built) problems.push(`unused key: \`${key}\` (remove it from the language files)`);
}

if (problems.length) {
  console.log(problems.join("\n"));
  process.exit(1);
}
console.log(`ok   ${all.size} texts, ${codes.length} languages (${codes.join(", ")}), ${used.size} keys used in the code`);
