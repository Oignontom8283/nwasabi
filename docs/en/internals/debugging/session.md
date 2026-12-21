---
title: "The session"
description: "Nwasabi's JSON protocol seen from the inside: life of a request, splitting run into slices, command classification, source-level debugging, line stepping and budgets."
---

# The session

::: tip In short
The session is the **single entry point**: you send it `{"cmd": "…"}`, it answers `{"ok": …}`. The web page, the command line, the JavaScript library and GDB only carry these messages.
:::


`Session` (`src/session/`) is **the** entry point: an emulated device (`Emulator`), an optional history and the settings of the conversation. A request is a JSON object `{"cmd": "…", …}` with an optional `"id"` sent back as is; the reply is
`{"ok": true, …}` or `{"ok": false, "error": "…"}`. This is the same contract for `nwasabi-cli session`, the server, the web page, `@nwasabi/js` and the GDB server, which only have to carry these objects. The commands themselves are described in the
[protocol reference](../../reference/session-protocol.md); this page says how the session handles them.

The session touches **neither the disk nor the clock**: files go in and out in base64 (in hexadecimal for memory), time is given by `advance`. JSON objects are written with their keys **sorted** (`json.rs`, on top of `serde_json`): the
output is deterministic, results can be compared as they are.

## Life of a request

```mermaid
flowchart TD
  A(["handle(JSON request)"]) --> B["dispatch: 'cmd' → method"]
  B --> C{"Success<br/>and history started?"}
  C -- no --> R
  C -- yes --> D{"effect_of(cmd)"}
  D -- "Input<br/>(key press/release, advance)" --> E["history_record:<br/>note the input for replay"]
  D -- "Input as tap,<br/>or Reset" --> F["history_reset:<br/>the history restarts from zero"]
  D -- "None or Forward" --> R
  E --> R
  F --> R
  R["build the reply<br/>{ ok: true, … } or { ok: false, error }<br/>+ the request id"] --> Z([JSON reply])
```

`Reply = Result<Value, String>`: errors are **plain messages**, in French, with the reason ("aucun appareil : utiliser « new » ou « load »" (no device: use "new" or "load"), "mode inconnu : … (into, over, out)" (unknown mode: … (into, over, out))). The `help` command lists all commands; the
source-level debugging commands are in `source.rs::COMMANDS`.

## `run`

`run` never hands the whole budget to the emulator at once: it cuts it into slices, so as to take history restore points and react to stops.

```mermaid
flowchart TD
  A(["run (budget, frames)"]) --> B["history_fork:<br/>cut any recorded future"]
  B --> C{"Budget used up?"}
  C -- yes --> OUT
  C -- no --> D["slice = min(1,000,000,<br/>history interval, remaining budget)"]
  D --> E["emu.run(slice)"]
  E --> F["history_tick:<br/>restore point if its time has come"]
  F --> G{"RunStop"}
  G -- Frame --> H{"Enough frames?"}
  H -- yes --> OUT
  H -- no --> C
  G -- "Sleep (host clock)" --> OUT
  G -- "Sleep (virtual clock), Budget" --> C
  G -- "other stop" --> OUT
  OUT(["reply: stop, frames, instructions, time_ms"])
```

- default budget **10,000,000** instructions (`DEFAULT_INSTRUCTIONS`), `instructions` changes it; `frames` stops after that many frames;
- slices of **1,000,000** (`CHUNK`), **shorter if a history is running**, so as not to miss the time of a restore point;
- with the **host clock**, a wait only ends if the host makes time pass: no point insisting, control is handed back to it;
- the reply carries `stop` (description of the stop, with the address of the faulting instruction for a fault), `frames`, `instructions` and `time_ms`.

`key` with `action: "tap"` runs **2,000,000 instructions** (`instructions` changes it) between the press and the release: it is a press with a duration that lets the application react; `press` and `release` are isolated events, recorded for replay.

## Source-level debugging: `source.rs`

These commands rely on `DebugInfo` (`Session::debug_of` returns the emulator and the shared `DebugInfo`, an `Arc`):

