// @nwasabi/js in plain Node.js: no browser, no canvas, no
// `requestAnimationFrame`. The player paces itself with timers and returns the screen as raw
// pixels.
//
//   node tests/wasm/node.mjs <folder of .nwa files>
//
// This test takes about two real seconds. Without a folder (or NWASABI_CORPUS), it is skipped.

import { readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";
import { Player, KeyMap } from "../../packages/js/dist/index.js";
import { corpusDir } from "./corpus.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const wasmPath =
  process.env.NWASABI_WASM ??
  join(here, "..", "..", "target/wasm32-unknown-unknown/wasm/nwasabi.wasm");
const corpus = corpusDir();
if (!corpus) {
  process.exit(0);
}
for (const name of ["window", "document", "requestAnimationFrame", "ImageData", "HTMLCanvasElement"]) {
  assert.equal(typeof globalThis[name], "undefined", `${name} must not exist here`);
}

const file = readdirSync(corpus).find((f) => f.startsWith("minesweeper-1.0.2"));
const nwa = new Uint8Array(readFileSync(join(corpus, file)));

let frames = 0;
let lastFrame = null;
const player = await Player.create(readFileSync(wasmPath), {
  onFrame(frame) {
    frames++;
    lastFrame = { width: frame.width, height: frame.height, pixels: frame.rgb565.length, rgba: frame.rgba(), time: frame.timeMs };
  },
});
assert.ok(player.load(nwa, file), player.state.error);
await new Promise((resolve) => setTimeout(resolve, 1500));
player.stop();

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

check("the player runs by itself at ~60 frames per second with Node's timers", () => {
  assert.ok(frames >= 60 && frames <= 110, `${frames} frames in 1.5 s`);
});
check("the screen comes out as raw pixels (RGB565 and RGBA)", () => {
  assert.deepEqual([lastFrame.width, lastFrame.height, lastFrame.pixels], [320, 240, 76800]);
  assert.equal(lastFrame.rgba.length, 320 * 240 * 4);
  assert.ok(lastFrame.rgba.some((v, i) => i % 4 !== 3 && v !== 0), "some pixels are lit");
  assert.equal(player.rgba().length, 320 * 240 * 4);
  assert.equal(player.framebuffer().length, 76800);
});
check("simulation time follows real time", () => {
  assert.ok(Math.abs(player.time() - 1500) <= 250, `${player.time()} ms`);
});
const framesAtStop = frames;
await new Promise((resolve) => setTimeout(resolve, 200));
check("after stop(), no more frames (the timer is canceled)", () => {
  assert.equal(frames, framesAtStop);
});
check("the key table does not depend on the browser", () => {
  assert.deepEqual(KeyMap.default().resolve("", "Enter"), ["ok"]);
});

process.exitCode = failures ? 1 : 0;
