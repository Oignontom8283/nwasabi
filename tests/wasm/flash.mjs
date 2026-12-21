// Bytes placed in flash (`.nfd`) go through the player: loaded with the application, kept when
// it is restarted, and brought back identical by a saved then restored state.
//
//   node tests/wasm/flash.mjs
//
// Uses the repository's `integer` test application: no corpus needed.

import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";
import { Player } from "../../packages/js/dist/index.js";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..");
const wasmPath =
  process.env.NWASABI_WASM ?? join(root, "target/wasm32-unknown-unknown/wasm/nwasabi.wasm");
const nwa = new Uint8Array(readFileSync(join(root, "tests/apps/bin/integer.nwa")));

const scheduler = { now: () => 0, request: () => 0, cancel: () => {} };
const nfd = {
  nfd: 1,
  active_slot: "a",
  segments: [{ name: "x", address: "0x90400000", content: Buffer.from([1, 2, 3, 4]).toString("base64") }],
};
const read = (player, address) => player.nwasabi.request({ cmd: "memory_read", address, length: 4 }).hex;

const player = await Player.create(readFileSync(wasmPath), { scheduler });
assert.ok(player.load(nwa, "integer.nwa", null, nfd), "loading with bytes in flash");
assert.equal(read(player, 0x90400000), "01020304");

player.restart();
assert.equal(read(player, 0x90400000), "01020304", "kept on restart");

player.changeModel("n0120");
assert.equal(read(player, 0x90400000), "01020304", "kept when the model changes");

player.stop();
const dump = player.dump();
assert.ok(dump?.app?.flash, "the saved state carries the bytes");
const other = await Player.create(readFileSync(wasmPath), { scheduler });
assert.ok(other.restore(dump), "restauration");
assert.equal(read(other, 0x90400000), "01020304", "restored by the restore");

// An invalid document is rejected with an explanation and does not break the player.
assert.equal(player.load(nwa, "integer.nwa", null, { nfd: 1, segments: [{ address: "0x20000000", content: "AQ==" }] }), false);
assert.match(player.state.error ?? "", /external flash/);
console.log("flash: ok");
