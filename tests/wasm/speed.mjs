// The player's processor speed: model, custom frequency, no limit.
//
//   node tests/wasm/speed.mjs <folder of .nwa files>
//
// As for the clock, time and the scheduler are simulated: the test is deterministic. The test
// application (sierpinski) computes without ever waiting for a frame: what it runs per frame therefore
// depends only on the speed. Without a folder (or without NWASABI_CORPUS), the test is skipped.

import { readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";
import { DEFAULT_CUSTOM_MHZ, Player } from "../../packages/js/dist/index.js";
import { corpusDir } from "./corpus.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..");
const wasmPath =
  process.env.NWASABI_WASM ?? join(root, "target/wasm32-unknown-unknown/wasm/nwasabi.wasm");
const corpus = corpusDir();
if (!corpus) {
  process.exit(0);
}

// Time does not pass while a frame runs: only the frequency limit bounds it.
let now = 0;
let callbacks = [];
const scheduler = {
  now: () => now,
  request: (callback) => callbacks.push(callback),
  cancel: () => {
    callbacks = [];
  },
};
const FRAME_MS = 1000 / 60;
/** Makes `frames` 60 Hz frames pass. */
function frames(count) {
  for (let i = 0; i < count; i++) {
    now += FRAME_MS;
    const due = callbacks;
    callbacks = [];
    for (const callback of due) callback(now);
  }
}

const file = readdirSync(corpus).find((f) => f.startsWith("sierpinski"));
assert.ok(file, "sierpinski.nwa in the corpus");
const nwa = new Uint8Array(readFileSync(join(corpus, file)));
const wasm = readFileSync(wasmPath);

/** Instructions run by the application during `count` frames, for a player set as requested. */
async function executed(count, options = {}, tweak = () => {}) {
  now = 0;
  callbacks = [];
  const player = await Player.create(wasm, { scheduler, slice: 20_000, ...options });
  assert.ok(player.load(nwa, "sierpinski"));
  tweak(player);
  const before = player.state.instructions;
  frames(count);
  player.stop();
  return { player, instructions: player.state.instructions - before };
}

let failures = 0;
const check = async (name, fn) => {
  try {
    await fn();
    console.log(`ok   ${name}`);
  } catch (e) {
    failures++;
    console.log(`FAIL ${name}\n     ${e.message}`);
  }
};
const near = (actual, expected, tolerance = 0.03) =>
  assert.ok(
    Math.abs(actual - expected) <= expected * tolerance,
    `${actual} instructions, ${expected} expected (± ${tolerance * 100} %)`,
  );

await check("the initial state: model, custom defaults to 192 MHz", async () => {
  const player = await Player.create(wasm, { scheduler });
  assert.equal(player.state.speed, "model");
  assert.equal(player.state.customMhz, DEFAULT_CUSTOM_MHZ);
  assert.equal(DEFAULT_CUSTOM_MHZ, 192);
  assert.equal(player.state.limitMhz, 192, "N0110 frequency");
});

await check("the frequency follows the model", async () => {
  const player = await Player.create(wasm, { scheduler });
  player.changeModel("n0120");
  assert.equal(player.state.limitMhz, 540);
  player.changeModel("n0115");
  assert.equal(player.state.limitMhz, 192);
});

await check("in custom mode, the application runs what the frequency allows", async () => {
  // 10 frames (166.7 ms) at 10 MHz: 1.667 million instructions; at 40 MHz: four times more.
  const slow = await executed(10, { speed: "custom", customMhz: 10 });
  near(slow.instructions, 10 * FRAME_MS * 1000 * 10);
  const fast = await executed(10, { speed: "custom", customMhz: 40 });
  near(fast.instructions, 10 * FRAME_MS * 1000 * 40);
  assert.equal(slow.player.state.limitMhz, 10);
});

await check("model mode applies the model's frequency", async () => {
  const { instructions, player } = await executed(5);
  near(instructions, 5 * FRAME_MS * 1000 * 192);
  assert.equal(player.state.limitMhz, 192);
});

await check("the custom frequency is ignored outside custom mode", async () => {
  const model = await executed(5, { customMhz: 10 });
  near(model.instructions, 5 * FRAME_MS * 1000 * 192);
  assert.equal(model.player.state.customMhz, 10);
});

await check("speed and frequency can be changed while running", async () => {
  const { player, instructions } = await executed(5, { speed: "custom", customMhz: 10 });
  near(instructions, 5 * FRAME_MS * 1000 * 10);
  player.setCustomMhz(30);
  assert.equal(player.state.limitMhz, 30);
  player.setSpeed("model");
  assert.equal(player.state.limitMhz, 192);
  player.setCustomMhz(20); // no effect while the mode is "model"
  assert.equal(player.state.limitMhz, 192);
  player.setSpeed("custom");
  assert.equal(player.state.limitMhz, 20);
  // A frequency rejected by the module is ignored.
  player.setCustomMhz(0);
  assert.equal(player.state.customMhz, 20);
  assert.equal(player.state.limitMhz, 20);
});

await check("with no limit, the application runs much more than the model's frequency", async () => {
  const max = await executed(2, { speed: "max" });
  assert.equal(max.player.state.limitMhz, null);
  const model = await executed(2);
  assert.ok(
    max.instructions > 4 * model.instructions,
    `${max.instructions} instructions with no limit, ${model.instructions} at the model's pace`,
  );
});

await check("with a limited frequency, the application's time stays real time", async () => {
  const { player } = await executed(30, { speed: "custom", customMhz: 10 });
  const appMs = player.call({ cmd: "time" }).time_ms;
  assert.ok(Math.abs(appMs - 30 * FRAME_MS) < 2, `${appMs} ms for ${30 * FRAME_MS} real ms`);
});

if (failures) {
  console.log(`${failures} failure(s)`);
  process.exit(1);
}
