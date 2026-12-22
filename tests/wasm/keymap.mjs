// The key mapping (@nwasabi/js): reading NMK files, keyboard, touch gestures.
// No WebAssembly module or corpus: everything runs with a fake calculator and a simulated clock.
//
//   node tests/wasm/keymap.mjs

import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import {
  DEFAULT_NMK,
  GestureRecognizer,
  InputMapper,
  KEYS,
  KeyMap,
  NmkError,
} from "../../packages/js/dist/index.js";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
let failures = 0;
const check = (name, fn) => {
  try {
    fn();
    console.log(`ok   ${name}`);
  } catch (error) {
    failures++;
    console.log(`FAIL ${name}\n     ${error.stack ?? error}`);
  }
};

// --- the files shared with the Rust core (tests/nmk/) ---------------------------------------
const fixtures = join(root, "tests", "nmk");
for (const file of readdirSync(fixtures).filter((f) => f.endsWith(".nmk")).sort()) {
  check(`file ${file}`, () => {
    const text = readFileSync(join(fixtures, file), "utf8");
    const expected = JSON.parse(readFileSync(join(fixtures, file.replace(/\.nmk$/, ".expected.json")), "utf8"));
    let actual;
    try {
      actual = JSON.parse(JSON.stringify(KeyMap.parse(text)));
    } catch (error) {
      assert.ok(error instanceof NmkError, String(error));
      actual = { error_path: error.path };
    }
    assert.deepEqual(actual, expected);
  });
}

check("the default key mapping is the one in src/keymap/default.nmk", () => {
  const file = JSON.parse(readFileSync(join(root, "src", "keymap", "default.nmk"), "utf8"));
  assert.deepEqual(DEFAULT_NMK, file);
});

check("the library's key names are the core's", () => {
  assert.equal(new Set(KEYS).size, KEYS.length);
  assert.equal(KEYS.length, 46);
});

// --- a fake calculator and a simulated clock ----------------------------------------------
function rig(map = KeyMap.default()) {
  const log = [];
  const down = new Set();
  const sink = {
    key(name, isDown) {
      log.push(`${isDown ? "+" : "-"}${name}`);
      if (isDown) down.add(name);
      else down.delete(name);
    },
  };
  let time = 0;
  let timers = [];
  const clock = {
    now: () => time,
    setTimeout: (callback, ms) => {
      const timer = { at: time + ms, callback };
      timers.push(timer);
      return timer;
    },
    clearTimeout: (timer) => {
      timers = timers.filter((t) => t !== timer);
    },
  };
  const advance = (ms) => {
    const end = time + ms;
    for (;;) {
      const next = timers.filter((t) => t.at <= end).sort((a, b) => a.at - b.at)[0];
      if (!next) break;
      timers = timers.filter((t) => t !== next);
      time = next.at;
      next.callback();
    }
    time = end;
  };
  const input = new InputMapper(sink, map, clock);
  const touch = (id, kind, x, y) =>
    input[{ down: "pointerDown", move: "pointerMove", up: "pointerUp" }[kind]]({ pointerId: id, clientX: x, clientY: y });
  return { input, log, down, advance, touch };
}

// --- keyboard -------------------------------------------------------------------------------------
check("a keyboard key presses and releases the calculator key", () => {
  const { input, log } = rig();
  assert.equal(input.hostKey({ code: "Enter", key: "Enter" }, true), true);
  assert.equal(input.hostKey({ code: "Enter", key: "Enter" }, false), true);
  assert.deepEqual(log, ["+ok", "-ok"]);
});

check("an unknown key is not handled", () => {
  const { input, log } = rig();
  assert.equal(input.hostKey({ code: "KeyZ", key: "z" }, true), false);
  assert.equal(input.hostKey({ code: "KeyZ", key: "z" }, false), false);
  assert.deepEqual(log, []);
});

check("a key's auto-repeat presses only once", () => {
  const { input, log } = rig();
  for (let i = 0; i < 5; i++) input.hostKey({ code: "ArrowUp", key: "ArrowUp" }, true);
  input.hostKey({ code: "ArrowUp", key: "ArrowUp" }, false);
  assert.deepEqual(log, ["+up", "-up"]);
});

