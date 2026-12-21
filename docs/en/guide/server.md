---
title: "The nwasabi local server"
description: "Running the nwasabi server: options, automatic app reload, source folder, GDB server and ELF for editors."
---

# The `nwasabi` local server

`nwasabi` serves the web emulator from your machine. The emulation usually runs in the browser: the server provides the
page, the files you point it to, and knows when they change on disk. With `--gdb`, the server runs the emulation, and the
page displays it ([below](#connecting-gdb)).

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
| `--gdb PORT` | GDB server: the server runs the emulation, the page displays it ([below](#connecting-gdb)) |
| `--gdb-headless PORT` | GDB server on an emulation without a page |
| `--gdb-accept` | accepts a debugger from the start; requires `--gdb` and a local listening address |
| `--auto-reload` | reloads the app as soon as its file changes, whatever the page's setting |
| `--elf-out FILE.elf` | writes the ELF of the current app at each change; requires `--gdb` or `--gdb-headless` |

An invalid file stops the server at startup, with the location of the error.

## Rebuilding without reloading by hand

The server reads its files again on every request and gives their fingerprint. The page compares it once a second: when
the `.nwa` (or another given file) changes on disk, the page offers to reload (**Ctrl + R**). A setting, off by default,
reloads them without asking.

`--auto-reload` forces this automatic reload for the visit, without changing the saved setting. With `--gdb`, it is the
**server** that watches the app (`--nwa`, `--data`, `--flash`) and reloads it, even if the tab is hidden or no page
is open.

This gives the usual work loop: build, look, without touching the page.

## Connecting GDB

With `--gdb PORT`, the server runs the emulation itself and accepts a debugger (GDB, LLDB, VS Code…) that drives it. The
page no longer emulates: it connects to the server, displays the screen it sends and passes it the keys and commands. All its
views (memory, search, history, debugging, files) remain available, and several open pages show the same device.
The emulation keeps its pace when the tab is hidden.

```sh
nwasabi --nwa game.nwa --gdb 3333
```

The server itself loads the app and the given files (`--flash`, `--nds`, `--nfs`): a page that opens restarts nothing.

It is an option, and nothing is active by default: without `--gdb`, no port is opened for a debugger; with `--gdb`, the
server listens but **refuses debuggers** until you tick "Accept a GDB debugger" in the page's GDB view (this setting is not
kept from one visit to the next), or start the server with `--gdb-accept`. That option is only accepted if the server listens on
this machine (`--host` set to `127.0.0.1`, `::1` or `localhost`). Then:

```
(gdb) target remote 127.0.0.1:3333
```

Details and supported commands: [GDB](./debug-c-cpp-rust.md#gdb).

The server only listens on this machine. Do not expose this port on a network: a connected debugger can read and write
all of the emulation's memory.

### The ELF for the debugger

GDB reads the functions, lines and variables from the app linked in ELF format. With `--elf-out game.elf`, the server writes it
itself, for the device it runs: at startup, then at each reload, model change or resumed state. The file is written in one go
(a temporary file, then renamed), and only if its content changes.

`GET /__nwasabi/elf/wait` answers when the device runs the app as it is on disk and its ELF is written (`?timeout=` in
milliseconds, 10,000 by default; code 504 beyond that, 409 without `--gdb` and `--auto-reload`). A build task calls it
before starting the debugger, so that GDB never reads the old ELF.

### When the app is reloaded

Reloading the app, changing model or resuming a state creates a new device: the code is no longer at the same addresses. The current
GDB session then learns that **the program has exited**, at its next command (immediately if it was running it). This is
not an error: its symbols and breakpoints are those of the old code, and the next session starts again with the new ELF.
The server does not need to be restarted.

## Text specific to your installation

If you build the site yourself, an "i" window (next to "Restart") can carry your text, with environment variables read at
build time (`NWASABI_INFO`, `NWASABI_INFO_FILE`, `NWASABI_INFO_TITLE`): see [The web emulator](./web-emulator.md).
