---
title: "The server"
description: "The nwasabi server: site embedded in the binary, /__nwasabi/ routes, files re-read on every request, sources folder, emulation in the server with --gdb and safeguards."
---

# The server

`src/server/` (the `nwasabi` binary, `serve` feature) is a small **axum** server. Usually, the emulation runs in the browser, not in the binary: the server **serves the page** and links it to the disk and the network. With `--gdb`, it runs the emulation itself and the page displays it ([below](#the-emulation-in-the-server)).

## A single binary

`build.rs` builds the web site in three steps in `OUT_DIR` (never in the source tree): (1) make sure the `wasm32-unknown-unknown` target is installed (`rustup target add`), (2) compile the WebAssembly module with a nested `cargo`, (3) build with Node
(`npm ci`, `@nwasabi/js`, then the Vue interface). `rust-embed` (folder `NWASABI_WEB_DIST`) embeds the result in the binary. `NWASABI_NO_WEB=1` skips all of this: the server then has only a page that explains how to build the interface.
`NWASABI_WEB_DIR=folder` also skips these steps, but embeds a site that is **already built** (for example `web/dist` after
`just build-emulator`): the release binaries are compiled this way for five systems, with the same site, without needing Node.js
on each one.

## Routes

| Route | Role |
|---|---|
| `/` and the site files | the page, from the binary |
| `/__nwasabi/health` | liveness check |
| `/__nwasabi/preload` | the `--nwa` app (which the page loads at startup) |
| `/__nwasabi/version` | **fingerprints** of the given files (`nwa`, `data`, `nmk`, `nfs`, `flash`, `nds`): the page polls them to **reload** when a file changes |
| `/__nwasabi/nmk`, `nfs`, `flash`, `nds` | the `--nmk`, `--nfs`, `--flash`, `--nds` files, as they are (404 without them) |
| `/__nwasabi/source?name=…` | text of a source file from `--src` |
| `/__nwasabi/emulation` | where the emulation runs (`server`) and whether `--auto-reload` is given (`autoReload`) |
| `/__nwasabi/remote` | with `--gdb`: the WebSocket through which the page displays the server's device |
| `/__nwasabi/gdb`, `/gdb/accept` | the GDB server's state; the page accepts a debugger or not ([GDB](../debugging/gdb.md#the-device-the-server-runs)) |
| `/__nwasabi/elf/wait` | answers when the device runs the app from disk and its ELF is written (`--elf-out`) |

## Automatic reloading

The server pushes nothing: it is the **page** that asks whether the files have changed.

```mermaid
sequenceDiagram
  participant D as Developer
  participant S as nwasabi server
  participant P as Web page
  D->>D: recompiles game.nwa
  loop once per second
    P->>S: GET /__nwasabi/version
    S-->>P: fingerprints { nwa, data, nmk, nfs, flash, nds }
  end
  Note over P: the fingerprint of "nwa" has changed
  P->>S: GET /__nwasabi/preload
  S-->>P: the new .nwa (re-read from disk)
  P->>P: loads the app
```

## The emulation in the server

With `--gdb`, the server runs the device itself (`player.rs`): it is a faithful copy of the loop of the page's player (`packages/js/src/player.ts`) and of its Worker, field names included. A thread paces it at 60 frames per second; the page does not start its Worker (`/__nwasabi/emulation` tells it so) and connects to `/__nwasabi/remote` (`remote.rs`, `web/src/remoteEmulation.ts`) with **the same messages** as to its Worker:

```mermaid
sequenceDiagram
  participant P as Web page
  participant S as Server (player)
  P->>S: { id, op: "player", method: "key", args: ["ok", true] }
  S->>S: runs on the device
  S-->>P: { id, result, state } (the reply, with the changed state)
  loop at each frame
    S-->>P: the screen (binary, 320 × 240 in RGB565) if it changed
    S-->>P: { state }: the fields that changed
  end
```

- bytes (app, data) go through base64 (`{"$bytes": …}`);
- the counters that change at each frame (frames, instructions, time) are sent at most ten times per second, as the Worker does;
- several pages can be open: they show **the same device**; a page too slow to keep up receives the whole state again;
- the server itself loads `--nwa` (with `--data` and `--flash`), then `--nds` and `--nfs`, in the page's order: a page that opens reloads nothing;
- with `--auto-reload`, a thread watches the fingerprint of the app (`--nwa`, `--data`, `--flash`) and reloads the device when it changes; with `--elf-out`, the device's ELF is written at each **generation** (a new device), in one go (temporary file, then rename) and only if it changes;
- the screenshot and the GIF are made in the page, from the frames received.

## Safeguards

- **No request path is ever read.** The only files read are those given at startup, **re-read on every request** so the page can reload them; the sources of `--src` are chosen by **the end of their path** among the list of files in the folder
  (`source_files`): the longest match wins, otherwise the same file name.
- The `.nmk`, `.nfs`, `.nfd`, `.nds` files are **checked at startup**: a format error prevents starting, with the location of the error.
- The GDB port only listens on `--host` (the machine itself by default). `--gdb-accept` is refused if `--host` is not an address of the machine itself. `--gdb-headless` validates the `.nwa` before listening.
- The model (`--model`) and the firmware (`--firmware`) are passed to each GDB session without a page.

## Options

See [The server](../../guide/server.md) (guide): `--nwa`, `--data`, `--nmk`, `--nfs`, `--flash`, `--nds`, `--src`, `--model`, `--firmware`, `--host`, `--port`, `--gdb`, `--gdb-headless`, `--gdb-accept`, `--auto-reload`, `--elf-out`.

## In the code

| Where | What |
|---|---|
| [`main.rs`](code:src/server/main.rs) | the options, the routes, the files |
| [`player.rs`](code:src/server/player.rs) | with `--gdb`: the player, the page's loop run by the server ([`Player`](code:src/server/player.rs#Player)) |
| [`remote.rs`](code:src/server/remote.rs) | the pages' WebSocket ([`Remote`](code:src/server/remote.rs#Remote)), the GDB server on the device ([`serve_gdb`](code:src/server/remote.rs#serve_gdb)), [`write_atomic`](code:src/server/remote.rs#write_atomic) |
| [`load_remote`](code:src/server/main.rs#load_remote), [`watch_app`](code:src/server/main.rs#watch_app), [`elf_wait`](code:src/server/main.rs#elf_wait) | loading at startup, `--auto-reload`, waiting for the ELF |
| [`Options`](code:src/server/main.rs#Options) | the command-line options |
| [`Served`](code:src/server/main.rs#Served) | what the server knows how to serve |
| [`preload`](code:src/server/main.rs#preload), [`version`](code:src/server/main.rs#version), [`stamp`](code:src/server/main.rs#stamp) | loading and the fingerprint |
| [`source`](code:src/server/main.rs#source), [`source_files`](code:src/server/main.rs#source_files) | the sources of `--src` |
| [`gdb_status`](code:src/server/main.rs#gdb_status), [`gdb_accept`](code:src/server/main.rs#gdb_accept) | the GDB server's state, acceptance by the page |
| [`gdb_session`](code:src/server/main.rs#gdb_session), [`serve_gdb`](code:src/server/main.rs#serve_gdb) | `--gdb-headless` |
| [`build.rs`](code:build.rs) | building the embedded site |
| [`server.rs`](code:tests/server.rs) | the tests |

## Why re-read the files on every request

The server serves a **file that you recompile**: reading it once at startup would force you to restart it. The fingerprint (`stamp`) makes reloading cheap: the page will only reload what has changed. Since no path from the request is ever read, nothing can be made to leak from anywhere other than the files given at startup.

## To modify

- **Serve one more file**: a field of [`Served`](code:src/server/main.rs#Served), an option, a route, and its fingerprint in [`version`](code:src/server/main.rs#version); validate it **at startup** (a format error must not wait for the first request).
- **A new route**: always under `/__nwasabi/` so it never conflicts with the page.
- **Security**: any route that takes a name (like `source`) must **compare it to a list** of what the server knows, never open it.
