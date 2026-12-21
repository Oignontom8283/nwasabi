# @nwasabi/js

Drives the WebAssembly module of [nwasabi](https://github.com/Oignontom8283/nwasabi), an emulator
for NumWorks external apps (`.nwa`): talk to the module, read its screen, send keys and
run the application frame by frame in a browser.

This package **does not ship** the `.wasm` module: it must be provided. The package
[`@nwasabi/wasm`](https://www.npmjs.com/package/@nwasabi/wasm) contains the one of the same version, but
you can also give your own.

It works in a browser as well as in Node.js: nothing in it assumes a canvas or
`requestAnimationFrame`. The screen comes out as raw pixels (RGB565 or RGBA), and the pace can come from
any `Scheduler` (by default `requestAnimationFrame`, otherwise 60 Hz timers).

Browser (drawing into a canvas):

```ts
import { Player } from "@nwasabi/js";
import { wasmUrl } from "@nwasabi/wasm";

const player = await Player.create(await fetch(wasmUrl));
player.attach(document.querySelector("canvas")!);
player.load(new Uint8Array(await file.arrayBuffer()), file.name);
```

Node.js (raw pixels, no canvas):

```ts
import { readFileSync } from "node:fs";
import { Player } from "@nwasabi/js";

const player = await Player.create(readFileSync("nwasabi.wasm"), {
  onFrame: (frame) => handle(frame.rgba()), // 320×240×4 bytes, or frame.rgb565
});
player.load(readFileSync("app.nwa"), "app.nwa");
```

## Processor speed

By default, the application runs at the frequency of the emulated model (192 MHz on N0110 and N0115, 540 MHz
on N0120). Three modes, which can be changed at any time without restarting the application:

```ts
player.setSpeed("custom"); // "model" (default), "custom" or "max"
player.setCustomMhz(96);   // the "custom" mode frequency, in MHz (192 initially, that of the N0110)
```

- `"model"`: the model's frequency;
- `"custom"`: the frequency given by `setCustomMhz`; it is **ignored** in the other modes;
- `"max"`: no limit, the application runs as fast as possible (it is still paced by the screen's 60 frames
  per second).

The mode and the frequency can also be given at creation (`Player.create(wasm, { speed: "custom",
customMhz: 96 })`). `player.state.limitMhz` gives the frequency currently applied (`null` with no limit).
What the application really runs per second cannot exceed what the computer can do:
a very high frequency is only reached if the machine is powerful enough.

Documentation: <https://nwasabi.org>. Source code and issue tracker: <https://github.com/Oignontom8283/nwasabi>.

## Keys: keyboard and touch gestures (`.nmk`)

A key mapping describes how the computer keyboard and touch gestures become calculator
keys (`.nmk` format, JSON: see `docs/en/reference/formats/nmk.md` in the repository). With no setup, the default key mapping
applies: arrows, digits, Enter = OK... and a swipe left, right, up or down
presses the matching arrow.

```ts
import { KeyMap, Player } from "@nwasabi/js";

const player = await Player.create(fetch(wasmUrl));
player.input.attachKeyboard(window);            // computer keyboard
player.input.attachPointer(canvas);             // gestures on the screen (CSS: touch-action: none)

// A game key mapping, read from an .nmk file (throws NmkError, with the error's path, if it is invalid).
player.setKeyMap(KeyMap.parse(await (await fetch("game.nmk")).text()));
```

`player.input` is an `InputMapper`: `hostKey(event, down)` (keyboard) and `pointerDown/Move/Up/Cancel` (gestures)
let you attach the events yourself; `KeyMap.default()` gives the default key mapping, and
`player.state.keymapName` the name of the mapping in effect. When several inputs target the same
calculator key, it stays pressed as long as one of them is held.

## License

MIT or Apache-2.0, at your option (see [LICENSE/MIT](./LICENSE/MIT) et [LICENSE/APACHE](./LICENSE/APACHE)).
