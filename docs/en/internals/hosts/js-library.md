---
title: "The JavaScript library"
description: "The Player of @nwasabi/js: pacing, scheduler, slices, host clock, keyboard and touch inputs, canvas or raw pixels, and the @nwasabi/wasm module."
---

# The JavaScript library

`packages/js` (`@nwasabi/js`) is a TypeScript library that runs the WebAssembly module in a browser or under Node.js; `packages/wasm` (`@nwasabi/wasm`) embeds the `.wasm` itself. Its use is described in the
[reference](../../reference/js-library.md); here is how `Player` is built.

## Files

| File | Role |
|---|---|
| `nwasabi.ts` | the module wrapper: `alloc`, `request(json)`, `framebuffer()`, `drawTo(imageData)` |
| `player.ts` | `Player`: the pacing loop, the state (`PlayerState`), the inputs |
| `input.ts`, `gestures.ts` | computer keyboard and touch gestures → keys |
| `keymap.ts` | reading [`.nmk`](../../reference/formats/nmk.md) files (same rules as `keymap/` in Rust) |
| `keys.ts` | key names |

## `Player`

`Player.create(wasm, options)` creates the module and a session. Options: `scheduler` (by default `requestAnimationFrame` or a Node timer), `slice` (instructions per slice, 2,000,000 by default), `maxWallMs` (maximum real time spent running without a speed limit, 12 ms by default), `maxElapsedMs` (safeguard against a very late frame, 250 ms by default).

The `tick(now)` loop (one "browser frame"):

```mermaid
flowchart TD
  A(["tick(now)"]) --> B{"Too early?<br/>now − last &lt; 16.7 ms"}
  B -- yes --> S1["reschedule"]
  B -- no --> C["budget = min(real time elapsed, maxElapsedMs)<br/>(the time the app will “see”)"]
  C --> D["room = MHz × budget × 1000<br/>(∞ without a speed limit)"]
  D --> E{"room &lt; 1 ?"}
  E -- yes --> F["advance(budget)"] --> Z
  E -- no --> G["run { instructions: min(slice, room), frames: 1 }"]
  G --> H["give the app the time spent<br/>running: advance(executed / MHz)"]
  H --> I{"stop.kind"}
  I -- sleep --> J["advance(min(requested duration, budget))"] --> K{"Budget left?"}
  K -- yes --> E
  K -- no --> Z
  I -- budget --> L{"Processor time left<br/>and less than maxWallMs elapsed?"}
  L -- yes --> E
  L -- no --> M["capHits++ if limited<br/>advance(remaining budget)"] --> Z
  I -- "frame, wait_event" --> N["advance(remaining budget)"] --> Z
  I -- "exited, fault, breakpoint,<br/>watchpoint, home_pressed…" --> O["running = false"] --> Z
  Z["finishing: timeMs, drawing, onFrame,<br/>stdout every 10 frames"] --> S1
  S1(["next frame"])
```

The figure in words: the **budget** is the time the app is allowed to see pass. It uses it up by running instructions (at the emulated speed), by sleeping or by waiting for a key; what remains is given to it at the end of the frame.

The kernel uses the **host clock**: `advance` receives the time that really elapsed, and nothing during a pause. `PlayerState` exposes, among others, `loaded`, `running`, `model`, `firmware`, `speed`, `customMhz`, `limitMhz`, `appName`, `stop`, `frames`, `instructions`, `error`, `stdout`,
`timeMs`, `keymapName`, `needsData` (the app asks for external data that was not given to it: it is not started), `revision` (increases when derived views must refresh) and `capHits`.

**Keys**: a key pressed then released between two frames would be lost for an app that reads the keyboard only once per frame. The player therefore notes the keys **sampled** (`sampled`) by a slice and **defers** (`deferred`) the release of a key that has already been
released until a slice has seen it.

## Screen

`attach(canvas)` draws into a 2D canvas (`HTMLCanvasElement`, `OffscreenCanvas` or any look-alike object: `CanvasLike`) at each frame (`createImageData` then `putImageData`, the RGB565 → RGBA conversion being done in the module by `drawTo`). Without a canvas, `framebuffer()` gives the raw RGB565 pixels and
`rgba()` an 8-bit RGBA copy.

## Inputs

`InputMapper` translates a `KeyboardEvent` (`code` position or `key` character) into calculator keys according to the `KeyMap`, with the logic of **chords** (one computer key → several calculator keys); `attachPointer` adds recognition of touch **gestures** (`gestures.ts`) bound by the rules of the mapping file. Key repeat is done by the **kernel** ([Keyboard and events](../kernel/keyboard.md)), not by the library.

## In the code

| Where | What |
|---|---|
| [`Player`](code:packages/js/src/player.ts#Player) | the main class: [`create`](code:packages/js/src/player.ts#create), [`tick`](code:packages/js/src/player.ts#tick), [`attach`](code:packages/js/src/player.ts#attach), [`call`](code:packages/js/src/player.ts#call) |
| [`PlayerState`](code:packages/js/src/player.ts#PlayerState), [`Scheduler`](code:packages/js/src/player.ts#Scheduler) | the state and the scheduler |
| [`defaultScheduler`](code:packages/js/src/player.ts#defaultScheduler) | browser or Node.js |
| [`Nwasabi`](code:packages/js/src/nwasabi.ts#Nwasabi) | the module wrapper |
| [`InputMapper`](code:packages/js/src/input.ts#InputMapper) | computer keyboard → keys |
| [`gestures.ts`](code:packages/js/src/gestures.ts), [`keymap.ts`](code:packages/js/src/keymap.ts) | gestures and mapping |
| [`index.ts`](code:packages/js/src/index.ts) | what is exported |
| [`player.mjs`](code:tests/wasm/player.mjs), [`speed.mjs`](code:tests/wasm/speed.mjs) | the pacing tests |

## Why an injectable `Scheduler`

The `Player` must run in a browser (`requestAnimationFrame`), in a Worker (no `requestAnimationFrame`) and under Node.js (tests, scripts). Rather than testing the environment inside the loop, we **pass it** `now`, `request` and `cancel`. The tests give it a fake scheduler: time is advanced by hand, without waiting, and the behavior is reproducible.

## To modify

- **Change the pacing**: [`tick`](code:packages/js/src/player.ts#tick); the invariant to respect is "the app never sees more time than has really passed, and none during a pause".
- **Add a method to the `Player`** that the page calls: also add it to `PlayerMethod` in [`worker-protocol.ts`](code:web/src/worker-protocol.ts#PlayerMethod), otherwise the Worker will not forward it.
- **Publish**: `just build-npm`, `just pack-npm`; the two packages share the same version.