| Command | Role |
|---|---|
| `debug_info` | functions, files, presence of information; |
| `line_at`, `source_lines` | address → line; text of the files (given by the host or read by the server: see below) |
| `break_line`, `unbreak_line`, `break_function` | breakpoints by line (`file:line`, a line with no code slides to the next one that has some) and by function (**after the prologue**: `DebugInfo::after_prologue`) |
| `frames` | the stack: function, file, line, return address, parameters |
| `locals`, `globals` | variables visible in the chosen frame, expandable values |
| `eval`, `assign`, `ptype` | expressions ([Expressions](./expressions.md)), modification, description of a type |
| `step_source` | `mode` `into`, `over` or `out` |
| `export_elf` | the linked ELF, for GDB |

### Line stepping: `step_source`

A "line" step does not exist in the processor: the session builds it from **instruction steps** and **temporary breakpoints**, within a limit of 20,000,000 instructions (`STEP_BUDGET`).

```mermaid
flowchart TD
  A(["step_source(mode)"]) --> M{"mode"}
  M -- out --> O1["return address = pc of the caller frame"]
  O1 --> O2["run until that address<br/>with sp ≥ CFA of the frame being left<br/>(handles recursion)"] --> Z
  M -- "into / over" --> L["run ONE instruction"]
  L --> Q{"Was it a call<br/>(bl, blx)?"}
  Q -- no --> N
  Q -- yes --> R{"mode"}
  R -- over --> R1["run the whole call<br/>(until lr, sp ≥ sp before)"] --> N
  R -- into --> R2{"Does the function have lines?"}
  R2 -- no --> R1
  R2 -- yes --> R3["go past the prologue<br/>(temporary breakpoint)"] --> Z
  N{"Start of a source statement<br/>(is_stmt) AND (different line<br/>OR different function<br/>OR different frame)?"}
  N -- yes --> Z
  N -- no --> W{"Budget used up?"}
  W -- no --> L
  W -- yes --> Z
  Z(["stop: line / stopped / waiting / budget"])
```

The "different frame" condition (a changing CFA) is what tells a **return into the caller** from a **loop on the same line**. An event wait stops with `outcome = "waiting"`; a `Sleep` makes virtual time pass.

### The source text

The `.nwa` only contains the **file names** and the line numbers. `source_lines` asks the host for the text: the page keeps the files given by the user (chosen or dropped, matched **by the end of their name**); with the server, `--src folder` makes the server read
the files at each load (`/__nwasabi/source`), and it only serves files from that folder chosen by **the end of their DWARF path** — **never a path that the request would give**.

## Other blocks of the session

- **Device**: `new`, `load` (with `nwa`, `data`, `nfd`, `model`, `firmware`, `clock`, `speed`, `mhz`), `launch`, `dump`/`restore` ([`.nds`](../../reference/formats/nds.md)), `speed`, `device_name`, `fcc_id`, `serial_number`, `settings_get`/`settings_set`, `exam_mode`… (through `Settings`);
- **Memory**: `memory_read` (at most 1 MiB: `MAX_TRANSFER`), `memory_write`, `changes`, `regions`, `usage`, `watch`/`unwatch`/`watch_list`/`watch_hits`;
- **Execution and observation**: `run`, `step`, `break`/`unbreak`/`breaks`, `cpu`, `cpu_set`, `disasm`, `profile`, `backtrace`, `symbol`, `symbols`, `svc_stats`, `svc_log`, `stdout`, `screen`, `time`, `advance`;
- **Files**: `fs_*` ([Files](../kernel/files.md)), `flash_load`, `flash_export`.

## In the code

