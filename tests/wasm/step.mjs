// The player's frame-by-frame advance (when paused), with a committed test application (no corpus needed).
//
//   node tests/wasm/step.mjs

import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";
import { Player } from "../../packages/js/dist/index.js";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const wasm = readFileSync(process.env.NWASABI_WASM ?? join(root, "target/wasm32-unknown-unknown/wasm/nwasabi.wasm"));
const nwa = new Uint8Array(readFileSync(join(root, "tests/apps/bin/keys.nwa")));

const player = await Player.create(wasm, { scheduler: { now: () => 0, request: () => 0, cancel: () => {} } });
assert.equal(player.stepFrame(), false, "without an application, nothing advances");
assert.ok(player.load(nwa, "keys"));
player.stop();
const frames = player.state.frames;
const time = player.time();
assert.equal(player.stepFrame(), true);
assert.equal(player.state.frames, frames + 1, "one more frame");
const elapsed = player.time() - time;
assert.ok(elapsed >= 1000 / 60 - 0.5 && elapsed < 40, `1/60 s passes for the application (${elapsed} ms)`);
player.stepFrame();
player.stepFrame();
assert.equal(player.state.frames, frames + 3, "three frames after three steps");
assert.equal(player.state.running, false, "the simulation stays paused");
console.log("ok   frame-by-frame advance: one frame and 1/60 s per step, simulation paused");
