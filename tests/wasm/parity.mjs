// Native / WebAssembly parity: the same application, run by the wasm module under Node.js,
// must give exactly the same screens as the native version (references in tests/golden/).
//
//   node tests/wasm/parity.mjs <folder of .nwa files>
//
// Without a folder (or without the NWASABI_CORPUS variable), the test is skipped.

import { readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";
import { Nwasabi, toBase64, fromBase64 } from "../../packages/js/dist/index.js";
import { corpusDir } from "./corpus.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..");
const wasmPath =
  process.env.NWASABI_WASM ?? join(root, "target/wasm32-unknown-unknown/wasm/nwasabi.wasm");

const corpus = corpusDir();
const emu = await Nwasabi.load(readFileSync(wasmPath));
let failures = 0;
const check = (name, fn) => {
  try {
    fn();
    console.log(`ok   ${name}`);
  } catch (e) {
    failures++;
    console.log(`FAIL ${name}\n     ${e.message}`);
  }
};

// --- without a corpus: the protocol and files ---------------------------------------------
check("help lists the commands", () => {
  const reply = emu.call({ cmd: "help" });
  assert.ok(reply.commands.includes("fs_write"));
});
check("errors are replies", () => {
  const reply = emu.request({ cmd: "fs_list" });
  assert.equal(reply.ok, false);
  assert.match(reply.error, /no device/);
});
check("files and settings", () => {
  emu.call({ cmd: "new", model: "n0120" });
  emu.call({ cmd: "fs_write", name: "a.py", text: "print(1)", python: true, auto_import: true });
  assert.equal(emu.call({ cmd: "fs_list" }).files.length, 1);
  assert.equal(emu.call({ cmd: "fs_read", name: "a.py", python: true }).text, "print(1)");
  emu.call({ cmd: "settings_set", name: "device_name", value: "wasm" });
  const st = emu.call({ cmd: "inspect" }).structures;
  assert.equal(st.device_name, "wasm");
  assert.equal(st.sram_base, 0x24000000);
});
check("black screen at the start", () => {
  const pixels = emu.framebuffer();
  assert.equal(pixels.length, 320 * 240);
  assert.ok(pixels.every((p) => p === 0));
});

// --- with a corpus: same screens as native --------------------------------------------------
if (!corpus) {
} else {
  const golden = new Map(
    readFileSync(join(root, "tests/golden/screens.tsv"), "utf8")
      .split("\n")
      .filter((l) => l && !l.startsWith("#"))
      .map((l) => l.split("\t"))
      .map(([name, stop, frames, instructions, crc]) => [name, { stop, instructions, crc }]),
  );
  // Applications that run exactly 40 M instructions without sleeping: same final state.
  // (recent conway and minesweeper are made for the N0120: the corpus test reruns them there.)
  const apps = [
    ["sierpinski", "n0110"],
    ["mandelbrot", "n0110"],
    ["periodic", "n0110"],
    ["conway-1.2.3", "n0120"],
    ["minesweeper-1.3.5", "n0120"],
  ];
  for (const [name, model] of apps) {
    const file = readdirSync(corpus).find((f) => f.startsWith(name));
    if (!file) continue;
    check(`screen parity ${name}`, () => {
      const nwa = readFileSync(join(corpus, file));
      emu.call({ cmd: "load", model, nwa: toBase64(nwa) });
      emu.call({ cmd: "run", instructions: 40_000_000 });
      const crc = emu.call({ cmd: "screen" }).crc32;
      assert.equal(crc, golden.get(name).crc, "screen fingerprint differs from native");
    });
  }
  check("capture: raw RGBA pixels", () => {
    const rgba = fromBase64(emu.call({ cmd: "screen", rgba: true }).rgba);
    assert.equal(rgba.length, 320 * 240 * 4);
  });
}

process.exit(failures ? 1 : 0);
