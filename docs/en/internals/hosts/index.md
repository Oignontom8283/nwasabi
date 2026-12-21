---
title: "Hosts"
description: "The four ways to run Nwasabi's core: browser (WebAssembly in a Worker), server, command line and JavaScript library, with their responsibilities."
---

# Hosts

::: tip In short
The core does not know what "now" is, nor "a file". A **host** brings it all of that: the web page, the server, the command line or the JavaScript library.
:::


The core is pure: it does not sleep, does not read a clock, does not open a file. A **host** brings it what it lacks: real time, keys, disk, network, display. Four hosts exist; the first three share the same
[session](../debugging/session.md) protocol.

| Host | File | Runs the core… | Responsibilities |
|---|---|---|---|
| **Web page** | `web/` (Vue 3), `emulator.worker.ts` | in WebAssembly, in a **Worker** | clock (`requestAnimationFrame` or timer), keys and gestures, screen, files, local persistence, interface |
| **Server** | `src/server/` (`nwasabi`) | runs nothing, except with `--gdb` (the page's emulation) and `--gdb-headless` | serves the page (embedded in the binary), relays `--nwa`, `--nmk`, `--nfs`, `--flash`, `--nds`, `--src`, GDB server |
| **Command line** | `src/cli/` (`nwasabi-cli`) | natively | deterministic runs, linking, disassembly, `.nrp` replay, JSON session on standard input |
| **JS library** | `packages/js` (`@nwasabi/js`), `packages/wasm` (`@nwasabi/wasm`) | in WebAssembly (browser or Node.js) | `Player`: pacing, keys, gestures, screen in a canvas or as raw pixels |

## Pages

- [WebAssembly](./wasm.md): the `extern "C"` interface, shared memory, building the module
- [The web page](./web.md): the Worker, the message protocol, the screen frame by frame
- [The server](./server.md): routes, files given at startup, emulation in the server, GDB
- [The JavaScript library](./js-library.md): `Player`, pacing, inputs

## In the code

| Host | Where |
|---|---|
| WebAssembly (module interface) | [`src/wasm.rs`](code:src/wasm.rs) |
| Web page | [`web/src/`](code:web/src/): [`emulator.ts`](code:web/src/emulator.ts), [`emulator.worker.ts`](code:web/src/emulator.worker.ts), [`worker-protocol.ts`](code:web/src/worker-protocol.ts) |
| JavaScript library | [`packages/js/src/`](code:packages/js/src/), module: [`packages/wasm/`](code:packages/wasm/) |
| Server | [`src/server/main.rs`](code:src/server/main.rs) |
| Command line | [`src/cli/`](code:src/cli/): [`main.rs`](code:src/cli/main.rs), [`commands.rs`](code:src/cli/commands.rs), [`options.rs`](code:src/cli/options.rs) |
| Build | [`build.rs`](code:build.rs), [`justfile`](code:justfile) |

## Why four hosts on the same core

The core is designed to depend on nothing: a host is just a small program that does **three things**: create a `Session`, send it requests, let time pass for it. Everything that is "produced" (screen, GDB, history, formats) is in the core, so it is **free** for a new host.

## To modify

- **A new host** (a desktop app, a plugin): call the session the way [`wasm.rs`](code:src/wasm.rs) or [`cli/commands.rs`](code:src/cli/commands.rs) do; do not duplicate core logic.
- **A command-line or server option**: add it to [`options.rs`](code:src/cli/options.rs) or to the server's options structure, document it in the guide ([command line](../../guide/cli.md), [server](../../guide/server.md)), and test it in [`cli.rs`](code:tests/cli.rs) or [`server.rs`](code:tests/server.rs).
