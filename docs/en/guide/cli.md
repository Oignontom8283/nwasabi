---
title: "The nwasabi-cli command line"
description: "Run, link, disassemble and replay NumWorks apps without a browser with nwasabi-cli, for scripts and tests."
---

# The `nwasabi-cli` command line

`nwasabi-cli` runs the emulator **without a browser**: the core is compiled into the binary, and results are deterministic
(the same run always gives the same bytes with `--json`). It is meant for scripts, automated tests and continuous
integration.

```sh
just build-cli
just cli run game.nwa --frames 120 --screenshot screen.png
```

**Exit codes**: 0 success, 1 error, 2 wrong usage, 3 the app stopped on a fault.

The device options (`--model`, `--firmware`, `--data`, `--mhz`) apply to `run`, `inspect` and `link`.

## `run`: running an app

```sh
nwasabi-cli run game.nwa --frames 300 --press right --screenshot final.png --json
```

Runs the app and summarizes the stop, the screen and the standard output.

| Option | Role |
|---|---|
| `--instructions N` | maximum number of instructions (default 10 million) |
| `--frames N` | stop after N frames |
| `--press KEY` | key held down before starting (repeatable); `nwasabi-cli keys` lists them |
| `--nmk FILE` | mapping used to translate the `--press` keys (then accepts `KeyW`, `key:e`…) |
| `--nds`, `--nfs` | resumes a state, loads calculator files |
| `--flash FILE.nfd` | places [auxiliary flash data](../reference/flash-data.md) ([format](../reference/formats/nfd.md)) |
| `--save-nds`, `--save-nfs` | saves the state or the files after the run |
| `--record FILE.nrp` | records the run (keys, stop, screen) to replay it with `replay` ([format](../reference/formats/nrp.md)) |
| `--screenshot FILE.png` | saves the final screen |
| `--json` | JSON output |
| `--mhz N` | processor frequency, which sets virtual time |

## The other commands

| Command | Role |
|---|---|
| `inspect [APP]` | prints as JSON the OS structures read from memory (headers, apps, storage) |
| `link APP` | result of linking; `--map` adds the sections and symbols; `--elf FILE.elf` writes the linked app as ELF, for [GDB](./debug-c-cpp-rust.md#gdb) |
| `flash pack`, `flash list` | gathers files at their address into an `.nfd` (`pack -o aux.nfd [--active-slot a] 0x90400000=program.tar …`), lists its segments ([auxiliary data](../reference/flash-data.md)) |
| `check FILE…` | checks Nwasabi files (`.nwa`, `.nmk`, `.nfs`, `.nfd`, `.nds`, `.nrp`, recognized by extension) and summarizes their contents; exit code 1 if one is unreadable |
| `replay RECORDING.nrp APP` | replays a recording and checks the stops, the instruction count and the screen; exit code 4 if they differ |
| `fs --image FILE …` | works on a file system image: `list`, `stats`, `read`, `write`, `remove`, `rename`, `export`, `import` |
| `survey FOLDER…` | runs each app of a folder without pressing keys and summarizes what happened |
| `session` | one JSON request per line on input, one response per line on output (see below) |
| `keys` | lists the key names |

## `session`: driving the emulator from another program

```sh
nwasabi-cli session
{"cmd":"load","nwa":"<base64 of the .nwa>"}
{"cmd":"run","frames":60}
{"cmd":"screen"}
```

`session --record FILE.nrp` also records the requests that change the state, to replay them (`replay`).

Each input line is a command, each output line its response (`{"ok":true,…}` or `{"ok":false,"error":"…"}`). It is the same
language as the WebAssembly module's and the GDB server's. All the commands: [The session protocol](../reference/session-protocol.md).
