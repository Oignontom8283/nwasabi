---
title: "The server"
description: "The nwasabi server: site embedded in the binary, /__nwasabi/ routes, files re-read on every request, sources folder, GDB bridge and safeguards."
---

# The server

`src/server/main.rs` (the `nwasabi` binary, `serve` feature) is a small **axum** server. The emulation runs in the browser, not in the binary: the server **serves the page** and links it to the disk and the network.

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
| `/__nwasabi/gdb`, `/gdb/next`, `/gdb/answer`, `/gdb/detach` | GDB bridge ([GDB](../debugging/gdb.md#the-bridge-with-the-page-bridge)) |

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

## Safeguards

- **No request path is ever read.** The only files read are those given at startup, **re-read on every request** so the page can reload them; the sources of `--src` are chosen by **the end of their path** among the list of files in the folder
  (`source_files`): the longest match wins, otherwise the same file name.
- The `.nmk`, `.nfs`, `.nfd`, `.nds` files are **checked at startup**: a format error prevents starting, with the location of the error.
- The GDB port only listens on `--host` (the machine itself by default). `--gdb-headless` validates the `.nwa` before listening.
- The model (`--model`) and the firmware (`--firmware`) are passed to each GDB session without a page.

## Options

See [The server](../../guide/server.md) (guide): `--nwa`, `--data`, `--nmk`, `--nfs`, `--flash`, `--nds`, `--src`, `--model`, `--firmware`, `--host`, `--port`, `--gdb`, `--gdb-headless`.

## In the code

| Where | What |
|---|---|
| [`main.rs`](code:src/server/main.rs) | the whole server |
| [`Options`](code:src/server/main.rs#Options) | the command-line options |
| [`Served`](code:src/server/main.rs#Served) | what the server knows how to serve |
| [`preload`](code:src/server/main.rs#preload), [`version`](code:src/server/main.rs#version), [`stamp`](code:src/server/main.rs#stamp) | loading and the fingerprint |
| [`source`](code:src/server/main.rs#source), [`source_files`](code:src/server/main.rs#source_files) | the sources of `--src` |
| [`gdb_next`](code:src/server/main.rs#gdb_next), [`gdb_answer`](code:src/server/main.rs#gdb_answer) | the GDB bridge |
| [`gdb_session`](code:src/server/main.rs#gdb_session), [`serve_gdb`](code:src/server/main.rs#serve_gdb) | `--gdb-headless` and `--gdb` |
| [`build.rs`](code:build.rs) | building the embedded site |
| [`server.rs`](code:tests/server.rs) | the tests |

## Why re-read the files on every request

The server serves a **file that you recompile**: reading it once at startup would force you to restart it. The fingerprint (`stamp`) makes reloading cheap: the page will only reload what has changed. Since no path from the request is ever read, nothing can be made to leak from anywhere other than the files given at startup.

## To modify

- **Serve one more file**: a field of [`Served`](code:src/server/main.rs#Served), an option, a route, and its fingerprint in [`version`](code:src/server/main.rs#version); validate it **at startup** (a format error must not wait for the first request).
- **A new route**: always under `/__nwasabi/` so it never conflicts with the page.
- **Security**: any route that takes a name (like `source`) must **compare it to a list** of what the server knows, never open it.