| File | Role | Where to look |
|---|---|---|
| [`session/mod.rs`](code:src/session/mod.rs) | the session and its entry | [`Session`](code:src/session/mod.rs#Session), [`handle`](code:src/session/mod.rs#handle) |
| [`session/dispatch.rs`](code:src/session/dispatch.rs) | the routing: the text of `cmd` designates the function that handles the command | [`dispatch`](code:src/session/dispatch.rs#dispatch) |
| [`session/appareil.rs`](code:src/session/appareil.rs) | creation, loading, launching, saved state, flash data | [`load`](code:src/session/appareil.rs#load), [`dump`](code:src/session/appareil.rs#dump), [`restore`](code:src/session/appareil.rs#restore) |
| [`session/execution.rs`](code:src/session/execution.rs) | execution, time, keys, step by step, breakpoints | [`run`](code:src/session/execution.rs#run), [`step`](code:src/session/execution.rs#step), [`advance`](code:src/session/execution.rs#advance) |
| [`session/observation.rs`](code:src/session/observation.rs) | processor, memory, watchpoints, system calls, symbols, disassembly | [`cpu`](code:src/session/observation.rs#cpu), [`memory_read`](code:src/session/observation.rs#memory_read), [`disasm`](code:src/session/observation.rs#disasm) |
| [`session/fichiers.rs`](code:src/session/fichiers.rs), [`session/reglages.rs`](code:src/session/reglages.rs) | calculator files; device settings | [`fs`](code:src/session/fichiers.rs#fs), [`settings`](code:src/session/reglages.rs#settings) |
| [`session/aide.rs`](code:src/session/aide.rs) | the list of commands for `help` | [`COMMANDS`](code:src/session/aide.rs#COMMANDS) |
| [`session/source.rs`](code:src/session/source.rs) | source-level debugging | [`COMMANDS`](code:src/session/source.rs#COMMANDS), [`step_source`](code:src/session/source.rs#step_source), [`debug_of`](code:src/session/source.rs#debug_of), [`frames_of`](code:src/session/source.rs#frames_of), [`STEP_BUDGET`](code:src/session/source.rs#STEP_BUDGET) |
| [`session/history.rs`](code:src/session/history.rs) | the history | see [History](./history.md) |
| [`session/debug.rs`](code:src/session/debug.rs) | stops, symbols, estimated stack, profile | [`stop_json`](code:src/session/debug.rs#stop_json), [`backtrace`](code:src/session/debug.rs#backtrace) |
| [`session/views.rs`](code:src/session/views.rs) | JSON rendering of the views | [`structures`](code:src/session/views.rs#structures), [`regions`](code:src/session/views.rs#regions), [`stop`](code:src/session/views.rs#stop) |
| [`json.rs`](code:src/json.rs) | JSON construction | [`ValueExt`](code:src/json.rs#ValueExt) |
| [`wasm.rs`](code:src/wasm.rs), [`cli/commands.rs`](code:src/cli/commands.rs) | the transports | |

## Why a single JSON protocol

Each host could have talked to `Emulator` directly. We chose a **single text protocol** because: (1) it **travels** everywhere (Worker message, line on standard input, HTTP body) without depending on Rust types; (2) it can be **replayed** (`.nrp` is just a list of requests); (3) it forces each command to be described **once**, for everyone. The price (serialization) is negligible: the screen, which is large, goes separately, through a shared pointer.

## To modify

**Add a session command**:

1. A function in the file of its domain (see the table above) that reads its fields with the helpers of [`json.rs`](code:src/json.rs) and returns a `Reply`, and a line in [`dispatch`](code:src/session/dispatch.rs#dispatch) (or in [`COMMANDS`](code:src/session/source.rs#COMMANDS) if it concerns source code).
2. Add it to the [`COMMANDS`](code:src/session/aide.rs#COMMANDS) list of the `help` command.
3. **Classify it** in [`effect_of`](code:src/session/history.rs#effect_of): read (`None`), replayable input (`Input`), advancement (`Forward`) or modification (the default, `Reset`).
4. Document it in the [protocol](../../reference/session-protocol.md).
5. Test it in [`session.rs`](code:tests/session.rs) and, if the page uses it, in [`tests/wasm/`](code:tests/wasm/) (native/WebAssembly parity).

**Errors** are messages in French that say what to do ("utiliser `new` ou `load`", that is, use `new` or `load`): no numeric codes.
