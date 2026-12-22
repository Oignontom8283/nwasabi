---
title: "The nwasabi local server"
description: "Running the nwasabi server: options, automatic app reload, source folder and GDB server."
---

# The `nwasabi` local server

`nwasabi` serves the web emulator from your machine. The emulation itself runs in the browser: the server provides the
page, the files you point it to, and knows when they change on disk.

```sh
nwasabi --nwa game.nwa --nmk game.nmk --open
```

It prints the address to open (`http://127.0.0.1:8080/` by default). From the repository's sources:
`just serve --nwa game.nwa`.

## Options

| Option | Role |
|---|---|
| `--nwa FILE.nwa` | app to load in the page |
| `--data FILE` | the app's external data (ROM, script…); requires `--nwa` |
| `--nmk FILE.nmk` | key mapping ([format](../reference/formats/nmk.md)), checked at startup |
| `--nfs FILE.nfs` | calculator files to load ([format](../reference/formats/nfs.md)) |
| `--src FOLDER` | source folder: the page's Source view reads there the text of the files the debug information points to (see [Source-level debugging](./debug-in-emulator.md#debugging-source-code)) |
| `--flash FILE.nfd` | the app's [auxiliary flash data](../reference/flash-data.md) ([format](../reference/formats/nfd.md)), checked at startup |
| `--nds FILE.nds` | state to resume ([format](../reference/formats/nds.md)); it contains its app |
| `--model n0110\|n0115\|n0120` | emulated model (default `n0110`) |
| `--firmware 24\|26.4.0` | firmware layout (default `24`); see [Models and memory](../reference/models-and-memory.md) |
| `--port N` | listening port (default 8080; 0: a free port) |
| `--host ADDRESS` | listening address (default `127.0.0.1`: this machine only) |
| `--open` | opens the page in the browser |
| `--gdb PORT` | offers a GDB server on the page's emulation ([below](#connecting-gdb)) |
| `--gdb-headless PORT` | GDB server on an emulation without a page |

An invalid file stops the server at startup, with the location of the error.

## Rebuilding without reloading by hand

The server reads its files again on every request and gives their fingerprint. The page compares it once a second: when
the `.nwa` (or another given file) changes on disk, the page offers to reload (**Ctrl + R**). A setting, off by default,
reloads them without asking.

This gives the usual work loop: build, look, without touching the page.

## Connecting GDB

With `--gdb PORT`, the server accepts a debugger (GDB, LLDB, VS Code…) that drives **the page's emulation**, the one you
see:

```sh
nwasabi --nwa game.nwa --gdb 3333
```

It is an option, and nothing is active by default: without `--gdb`, no port is opened for a debugger; with `--gdb`, the
server listens but **refuses debuggers** until you tick "Accept a GDB debugger" in the page's GDB view (this setting is not
kept from one visit to the next). Then:

```
(gdb) target remote 127.0.0.1:3333
```

Details and supported commands: [GDB](./debug-c-cpp-rust.md#gdb).

The server only listens on this machine. Do not expose this port on a network: a connected debugger can read and write
all of the emulation's memory.

## Text specific to your installation

If you build the site yourself, an "i" window (next to "Restart") can carry your text, with environment variables read at
build time (`NWASABI_INFO`, `NWASABI_INFO_FILE`, `NWASABI_INFO_TITLE`): see [The web emulator](./web-emulator.md).
