---
title: "How it works"
description: "Architecture of Nwasabi for expert readers: Cortex-M7 processor, memory, simulated kernel, linker, debugging, hosts and verification, with the invariants and design choices."
---

# How it works

::: tip In short
Nwasabi is a **fake device** good enough to fool an app. The processor is copied instruction by instruction; everything that normally comes from the calculator's system (screen, keyboard, time, files) is played by a small home-made "kernel". This page is the map: each box has its own page.
:::


This section describes **how** Nwasabi emulates a NumWorks app, and **why** each piece is built that way. It is for readers who want to read, check or extend the code: the pages give the structures, the constants, the invariants and the edge cases, with the module names. To use Nwasabi, see the [Guide](../guide/index.md) instead; for the formats and the system call numbers, see the [Reference](../reference/compatibility.md).

::: info New to emulation?
If the words "register", "linker" or "svc" mean nothing to you, start with the [Introduction to emulation](./introduction/index.md): four short pages for someone who can program.
:::

## What is emulated, and what is not

Nwasabi does not run Epsilon, the calculator's system. It runs **the app alone**, on an emulated ARM Cortex-M7 processor, and replaces what the app sees of the system with a simulated kernel:

- the app is a relocatable ELF object (`.nwa`); a home-made **linker** places it in memory the way the official flashing tool does;
- the **processor** runs Thumb-2 instructions (ARMv7E-M, DSP, FPv5-D16);
- a **memory** made of zones, with permissions and access tracking, reproduces the chip's memory map;
- a **device** builds in memory what Epsilon would leave there (headers, userland tables, empty file system);
- every `svc` of the app falls into the **simulated kernel**, which provides the screen, the keyboard, the time and the files;
- all of it is driven by a cooperative **emulator**, which gives control back to the host at every frame, wait or stop.

## The layers

```mermaid
flowchart TB
  subgraph hotes["Hosts: they give the time, the keys, the disk, the screen"]
    web["Web page<br/>(in a Worker)"]
    srv["nwasabi server"]
    cli["nwasabi-cli"]
    js["@nwasabi/js library"]
  end
  gdbs["GDB server"]
  session["Session<br/>JSON protocol: the only way to control"]
  subgraph coeur["The core (pure: no thread, no clock, no file)"]
    emu["Emulator<br/>cooperative execution"]
    dbg["debuginfo<br/>DWARF, expressions"]
    kern["Kernel<br/>system calls, screen, keyboard, time"]
    dev["DeviceImage<br/>profile, OS structures, apps"]
    cpu["Cpu<br/>Thumb-2, DSP, FPU"]
    mem["Memory<br/>zones, permissions, tracking, watching"]
    lnk["link + elf<br/>linking"]
  end
  web --> session
  js --> session
  cli --> session
  srv --> gdbs
  gdbs --> session
  session --> emu
  session --> dbg
  emu --> cpu
  emu --> kern
  emu --> dev
  emu --> lnk
  cpu -. "Bus" .-> mem
  cpu -. "Hooks (svc)" .-> kern
  dev --> mem
```

The `cpu::Bus` trait (the memory) and the `cpu::Hooks` trait (the `svc` calls) are the only seams between the processor and the rest: the `cpu` module uses nothing else in the crate, which `tests/cpu_independence.rs` checks.

## Principles that hold everything together

| Principle | Consequence |
|---|---|
| **The core is pure**: no thread, no system clock, no input or output | the host gives the keys and makes time pass; the same module runs natively and in WebAssembly |
| **Determinism**: same inputs, same execution | time is virtual by default; the history (going back in time), the `.nrp` recordings and the reference tests depend on it |
| **A single way to control**: the session | the GDB server, the page, the command line and the JS library only carry JSON requests; there is no second execution path |
| **We read the memory, not the configuration** | the inspection, the file system and the OS structures are read again each time from the emulated memory: if the app damages them, we see it |
| **Nothing from the official firmware is embedded** | the values (headers, tables, event texts) are recordings of behavior, redone; the font is original |
| **A fault stops, it does not execute** | no exception handlers: the cause is noted in the simulated fault registers and the app stops |

## Module map

| Module (`src/`) | Role | Page |
|---|---|---|
| `cpu/` | decoding, execution, FPU, exceptions, disassembler | [Processor](./processor/index.md) |
| `memory/` | zones, pages, permissions, tracking, watchpoints, snapshots | [Memory](./memory/index.md) |
| `profile/`, `device/`, `structures/`, `inspect/`, `scb.rs`, `settings.rs` | device: firmware profiles, OS structures, fault registers | [Device](./memory/device.md) |
| `kernel/` | `svc`, screen, keyboard, events, time, font | [Simulated kernel](./kernel/index.md) |
| `storage/` | the calculator's file system | [Files](./kernel/files.md) |
| `elf/`, `link/` | ELF reading, linking, ELF export | [Linking](./linking/index.md) |
| `emulator/` | cooperative execution, breakpoints, profile | [Execution](./execution/index.md) |
| `debuginfo/`, `symbols.rs` | DWARF, stack, expressions, readable names | [Debugging](./debugging/index.md) |
| `session/`, `gdb/` | JSON protocol, history, GDB server | [Session](./debugging/session.md), [GDB](./debugging/gdb.md) |
| `formats/`, `keymap/`, `json.rs` | `.nds`, `.nfd`, `.nfs`, `.nrp`, `.nmk` formats | [Formats](../reference/formats/index.md) |
| `wasm.rs`, `server/`, `cli/`, `packages/`, `web/` | hosts | [Hosts](./hosts/index.md) |

## Where to start depending on what you want to do

| If I want to… | I start with… |
|---|---|
| understand what an emulator is | [Introduction to emulation](./introduction/index.md) |
| understand the overall architecture | this page, then [Execution](./execution/index.md) |
| add an ARM instruction | [Processor](./processor/index.md) → [Decoding](./processor/decoding.md) → [Execution](./processor/execution.md) → [Verification](./verification/index.md) |
| change a system call | [Simulated kernel](./kernel/index.md) → [System calls](./kernel/system-calls.md) → [Verification](./verification/index.md) |
| fix an app loading problem | [Linking](./linking/index.md) → [Relocations](./linking/relocations.md) → [Layout](./linking/placement.md) |
| understand the debugger | [Session](./debugging/session.md) → [DWARF](./debugging/dwarf.md) → [Stack](./debugging/stack.md) → [GDB](./debugging/gdb.md) → [History](./debugging/history.md) |
| change the web interface | [Hosts](./hosts/index.md) → [Web page](./hosts/web.md) → [JavaScript library](./hosts/js-library.md) |

## Reading this section

The pages go from the bottom up: [processor](./processor/index.md), [memory](./memory/index.md), [kernel](./kernel/index.md), [linker](./linking/index.md), [execution](./execution/index.md), [debugging](./debugging/index.md), [hosts](./hosts/index.md), [verification](./verification/index.md). Each page cites the modules and the constants so that the code can be found with one search.
