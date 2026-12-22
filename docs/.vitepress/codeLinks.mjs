// Links to the source code from the documentation.
//
// In a page: `[`step_inline`](code:src/cpu/exec.rs#step_inline)`. At build time, this link is replaced by
// the GitHub address of the file, with the **lines** of the definition (`#L102-L155`). The symbol is searched in the file
// at build time: if it was renamed or removed, **the build fails**, which keeps the documentation
// up to date with the code.
//
// Forms accepted after `code:`:
//   path/to/file.rs                    the whole file
//   path/to/folder/                    a folder
//   path/to/file.rs#name               the definition of `name` (fn, struct, enum, trait, type, const, static, mod, class, function…)
//   path/to/file.rs#name:2             the 2nd definition of this name in the file
//   path/to/file.rs#~text              the first line that contains `text`
//   path/to/file.rs#L10-L40            given lines
//
// The targeted branch or tag is `NWASABI_REF` (`main` by default).

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const repo = "https://github.com/Oignontom8283/nwasabi";
const ref = process.env.NWASABI_REF ?? "main";

const cache = new Map();
function lines(file) {
  if (!cache.has(file)) cache.set(file, fs.readFileSync(path.join(root, file), "utf8").split("\n"));
  return cache.get(file);
}

const escape = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** Expression that recognizes the line where `name` is defined. */
function definition(name) {
  const n = escape(name);
  return new RegExp(
    `^\\s*(?:pub(?:\\([a-z]+\\))?\\s+)?(?:export\\s+)?(?:default\\s+)?(?:async\\s+)?(?:unsafe\\s+)?(?:extern\\s+"C"\\s+)?(?:const\\s+)?(?:fn|struct|enum|trait|type|mod|static|const|class|interface|function|let|def)\\s+${n}\\b|^\\s*(?:pub(?:\\([a-z]+\\))?\\s+)?(?:static\\s+)?${n}\\s*[:=]|^\\s*(?:(?:private|public|protected|static|async|readonly)\\s+)*${n}\\s*(?:<[^>]*>)?\\(.*\\{\\s*$`,
  );
}

/** Last line of the block that starts at `start` (0-indexed): matched braces, or the line itself if it ends with `;`. */
function end(all, start) {
  let depth = 0;
  let opened = false;
  for (let i = start; i < Math.min(all.length, start + 600); i++) {
    const text = all[i].replace(/\/\/.*$/, "").replace(/"(?:[^"\\]|\\.)*"/g, '""').replace(/'(?:[^'\\]|\\.)'/g, "''");
    for (const c of text) {
      if (c === "{") {
        depth++;
        opened = true;
      } else if (c === "}") depth--;
    }
    if (opened && depth <= 0) return i;
    if (!opened && /;\s*$/.test(text)) return i;
  }
  return start;
}

export function resolve(spec, where) {
  const [file, anchor] = spec.split("#");
  const full = path.join(root, file);
  if (!fs.existsSync(full)) throw new Error(`code: "${spec}" (${where}): file not found`);
  if (file.endsWith("/")) return `${repo}/tree/${ref}/${file}`;
  const base = `${repo}/blob/${ref}/${file}`;
  if (!anchor) return base;
  const range = anchor.match(/^L(\d+)(?:-L(\d+))?$/);
  if (range) return `${base}#L${range[1]}${range[2] ? `-L${range[2]}` : ""}`;
  const all = lines(file);
  let index = -1;
  if (anchor.startsWith("~")) {
    index = all.findIndex((l) => l.includes(anchor.slice(1)));
  } else {
    const [name, nth = "1"] = anchor.split(":");
    const re = definition(name);
    let seen = 0;
    for (let i = 0; i < all.length; i++) {
      if (re.test(all[i]) && ++seen === Number(nth)) {
        index = i;
        break;
      }
    }
  }
  if (index < 0) throw new Error(`code: "${spec}" (${where}): definition not found in ${file}`);
  const last = end(all, index);
  return `${base}#L${index + 1}${last > index ? `-L${last + 1}` : ""}`;
}

export function codeLinks(md) {
  md.core.ruler.push("nwasabi_code_links", (state) => {
    const where = state.env?.relativePath ?? "?";
    for (const block of state.tokens) {
      if (block.type !== "inline" || !block.children) continue;
      for (const token of block.children) {
        // A badly written `code:` link (spaces, forgotten parenthesis) is not recognized by Markdown: we detect it.
        if (token.type === "text" && /\]\(<?code:/.test(token.content)) {
          throw new Error(`code: malformed link in ${where}: ${token.content.slice(0, 120)}`);
        }
        if (token.type !== "link_open") continue;
        const href = token.attrGet("href");
        if (!href?.startsWith("code:")) continue;
        token.attrSet("href", resolve(decodeURIComponent(href.slice(5)), where));
      }
    }
  });
}
