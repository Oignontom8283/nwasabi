---
title: "The JavaScript library"
description: "Use @nwasabi/js and @nwasabi/wasm to embed the emulator in a web page or a Node.js program."
---

# The JavaScript library

`@nwasabi/js` embeds the emulator (compiled to WebAssembly) in a web page or a JavaScript program: this site's screen and key
player is built with it.

## The classes

| Class | Role |
|---|---|
| `Nwasabi` | loads the WebAssembly module and opens sessions |
| `Player` | a device with its screen, its keyboard and its animation loop |
| `InputMapper`, `KeyMap` | translates the computer's keys (and gestures) into calculator keys |
| `KEYS` | the list of keys |
| `GestureRecognizer` | recognizes touch gestures |

## The player (`Player`)

| Method | Effect |
|---|---|
| `Player.create` | creates a player |
| `load`, `restart`, `changeModel` | loads an app, restarts, changes the model |
| `attach`, `draw`, `framebuffer`, `rgba`, `onFrame` | connects the screen (canvas) and reads frames |
| `start`, `stop`, `stepFrame`, `bump` | controls execution |
| `key` | presses a key |
| `setSpeed`, `setCustomMhz` | speed |
| `setKeyMap` | the computer's keyboard |
| `time` | elapsed time |
| `call` | sends a [session protocol](./session-protocol.md) command |
| `dump`, `restore` | exports or restores the state |
| `runWithoutData` | runs the app without its external data |

`call` gives access to everything the protocol does (memory, registers, breakpoints, files…).
