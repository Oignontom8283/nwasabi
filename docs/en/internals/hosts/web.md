---
title: "The web page"
description: "The web emulator: the Worker that carries the emulation, typed calls between the page and the Worker, pacing, the screen sent frame by frame, GIF, file persistence, emulation by the server and GDB."
---

# The web page

::: tip In short
The emulation runs in a **Worker** so it does not freeze the page. It sends its screen **frame by frame** and its state changes; the page calls its functions as if they were its own (the `comlink` library carries the messages).
:::


`web/` is a **Vue 3** application built by Vite. The emulation takes up almost an entire processor when the app computes without waiting: on the page's thread, it would freeze the whole interface. It therefore runs in a **Worker**
(`emulator.worker.ts`); the page calls its typed functions (`WorkerApi`, in `worker-protocol.ts`) and receives in return the player's state changes (`PageApi`).

```mermaid
flowchart TB
  subgraph page["Page (main thread)"]
    ui["Vue interface<br/>components, App.vue"]
    em["emulator.ts<br/>Worker calls (comlink)<br/>state: reactive state"]
    inp["InputMapper<br/>keyboard, gestures → keys"]
    cv["Page canvas"]
  end
  subgraph wk["Worker (emulator.worker.ts)"]
    pl["Player<br/>(pacing loop)"]
    wasm["nwasabi.wasm<br/>Session + Emulator"]
    oc["OffscreenCanvas 320×240"]
  end
  ui --> em
  inp --> em
  em -- "calls: init, player, request" --> pl
  pl --> wasm
  wasm --> pl
  pl -- "state(patch)" --> em
  pl --> oc
  oc -- "screen(ImageBitmap)" --> cv
```

## The calls