const wasd = KeyMap.parse(readFileSync(join(fixtures, "wasd.nmk"), "utf8"));

check("position takes precedence over the character, and AZERTY and QWERTY give the same key", () => {
  const { input, log } = rig(wasd);
  input.hostKey({ code: "KeyW", key: "z" }, true); // AZERTY: the key at position W produces "z"
  input.hostKey({ code: "KeyW", key: "w" }, true);
  assert.deepEqual(log, ["+up"]);
});

check("a chord presses all its keys and releases them together", () => {
  const { input, log } = rig(wasd);
  input.hostKey({ code: "KeyQ", key: "q" }, true);
  input.hostKey({ code: "KeyQ", key: "q" }, false);
  assert.deepEqual(log, ["+shift", "+alpha", "-shift", "-alpha"]);
});

check("two inputs on the same key: it stays pressed as long as one is held", () => {
  const map = KeyMap.parse({ nmk: 1, keyboard: { KeyA: "ok", KeyB: ["ok", "back"] } });
  const { input, log, down } = rig(map);
  input.hostKey({ code: "KeyA", key: "a" }, true);
  input.hostKey({ code: "KeyB", key: "b" }, true);
  input.hostKey({ code: "KeyA", key: "a" }, false);
  assert.ok(down.has("ok") && down.has("back"));
  input.hostKey({ code: "KeyB", key: "b" }, false);
  assert.deepEqual(log, ["+ok", "+back", "-ok", "-back"]);
});

check("changing the key mapping releases what was held, and the release follows the old mapping", () => {
  const { input, log, down } = rig(wasd);
  input.hostKey({ code: "KeyW", key: "w" }, true);
  input.setKeyMap(KeyMap.default());
  assert.equal(down.size, 0);
  assert.equal(input.hostKey({ code: "KeyW", key: "w" }, false), false);
  assert.deepEqual(log, ["+up", "-up"]);
});

// --- touch gestures -----------------------------------------------------------------------------
check("a one-finger swipe to the right briefly presses the right arrow (default)", () => {
  const { log, advance, touch } = rig();
  touch(1, "down", 100, 100);
  touch(1, "move", 160, 105);
  touch(1, "up", 180, 105);
  assert.deepEqual(log, ["+right"]);
  advance(79);
  assert.deepEqual(log, ["+right"]);
  advance(2);
  assert.deepEqual(log, ["+right", "-right"]);
});

check("the four default swipes", () => {
  for (const [dx, dy, key] of [[-80, 0, "left"], [80, 0, "right"], [0, -80, "up"], [0, 80, "down"]]) {
    const { log, touch } = rig();
    touch(1, "down", 200, 200);
    touch(1, "up", 200 + dx, 200 + dy);
    assert.deepEqual(log, [`+${key}`]);
  }
});

check("a movement that is too short is not a swipe but a tap, which presses OK (default)", () => {
  const { log, touch } = rig();
  touch(1, "down", 100, 100);
  touch(1, "up", 110, 100);
  assert.deepEqual(log, ["+ok"]);
});

check("a mouse click presses nothing, but a mouse swipe does", () => {
  const { input, log } = rig();
  const mouse = (kind, x, y) => input[{ down: "pointerDown", up: "pointerUp" }[kind]]({ pointerId: 7, pointerType: "mouse", clientX: x, clientY: y });
  mouse("down", 100, 100);
  mouse("up", 100, 100);
  assert.deepEqual(log, []);
  mouse("down", 100, 100);
  mouse("up", 180, 100);
  assert.deepEqual(log, ["+right"]);
});

check("a finger touching the screen presses OK", () => {
  const { input, log } = rig();
  input.pointerDown({ pointerId: 1, pointerType: "touch", clientX: 100, clientY: 100 });
  input.pointerUp({ pointerId: 1, pointerType: "touch", clientX: 100, clientY: 100 });
  assert.deepEqual(log, ["+ok"]);
});

