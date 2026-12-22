// The web UI's value search (web/src/scan.ts), on a made-up memory.
//
//   node tests/web/scan.mjs
//
// The module is written in TypeScript: we transpile it (with web/'s TypeScript) into a temporary folder before loading it.

import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const ts = createRequire(join(root, "web", "package.json"))("typescript");
const source = readFileSync(join(root, "web", "src", "scan.ts"), "utf8");
const { outputText } = ts.transpileModule(source, { compilerOptions: { module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ES2022 } });
const out = join(mkdtempSync(join(tmpdir(), "nwasabi-scan-")), "scan.mjs");
writeFileSync(out, outputText);
const { Scan, SIZE, decode, encode, formatValue, matches, parseValue, tile, valueBytes } = await import(pathToFileURL(out).href);

const BASE = 0x2000_0000;
const memory = new Uint8Array(150_000); // more than one read slice (64 KiB): we cross the boundaries
const read = async (address, length) => {
  const at = address - BASE;
  return at < 0 || at + length > memory.length ? null : memory.slice(at, at + length);
};
const put = (offset, value, type) => memory.set(encode(value, type), offset);
const regions = [{ base: BASE, size: memory.length }];
const ok = (name) => console.log(`ok   ${name}`);

// Values: writing, reading, input, display.
for (const [type, value] of [["u8", 200], ["i8", -5], ["u16", 65000], ["i16", -300], ["u32", 4_000_000_000], ["i32", -70000], ["f32", 1.5], ["f64", -2.25]]) {
  const bytes = encode(value, type);
  assert.equal(bytes.length, SIZE[type]);
  assert.equal(decode(new DataView(bytes.buffer), 0, type), value, type);
}
ok("encode then decode give back the value, for each type");

assert.equal(parseValue("42", "u8"), 42);
assert.equal(parseValue("0xff", "u8"), 255);
assert.equal(parseValue("256", "u8"), null);
assert.equal(parseValue("-1", "u16"), null);
assert.equal(parseValue("-1", "i16"), -1);
assert.equal(parseValue("1,5", "f32"), 1.5);
assert.equal(parseValue("abc", "i32"), null);
assert.equal(parseValue("", "u32"), null);
assert.equal(formatValue(0.10000000149011612, "f32"), "0.1");
ok("entered values are validated for their type");

// First search: a value placed in three spots, one of them straddling two slices.
put(100, 12345, "u32");
put(65_536 - 2, 12345, "u32"); // aligned on 2 only
put(70_000, 12345, "u32");
let scan = new Scan();
await scan.first(regions, read, { compare: "exact", type: "u32", a: 12345 });
assert.deepEqual(scan.addresses, [BASE + 100, BASE + 70_000], "aligned: the 2-byte aligned address is not seen");
await scan.first(regions, read, { compare: "exact", type: "u32", a: 12345 }, false);
assert.deepEqual(scan.addresses, [BASE + 100, BASE + 65_534, BASE + 70_000], "unaligned: the value straddling two slices is found");
ok("first exact search, with or without alignment, across the slices");

// Next search: change two of the three values, narrow down.
put(100, 777, "u32");
put(70_000, 12346, "u32");
await scan.next(read, { compare: "exact", type: "u32", a: 777 });
assert.deepEqual(scan.addresses, [BASE + 100]);
assert.deepEqual(scan.previous, [12345]);
assert.deepEqual(scan.values, [777]);
ok("the next search keeps only what has the new value");

// Unknown initial value, then "changed" / "increased".
memory.fill(0);
put(8, 10, "u8");
put(9, 10, "u8");
put(10, 10, "u8");
scan = new Scan();
await scan.first(regions, read, { compare: "unknown", type: "u8" });
assert.equal(scan.count, memory.length, "all addresses are kept");
put(8, 11, "u8"); // augmente
put(9, 9, "u8"); // diminue
await scan.next(read, { compare: "changed", type: "u8" });
assert.deepEqual(scan.addresses, [BASE + 8, BASE + 9]);
put(8, 12, "u8");
await scan.next(read, { compare: "increased", type: "u8" });
assert.deepEqual(scan.addresses, [BASE + 8]);
await scan.next(read, { compare: "unchanged", type: "u8" });
assert.deepEqual(scan.addresses, [BASE + 8], "unchanged since the previous search");
ok("unknown value then changed, increased, unchanged");

// Simple comparisons and floats.
assert.ok(matches({ compare: "between", type: "i16", a: 10, b: -10 }, 0));
assert.ok(!matches({ compare: "between", type: "i16", a: 10, b: -10 }, 11));
assert.ok(matches({ compare: "greater", type: "u8", a: 5 }, 6));
assert.ok(!matches({ compare: "less", type: "u8", a: 5 }, 6));
assert.ok(!matches({ compare: "changed", type: "u8" }, 3), "without a previous value, nothing has changed");
assert.ok(matches({ compare: "exact", type: "f32", a: 0.1 }, Math.fround(0.1)));
assert.ok(!matches({ compare: "exact", type: "f32", a: 0.1 }, Number.NaN));
memory.fill(0);
put(40, 3.75, "f32");
scan = new Scan();
await scan.first(regions, read, { compare: "exact", type: "f32", a: 3.75 });
assert.deepEqual(scan.addresses, [BASE + 40]);
ok("comparaisons, flottants 32 bits");

// The results limit stops the search without crashing.
memory.fill(0);
scan = new Scan(100);
await scan.first(regions, read, { compare: "exact", type: "u8", a: 0 });
assert.equal(scan.count, 100);
assert.ok(scan.truncated);
ok("the results limit is respected and reported");

// Values entered for writing: decimal or hexadecimal, little or big endian, repetition over an area.
const hex = (bytes) => [...bytes].map((b) => b.toString(16).padStart(2, "0")).join(" ");
assert.equal(hex(valueBytes("u32", "dec", "305419896")), "78 56 34 12");
assert.equal(hex(valueBytes("u32", "hex", "0x12345678")), "78 56 34 12", "hexadecimal reads most significant first");
assert.equal(hex(valueBytes("u32", "hex", "12345678", true)), "12 34 56 78", "big-endian: same order as the text");
assert.equal(hex(valueBytes("u16", "hex", "ff")), "ff 00", "fewer digits than bytes: padded with high-order zeros");
assert.equal(hex(valueBytes("i16", "dec", "-2")), "fe ff");
assert.equal(hex(valueBytes("f32", "dec", "1,5")), "00 00 c0 3f");
assert.equal(hex(valueBytes("f32", "hex", "3fc00000")), "00 00 c0 3f", "raw bytes of a float");
assert.equal(hex(valueBytes("u8", "dec", "255")), "ff");
assert.equal(valueBytes("u8", "dec", "256"), null);
assert.equal(valueBytes("u8", "hex", "100"), null, "more digits than bytes");
assert.equal(valueBytes("u32", "hex", "xyz"), null);
assert.equal(hex(tile(Uint8Array.of(1, 2, 3), 7)), "01 02 03 01 02 03 01", "repeated and cut to the area's length");
ok("entered values: decimal, hexadecimal, byte order, repetition");