The functions the page calls in the Worker ([`WorkerApi`](code:web/src/worker-protocol.ts#WorkerApi)):

| Function | Role |
|---|---|
| `init(wasmUrl, page)` | loads the module, creates the `Player` and gives the Worker the page's functions |
| `player(method, args)` | `load`, `restart`, `stepFrame`, `runWithoutData`, `changeModel`, `setSpeed`, `setCustomMhz`, `start`, `stop`, `key`, `bump`, `draw`, `dump`, `restore` |
| `request(request, quiet)` | a [session request](../../reference/session-protocol.md); `quiet`: an error is not displayed (periodic reads) |
| `kept(document)` | the calculator's files to put back in each new device |
| `capture()`, `record(action)` | PNG capture, GIF |

The functions the Worker calls in the page ([`PageApi`](code:web/src/worker-protocol.ts#PageApi)):

| Function | Role |
|---|---|
| `state(patch)` | the `PlayerState` fields that changed, plus `mips` (millions of instructions per second, measured over the last half second) and `slow` |
| `screen(bitmap)` | the screen, to draw in the page's canvas (the image is transferred without copying) |

An error thrown in the Worker rejects the promise on the page side, with its message.

## Pacing

The `Player` (see [JavaScript library](./js-library.md)) runs `run` in slices of **100,000** instructions (`SLICE`), for at most `FRAME_MS = 1000/60 ms` of real time, and gives the app **the time that really elapsed** (host clock).
A scheduler (`Scheduler`) replaces `requestAnimationFrame` in the Worker: `now`, `request`, `cancel` on timers that aim for 60 frames per second (`wait = FRAME_MS − elapsed − 0.5`). The kernel uses the **host** clock: when paused, the app does not see time pass.

## The screen, frame by frame

A canvas cannot be shared between two threads: transferring the page's canvas to the Worker (`transferControlToOffscreen`) no longer worked in some versions of Firefox ("Cannot update created context to different thread"). The Worker therefore draws in **its own**
`OffscreenCanvas` (320×240) and, at each frame, sends the page an **`ImageBitmap`** (`createImageBitmap(canvas)`, transferred without copying) which the page draws with `drawImage` then closes (`close()`). Frames that arrive while a send is in progress are **merged into one**
(`showing`, `showAgain`): nothing piles up if the page is slow. The measured overhead is about 0.004 ms (Chromium) to 0.04 ms (Firefox) per frame for creation, and 0.002 to 0.02 ms for drawing. The PNG capture and the GIF recording read the Worker's canvas. Video, on the other hand, is made in the page (`ScreenView.vue`): the displayed canvas is copied three times larger, without smoothing, into a hidden canvas that `MediaRecorder` records from `captureStream`.

## Files and persistence

The calculator's files (`.py`…) are copied from one device to the next (`carryFiles`, `restoreFiles`): when the user restarts, or changes model or layout, the device is **rebuilt** and receives the files of the old one. Breakpoints follow in the same way (`breakpoints`, `restoreBreakpoints`)
and are **reset when the app changes** (`breakpointsApp`). The "Keep your files" option copies the files into the browser (`persist.ts`, IndexedDB) at each change (`filesChanged`).

## Emulation by the server and GDB

Served by `nwasabi --gdb`, the page does not start its Worker: `remoteEmulation.ts` connects to the server through a WebSocket and offers **the same functions** (`WorkerApi`), so the rest of the page does not know where the emulation runs. The screen arrives as raw pixels (RGB565), drawn in an `OffscreenCanvas` from which the displayed image, the screenshot and the GIF come. A hidden tab no longer pauses the emulation: it belongs to the server (see [The server](./server.md#the-emulation-in-the-server)).

The GDB view (`GdbView.vue`, `gdbBridge.ts`) only tells the server whether the page accepts a debugger (`/__nwasabi/gdb/accept`): the debugger connects to the server's device. The page's GDB console (`gdbConsole.ts`) is a small
GDB-style command interpreter on top of session requests.

## Tests

`tests/web/*.mjs` test the pure logic (selection, GIF, snapshots, value search, console, instruction descriptions, locales) under Node.js; the interface itself is checked by hand. The site is built with `just build-emulator`; `just build-docs` embeds it in
the documentation site at `/emulator/`.

## In the code

| Where | What |
|---|---|
| [`emulator.ts`](code:web/src/emulator.ts) | page side: [`useEmulator`](code:web/src/emulator.ts#useEmulator), [`rpc`](code:web/src/emulator.ts#rpc), [`pageApi`](code:web/src/emulator.ts#pageApi), [`attach`](code:web/src/emulator.ts#attach) |
| [`emulator.worker.ts`](code:web/src/emulator.worker.ts) | Worker side: [`api`](code:web/src/emulator.worker.ts#api), [`show`](code:web/src/emulator.worker.ts#show), [`flush`](code:web/src/emulator.worker.ts#flush), [`carryFiles`](code:web/src/emulator.worker.ts#carryFiles) |
| [`worker-protocol.ts`](code:web/src/worker-protocol.ts) | the types for both sides: [`WorkerApi`](code:web/src/worker-protocol.ts#WorkerApi), [`PageApi`](code:web/src/worker-protocol.ts#PageApi) |
| [`components/`](code:web/src/components/) | the Vue components |
| [`persist.ts`](code:web/src/persist.ts), [`idb.ts`](code:web/src/idb.ts) | file persistence |
| [`serverLink.ts`](code:web/src/serverLink.ts) | reloading by the server |
| [`remoteEmulation.ts`](code:web/src/remoteEmulation.ts) | emulation by the server (`--gdb`) |
| [`gdbBridge.ts`](code:web/src/gdbBridge.ts) | accepting a debugger |
| [`locales/`](code:web/src/locales/) | French and English translations |
| [`vite.config.ts`](code:web/vite.config.ts) | the build |

## Why a Worker, and why typed calls

In a browser, anything that runs on the main thread **freezes the interface** if it lasts more than a few milliseconds; an app that computes without waiting takes up an entire processor. The Worker isolates the emulation. The page calls it through **typed functions**: `comlink` sends the messages and returns a promise, so a mistake in a name or a parameter is caught at compile time, and nobody has to maintain a table of pending requests.

The Worker sends its frames **one by one**: see [The screen, frame by frame](#the-screen-frame-by-frame) for the reason.

## To modify

- **One more function**: add it to [`WorkerApi`](code:web/src/worker-protocol.ts#WorkerApi) (or [`PageApi`](code:web/src/worker-protocol.ts#PageApi) for what the Worker calls in the page), write it in [`api`](code:web/src/emulator.worker.ts#api); the compiler reports what is missing.
- **A new shared state field**: [`StatePatch`](code:web/src/worker-protocol.ts#StatePatch) then [`flush`](code:web/src/emulator.worker.ts#flush) (which compares it with `sent`).
- **A text in the interface**: add the key in `fr.json` **and** `en.json`; [`locales.mjs`](code:tests/web/locales.mjs) fails if one is missing or if a key is no longer used.
- **Types and build**: `just typecheck-web`, `just build-emulator`.