// A half circle (or U-turn): the finger starts, turns and comes back the other way.
const arc = (cx, cy, r, from, to, steps = 18) =>
  Array.from({ length: steps + 1 }, (_, i) => {
    const a = ((from + ((to - from) * i) / steps) * Math.PI) / 180;
    return [Math.round(cx + r * Math.cos(a)), Math.round(cy + r * Math.sin(a))];
  });
const drag = (touch, points) => {
  touch(1, "down", ...points[0]);
  for (const point of points.slice(1, -1)) touch(1, "move", ...point);
  touch(1, "up", ...points[points.length - 1]);
};

check("a half circle presses back (default), in both directions and in all orientations", () => {
  for (const [from, to] of [[-90, 90], [90, -90], [180, 0], [0, -180], [-60, 130], [20, 215]]) {
    const { log, touch } = rig();
    drag(touch, arc(200, 200, 40, from, to));
    assert.deepEqual(log, ["+back"], `from ${from}° to ${to}°`);
  }
});

check("a quarter circle is not a U-turn: it is a swipe", () => {
  const { log, touch } = rig();
  drag(touch, arc(200, 200, 60, -90, 0));
  assert.deepEqual(log, ["+right"]);
});

check("a straight swipe is not a U-turn", () => {
  const { log, touch } = rig();
  drag(touch, [[100, 100], [130, 100], [160, 100], [190, 100], [220, 100]]);
  assert.deepEqual(log, ["+right"]);
});

check("a zigzag is not a U-turn: only its overall displacement counts (a swipe)", () => {
  const { log, touch } = rig();
  drag(touch, [[100, 100], [140, 120], [100, 140], [140, 160], [100, 180], [140, 200]]);
  assert.deepEqual(log, ["+down"]);
});

check("a full circle is not a U-turn", () => {
  const { log, touch } = rig();
  drag(touch, arc(200, 200, 40, 0, 360, 36));
  assert.deepEqual(log, ["+ok"]);
});

check("a small finger tremor stays a tap", () => {
  const { log, touch } = rig();
  drag(touch, [[100, 100], [103, 99], [101, 104], [99, 101], [102, 100]]);
  assert.deepEqual(log, ["+ok"]);
});

const game = KeyMap.parse(readFileSync(join(fixtures, "wasd.nmk"), "utf8"));

check("a long press holds the key as long as the finger stays down", () => {
  const { log, advance, touch } = rig(game);
  touch(1, "down", 50, 50);
  advance(399);
  assert.deepEqual(log, []);
  advance(2);
  assert.deepEqual(log, ["+ok"]);
  advance(1000);
  touch(1, "up", 50, 50);
  assert.deepEqual(log, ["+ok", "-ok"]);
});

check("a short press is not a long press: it is a brief tap", () => {
  const { log, advance, touch } = rig(game);
  touch(1, "down", 50, 50);
  advance(100);
  touch(1, "up", 50, 50);
  assert.deepEqual(log, ["+ok"]);
  advance(1000);
  assert.deepEqual(log, ["+ok", "-ok"]);
});

check("a two-finger tap presses the rule's key", () => {
  const { log, advance, touch } = rig(game);
  touch(1, "down", 50, 50);
  touch(2, "down", 90, 50);
  advance(50);
  touch(2, "up", 90, 50);
  touch(1, "up", 50, 50);
  assert.deepEqual(log, ["+back"]);
  advance(100);
  assert.deepEqual(log, ["+back", "-back"]);
});

check("a two-finger swipe has no rule: nothing happens", () => {
  const { log, touch } = rig(game);
  touch(1, "down", 50, 50);
  touch(2, "down", 90, 50);
  touch(1, "up", 150, 50);
  touch(2, "up", 190, 50);
  assert.deepEqual(log, []);
});

check("a swipe replaced by the file presses a chord", () => {
  const { log, touch } = rig(game);
  touch(1, "down", 200, 50);
  touch(1, "up", 100, 50);
  assert.deepEqual(log, ["+shift", "+left"]);
});

check("a swipe removed by the file does nothing", () => {
  const { log, touch } = rig(game);
  touch(1, "down", 50, 200);
  touch(1, "up", 50, 100);
  assert.deepEqual(log, []);
});

