---
title: "GDB server"
description: "The GDB Remote Serial Protocol as Nwasabi speaks it: supported packets, register description, stops, going backward, the device the server runs and the end of a session on reload."
---

# The GDB server

::: tip In short
GDB speaks a very simple text protocol (`$…#checksum` packets). Nwasabi **translates** each packet into a session command. With `--gdb`, the server runs the emulation itself: GDB drives it directly, and the page displays it.
:::


The [`src/gdb/`](code:src/gdb/) folder lets GDB (or an editor that drives it) connect over TCP "as to an ST-Link probe" and drive an emulated device. The protocol is GDB's **Remote Serial Protocol**: `$data#checksum` packets, where the checksum is the sum of the bytes modulo 256.
Everything goes through the JSON commands of the [session](./session.md) (`run`, `step`, `break`, `watch`, `cpu`, `memory_read`…): **GDB sees exactly what the page sees**, with no second execution path.

## The `Debuggee` trait

`serve_connection` serves a debugger **on a `Debuggee`**: anything that answers JSON commands, one line per command. Two implementations:

| `Debuggee` | When | Behavior |
|---|---|---|
| a `Session` of the same process | `--gdb-headless PORT` (with `--nwa`) | reads the `.nwa` as it is on disk at **each connection** and starts from zero |
| the server's device (`Debugged`) | `--gdb PORT` | the emulation runs **in the server**, the one the pages show; the server's loop stops while the debugger drives it |

## Supported packets

