// Instruction descriptions and jump kinds (web/src/thumbDocs.ts), with the texts of both UI languages.
//
//   node tests/web/thumbdocs.mjs

import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const ts = createRequire(join(root, "web", "package.json"))("typescript");
const { outputText } = ts.transpileModule(readFileSync(join(root, "web", "src", "thumbDocs.ts"), "utf8"), { compilerOptions: { module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ES2022 } });
const out = join(mkdtempSync(join(tmpdir(), "nwasabi-docs-")), "thumbDocs.mjs");
writeFileSync(out, outputText);
const thumbDocs = await import(pathToFileURL(out).href);
const texts = (lang) => JSON.parse(readFileSync(join(root, "web", "src", "locales", `${lang}.json`), "utf8")).asm;
const en = texts("en");
const fr = texts("fr");
const describe = (mnemonic) => thumbDocs.describe(mnemonic, en);
const { jumpKind } = thumbDocs;

// Both languages describe the same instructions and conditions.
assert.deepEqual(Object.keys(fr.docs), Object.keys(en.docs));
assert.deepEqual(Object.keys(fr.conditions), Object.keys(en.conditions));

assert.equal(describe("movs").name, "mov");
assert.equal(describe("movs").flags, true);
assert.equal(describe("addeq").name, "add");
assert.match(describe("addeq").condition, /equal/);
assert.equal(describe("bne").name, "b");
assert.equal(describe("vadd.f32").name, "vadd");
assert.equal(describe("subs").flags, true);
assert.equal(describe("ldrb").name, "ldrb");
assert.equal(describe("ite").name, "it");
assert.equal(describe("zzz"), null);
assert.equal(describe("ldrsh").name, "ldrsh");
assert.equal(describe("bls").name, "b", "bls: branch “unsigned lower or equal”, not “bl” + s");

assert.equal(jumpKind("b", "0x100", true), "jump");
assert.equal(jumpKind("bne", "0x100", true), "branch");
assert.equal(jumpKind("bl", "0x100", true), "call");
assert.equal(jumpKind("blx", "r3", false), "indirect");
assert.equal(jumpKind("bx", "lr", false), "return");
assert.equal(jumpKind("bx", "r2", false), "indirect");
assert.equal(jumpKind("pop", "{r4, pc}", false), "return");
assert.equal(jumpKind("pop", "{r4, r5}", false), null);
assert.equal(jumpKind("cbz", "r0, 0x10", true), "branch");
assert.equal(jumpKind("movs", "r0, #1", false), null);
assert.equal(jumpKind("bics", "r0, r1", false), null);
assert.match(thumbDocs.tooltip("beq", "0x10", true, en), /Conditional jump/);
assert.match(thumbDocs.tooltip("adds", "r0, r1, r2", false, en), /flags/);
assert.match(thumbDocs.tooltip("addeq", "r0, r1", false, en), /^Only if: equal \(Z = 1\)\.$/m);
assert.match(thumbDocs.tooltip("beq", "0x10", true, fr), /Saut conditionnel/);
assert.match(thumbDocs.tooltip("addeq", "r0, r1", false, fr), /^Seulement si : égal \(Z = 1\)\.$/m);
console.log("ok   instruction descriptions: conditions, suffixes, jump kinds, both languages");