check("double tap: only one of the two gestures, the single tap waits for the delay", () => {
  const map = KeyMap.parse({
    nmk: 1,
    touch: { rules: [{ gesture: "tap", key: "ok" }, { gesture: "double_tap", key: "back" }] },
  });
  const single = rig(map);
  single.touch(1, "down", 5, 5);
  single.touch(1, "up", 5, 5);
  assert.deepEqual(single.log, []);
  single.advance(301);
  assert.deepEqual(single.log, ["+ok"]);

  const double = rig(map);
  double.touch(1, "down", 5, 5);
  double.touch(1, "up", 5, 5);
  double.advance(100);
  double.touch(2, "down", 5, 5);
  double.touch(2, "up", 5, 5);
  double.advance(1000);
  assert.deepEqual(double.log, ["+back", "-back"]);
});

check("a long press without `while_held` is one-shot", () => {
  const map = KeyMap.parse({ nmk: 1, touch: { rules: [{ gesture: "long_press", key: "home" }] } });
  const { log, advance, touch } = rig(map);
  touch(1, "down", 5, 5);
  advance(501);
  assert.deepEqual(log, ["+home"]);
  advance(81);
  touch(1, "up", 5, 5);
  assert.deepEqual(log, ["+home", "-home"]);
});

check("canceling a gesture in progress releases the long press", () => {
  const { input, log, advance, touch } = rig(game);
  touch(1, "down", 50, 50);
  advance(500);
  input.pointerCancel();
  assert.deepEqual(log, ["+ok", "-ok"]);
});

// --- editing and export ----------------------------------------------------------------------
check("withBinding, withRule and withName return new mappings without touching the old one", () => {
  const base = KeyMap.default();
  const edited = base.withBinding("KeyW", ["up"]).withRule({ gesture: "double_tap", keys: ["ok"] }).withName("edited");
  assert.deepEqual(edited.resolve("KeyW", "w"), ["up"]);
  assert.equal(base.resolve("KeyW", "w"), undefined);
  assert.equal(edited.name, "edited");
  assert.ok(edited.rules.some((r) => r.gesture === "double_tap"));
  assert.ok(!base.rules.some((r) => r.gesture === "double_tap"));
});

check("removing a binding or a rule", () => {
  const edited = KeyMap.default().withBinding("key:e", null).withRule({ gesture: "swipe_up", keys: null });
  assert.equal(edited.resolve("", "e"), undefined);
  assert.ok(!edited.rules.some((r) => r.gesture === "swipe_up"));
});

check("edits reject what a file would reject", () => {
  assert.throws(() => KeyMap.default().withBinding("char:w", ["up"]), NmkError);
  assert.throws(() => KeyMap.default().withBinding("KeyW", ["unknown"]), NmkError);
  assert.throws(() => KeyMap.default().withSettings({ pressMs: 1 }), NmkError);
  assert.throws(() => KeyMap.default().withRule({ gesture: "tap", keys: ["ok"], whileHeld: true }), NmkError);
});

check("toNmk gives a standalone file that reads back identically", () => {
  for (const map of [KeyMap.default(), wasd, KeyMap.default().withBinding("KeyZ", ["ok", "back"])]) {
    const file = JSON.parse(JSON.stringify(map.toNmk()));
    assert.equal(file.extends, "none");
    const again = KeyMap.parse(file);
    assert.deepEqual(JSON.parse(JSON.stringify(again)), JSON.parse(JSON.stringify(map)));
  }
});

check("sourcesOf gives the computer keys and gestures of a calculator key", () => {
  const map = wasd;
  const up = map.sourcesOf("up");
  assert.ok(up.keyboard.includes("KeyW") && up.keyboard.includes("key:ArrowUp"));
  assert.deepEqual(map.sourcesOf("xnt"), { keyboard: [], rules: [] });
  assert.ok(map.sourcesOf("back").rules.some((r) => r.gesture === "tap" && r.fingers === 2));
});

if (failures) {
  console.log(`${failures} failure(s)`);
  process.exit(1);
}