| Packet | Role |
|---|---|
| `?` | the last stop (`T05…`, signal 5) |
| `g`, `G`, `p`, `P` | registers: 17 registers of 32 bits, in the order `r0`–`r12`, `sp`, `lr`, `pc`, `xpsr` (`REGISTER_COUNT`) |
| `m`, `M` | read and write memory; an error (`E…`) if an address falls outside memory |
| `Z0`/`z0`, `Z1`/`z1` | software and hardware breakpoints (the session treats them the same: `break` / `unbreak`) |
| `Z2`/`Z3`/`Z4` and `z…` | watchpoints on **write**, **read** and **access** (`watch` with `stop: true`); the table `(kind, address, length) → identifier` allows removing them |
| `c`, `s`, `vCont;c`, `vCont;s`, `vCont?` | continue, one instruction step (the reply to a step is `S05`) |
| `bs`, `bc` | **backward** one instruction, or up to the previous breakpoint or watchpoint (`step_back`, `reverse_continue`) |
| `H`, `T` | a single thread |
| `D`, `k` | detach; `k` closes the connection |
| `qSupported` | the features announced by `gdbstub`: packet size, `vCont`, no-ack mode, `ReverseStep+`, `ReverseContinue+`… |
| `qXfer:features:read:target.xml` | the register description: the `arm` architecture, the `org.gnu.gdb.arm.m-profile` feature, 17 registers (`sp` of type `data_ptr`, `pc` of type `code_ptr`) |
| `qAttached`, `qC`, `qfThreadInfo`, `qsThreadInfo` | one thread, `1` |
| `qRcmd` (`monitor …`) | `monitor reset`: the app starts again from its entry point, paused (session command `gdb_reset`, known by the server's device); `monitor help` |
| `QStartNoAckMode` | no more acknowledgements (`+`) after the negotiation |
| byte `0x03` | **interrupt** (Ctrl+C) |

A packet that `gdbstub` or the target do not handle gets an **empty reply**, the protocol's convention for "not supported": GDB adapts. The `FPSCR` register and the floating-point registers are not described: a debugger only sees the integer registers.

## Stops

[`stop_reason`](code:src/gdb/target.rs#stop_reason) translates the session's stop (`stop.kind`) into a GDB stop reason; `gdbstub` turns it into the reply:

| `stop.kind` | GDB stop reason |
|---|---|
| `exited` | exit with the code |
| `breakpoint` | software breakpoint (`swbreak`) |
| `watchpoint` | write watchpoint (`watch`) or read watchpoint (`rwatch`) |
| `fault` | `SIGSEGV` for an invalid memory access, `SIGILL` for a forbidden instruction, `SIGTRAP` for `bkpt` |
| `home_pressed`, `reset` | `SIGTERM` |
| other (a step finished) | step done (`S05`) |

## Resuming: waiting for a stop

```mermaid
flowchart TD
  A(["packet 'c' (continue)"]) --> B{"Did GDB send<br/>Ctrl+C (0x03)?"}
  B -- yes --> T02(["stop by SIGINT"])
  B -- no --> C["run { instructions: 200000 }"]
  C --> D{"stop.kind"}
  D -- "budget, frame, sleep" --> B
  D -- wait_event --> E["advance 16 ms<br/>sleep 4 ms"] --> B
  D -- "other (breakpoint, watchpoint,<br/>fault, exited…)" --> F(["stop_reason: swbreak, watch, signal, exit"])
```

The wait ([`EventLoop`](code:src/gdb/target.rs#EventLoop)) loops on `run` in slices of **200,000 instructions** (`SLICE`): between two slices, it checks whether the debugger asked for an interrupt. `wait_event` (the application waits for a key) makes **16 ms** of virtual time pass and sleeps 4 ms, so as not to hog the whole processor.

## Going backward

`bs` and `bc` use the [history](./history.md), **started at connection**. At the start of the history, the reply carries `replaylog:begin`, which GDB understands as "we cannot go back any further". Backward steps with the earlier inputs are replayed
as the history recorded them.

## The device the server runs

With `--gdb`, the server runs the emulation (`src/server/player.rs`, the same loop as the page's player) and the page only displays it (see [The server](../hosts/server.md#the-emulation-in-the-server)). The debugger connects directly to this device:

```mermaid
sequenceDiagram
  participant G as GDB
  participant S as Server (device)
  participant P as Web page
  G->>S: RSP packet (e.g. "m20000000,4")
  S->>S: translates to a JSON command, runs it on the device
  S->>G: RSP reply
  S-->>P: screen and state changed (WebSocket)
```

- the debugger must be **accepted**: by a page ("Accept a GDB debugger", `POST /__nwasabi/gdb/accept`, unticked at each opening) or by `--gdb-accept`, refused if the server does not listen on this machine only; otherwise each command answers with an error;
- each debugger command **stops the server's loop**: the debugger drives the device; after a command that changes what the page shows (step, memory write…), the page's views read the device again;
- **only one debugger at a time**; `/__nwasabi/gdb` gives the state (accepted, forced, number of debuggers);
- the server listens only on **this machine** by default (`--host` changes it): a debugger can modify memory and registers.

### End of session when the device changes

Reloading the app, changing model or resuming a state creates a **new device** (the player counts these generations, `generation`): the code is no longer at the same addresses, and the debugger's symbols and breakpoints are those of the old one. At the next `run` or `step` command, the debugger therefore receives "program exited" (`W00`): an editor ends its session, and the next one starts again with the new ELF (`--elf-out`). The protocol does not let the server warn a stopped debugger: it learns it at its next command.

## What GDB reads without going through Nwasabi

The **symbols, lines, variables and types** come from the **ELF** that GDB loaded (`file app.elf`, [App and ELF export](../linking/application.md#elf-export-for-gdb)): Nwasabi does not send them back over the wire. This is what lets `list`, `info locals`, `print`, `next`, `finish`
and `backtrace` work without a protocol extension. Expressions are evaluated **by GDB**, not by `expr.rs`: the latter serves the page console and the expression area.

## In the code

| Where | What |
|---|---|
| [`src/gdb/`](code:src/gdb/) | `mod.rs` (the interface), `arch.rs` (the Cortex-M as GDB sees it: 17 registers), `target.rs` (the device as `gdbstub` sees it: read, write, advance, breakpoints, waiting for a stop), `packets.rs` (the register description) |
| [`serve_connection`](code:src/gdb/target.rs#serve_connection) | serves a client: starts `gdbstub` on the connection |
| [`Debuggee`](code:src/gdb/mod.rs#Debuggee) | "something that answers JSON commands" |
| [`GdbTarget`](code:src/gdb/target.rs#GdbTarget) | the device: the functions that `gdbstub` calls (registers, memory, breakpoints and watchpoints, steps) |
| [`EventLoop`](code:src/gdb/target.rs#EventLoop) | the wait for a stop, in slices, checking the connection between two (Ctrl+C) |
| [`stop_reason`](code:src/gdb/target.rs#stop_reason) | the session's stop reason translated for GDB |
| [`TARGET_XML`](code:src/gdb/packets.rs#TARGET_XML), [`CortexM`](code:src/gdb/arch.rs#CortexM) | the register description |
| [`Debugged`](code:src/server/remote.rs#Debugged), [`serve_gdb`](code:src/server/remote.rs#serve_gdb) | `--gdb`: the server's device |
| [`serve_gdb`](code:src/server/main.rs#serve_gdb), [`gdb_session`](code:src/server/main.rs#gdb_session) | `--gdb-headless`: a separate emulation |
| [`gdbBridge.ts`](code:web/src/gdbBridge.ts), [`GdbView.vue`](code:web/src/components/debug/GdbView.vue) | the page side |
| [`gdb.rs` (tests)](code:tests/gdb.rs), [`gdb_real.rs`](code:tests/gdb_real.rs) | simulated / with a real GDB |

## Why a library for the protocol, and the session for the rest

The GDB **protocol** (packets, checksums, negotiation, target description, reverse execution, no-ack mode…) is maintained by the [`gdbstub`](https://crates.io/crates/gdbstub) library: its updates follow the evolution of the protocol and its fixes, without Nwasabi rewriting packet text. What is left to Nwasabi is **what each operation does**: [`GdbTarget`](code:src/gdb/target.rs#GdbTarget) translates it into a **session command** (read memory → `memory_read`, breakpoint → `break`, reverse execution → `reverse_continue`). GDB, the page and the command line thus exercise **the same code**, so the same bugs are fixed once.

With `--gdb`, the emulation runs **in the server** and not in the page: a hidden tab is slowed down by the browser, whereas a debugger started from an editor precisely leaves the page in the background. The server keeps its pace, always knows the app it runs (hence its ELF), and the debugger talks to it without an intermediary.

## To modify

- **One more operation** (if `gdbstub` offers it): a function of [`GdbTarget`](code:src/gdb/target.rs#GdbTarget) that calls a session command; if the command does not exist, add it first to the [session](./session.md#to-modify). Never read the device memory from `gdb.rs`.
- **Describe more registers** (FPU): [`TARGET_XML`](code:src/gdb/packets.rs#TARGET_XML), [`REGISTER_COUNT`](code:src/gdb/arch.rs#REGISTER_COUNT) and [`CoreRegisters`](code:src/gdb/arch.rs#CoreRegisters) together.
- **One more stop**: [`stop_reason`](code:src/gdb/target.rs#stop_reason).
- **Test**: [`tests/gdb.rs`](code:tests/gdb.rs) replays packets without GDB; [`gdb_real.rs`](code:tests/gdb_real.rs) starts a real GDB if `NWASABI_GDB` or `gdb-multiarch` is available.
