// The player's clock: the application only sees the time that really elapsed while the
// simulation runs. A pause, or a hidden tab, stops time for it.
//
//   node tests/wasm/player.mjs <folder of .nwa files>
//
// Time and the scheduler are simulated (`PlayerOptions.scheduler`): the test is instant and
// deterministic, and needs no browser API. Without a
// folder (or without NWASABI_CORPUS), the test is skipped.

import { readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";
import { Player } from "../../packages/js/dist/index.js";
import { corpusDir } from "./corpus.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..");
const wasmPath =
  process.env.NWASABI_WASM ?? join(root, "target/wasm32-unknown-unknown/wasm/nwasabi.wasm");
const corpus = corpusDir();
if (!corpus) {
  process.exit(0);
}

// --- simulated time and animation -----------------------------------------------------------------
let now = 0;
let callbacks = [];
const scheduler = {
  now: () => now,
  request: (callback) => callbacks.push(callback),
  cancel: () => {
    callbacks = [];
  },
};
/** Makes `ms` real milliseconds pass, one frame every `step` ms. */
function wait(ms, step = 1000 / 60) {
  for (let t = 0; t < ms; t += step) {
    now += step;
    const due = callbacks;
    callbacks = [];
    for (const callback of due) callback(now);
  }
}

const file = readdirSync(corpus).find((f) => f.startsWith("compressor-1.0.0"));
assert.ok(file, "compressor-1.0.0.nwa in the corpus");
const nwa = new Uint8Array(readFileSync(join(corpus, file)));

const player = await Player.create(readFileSync(wasmPath), { scheduler });
/** Time seen by the application (ms), without making it run more than one instruction. */
const appTime = () => player.call({ cmd: "run", instructions: 1 }).time_ms;
/** Number of keyboard reads made by the application. */
const scans = () => player.call({ cmd: "svc_stats" }).counts.find((c) => c.svc === 34)?.calls ?? 0;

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

assert.ok(player.load(nwa, "compressor"));
wait(1000);
const t1 = appTime();
check("the application's time follows real time (1 s ≈ 1000 ms)", () => {
  assert.ok(Math.abs(t1 - 1000) <= 50, `time seen: ${t1} ms`);
});

check("a pause is not seen by the application", () => {
  player.stop();
  wait(10_000); // ten real seconds during which nothing runs
  const during = appTime();
  assert.equal(during, t1, "time must not advance during the pause");
  player.start();
  wait(1000);
  const t2 = appTime();
  assert.ok(Math.abs(t2 - t1 - 1000) <= 100, `after the pause: +${t2 - t1} ms instead of ~1000`);
});

check("the simulation counter gives the time seen by the application, at any moment", () => {
  const a = player.time();
  assert.ok(Math.abs(a - appTime()) < 1, "same time as the program's");
  wait(500);
  const b = player.time();
  assert.ok(Math.abs(b - a - 500) <= 60, `+${b - a} ms in 500 real ms`);
  assert.equal(player.state.timeMs >= a, true, "state.timeMs follows at each frame");
  player.stop();
  wait(3000);
  assert.equal(player.time(), b, "frozen during the pause");
  player.start();
});

check("a very late frame is capped at 250 ms (safeguard)", () => {
  const before = appTime();
  now += 5000; // no browser frame during this time (frozen machine)
  wait(1000 / 60); // the first frame that comes back
  const after = appTime();
  assert.ok(after - before <= 250 + 20, `+${after - before} ms`);
});

check("msleep(10) really lasts ~10 real ms (≈ 100 keyboard reads per second)", () => {
  const before = scans();
  wait(1000);
  const n = scans() - before;
  assert.ok(n >= 85 && n <= 115, `${n} reads in one real second`);
});

check("a 144 Hz display keeps the pace of 60 frames per second", () => {
  const frames = player.state.frames;
  const before = appTime();
  wait(1000, 1000 / 144);
  assert.ok(Math.abs(appTime() - before - 1000) <= 60, "time still follows real time");
  assert.ok(player.state.frames - frames <= 70, `${player.state.frames - frames} frames in 1 s`);
});

process.exit(failures ? 1 : 0);
