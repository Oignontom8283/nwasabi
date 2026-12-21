---
title: "Debugging"
description: "Overview of the Nwasabi debugging stack: breakpoints, watchpoints, DWARF, exact or estimated call stack, expressions, deterministic history, JSON session and GDB server."
---

# Debugging

::: tip In short
Every debugger (web page, GDB, command line) talks to **the same session**, through JSON requests. There is only one execution path to maintain, so GDB sees exactly what the page sees.
:::


Debugging in Nwasabi rests on one idea: **a single control path**. The page, `nwasabi-cli session`, the `@nwasabi/js` library and the GDB server all send **JSON requests** to a `Session`, which drives an `Emulator`. There is
no second execution path to maintain: a GDB debugger sees exactly what the web interface sees.

```mermaid
flowchart LR
  gdb[GDB / IDE] -->|RSP| srv[gdb/]
  srv -->|JSON| ses[Session]
  page[Page] -->|JSON| ses
  cli[nwasabi-cli] -->|JSON| ses
  ses --> emu[Emulator]
  ses --> src[session/source.rs]
  src --> dbg[debuginfo : lines, functions, types, stack]
  src --> expr[expr.rs / eval.rs]
  ses --> his[history.rs]
  emu --> mem[Memory : watchpoints]
```

## The building blocks

| Block | Role | Page |
|---|---|---|
| breakpoints (address, condition) and watchpoints | `Emulator` and `Memory` | [Cooperative execution](../execution/index.md), [Memory](../memory/index.md) |
| `debuginfo`: DWARF reading | lines, functions, variables, types | [DWARF](./dwarf.md) |
| call stack | exact CFI, or estimated without information | [Call stack](./stack.md) |
| expressions | C syntax, assignments, function calls | [Expressions](./expressions.md) |
| C++ and Rust | qualified names, classes, variants, methods, readable names | [C++ and Rust](./languages.md) |
| history | going back in time with restore points and replay | [History](./history.md) |
| session | JSON protocol, effects on the history | [The session](./session.md) |
| GDB | Remote Serial Protocol, bridge with the page | [GDB server](./gdb.md) |

## Without debug information

Without `-g`, nothing of the above (lines, variables, types) exists. What remains: breakpoints by address, watchpoints, instruction stepping, disassembly, registers, memory, the **estimated** stack, the profile and the
symbols of the `.nwa` file (which give the function names). `step` and `next` become instruction steps.

## Notable design choices

- **Expressions can modify the device.** An assignment or a function call writes to memory or registers; the session detects it (`EmuTarget::dirty`) and **resets the history**. Read-only expressions do not.
- **A function call is run on the emulator**, with a return trapped by a breakpoint, then the processor and the kernel are **restored**; memory keeps the effects of the call, as with GDB.
- **Replay ignores breakpoints and watchpoints** (`suspend_debugging`) to rebuild a state exactly, then puts them back.
- **No time model for exceptions**: a fault stops the application; its causes are in the [fault registers](../memory/device.md#fault-registers).

## In the code

| Folder or file | Content |
|---|---|
| [`src/debuginfo/`](code:src/debuginfo/) | DWARF reading, types, values, expressions, stack |
| [`src/session/`](code:src/session/) | the session, the history, the source commands |
| [`src/gdb/`](code:src/gdb/) | the GDB server and the bridge |
| [`src/symbols.rs`](code:src/symbols.rs) | readable names (demangling) |
| [`web/src/gdbConsole.ts`](code:web/src/gdbConsole.ts) | the GDB-style console of the page |
| [`web/src/components/debug/`](code:web/src/components/debug/) | the views of the Debug tab |

The following pages detail each block with its files and modification recipes.

## Why this organization

- **`debuginfo` does not depend on the emulator**: it reads bytes and produces structures; access to the device memory goes through a trait ([`Target`](code:src/debuginfo/eval.rs#Target)). This makes it testable without a device, and reusable by the exported ELF.
- **The session makes the link**: it alone knows both the emulator and `DebugInfo`. Adding a command always means adding a branch to the session.
- **GDB duplicates nothing**: it contains no debugging logic, only packet translation.

## To modify

- **Add a debug command**: see [The session](./session.md#to-modify).
- **Add a language**: it needs DWARF that describes its types; see [C++ and Rust](./languages.md#to-modify).
- **Add a view to the page**: a component in [`components/debug/`](code:web/src/components/debug/), an entry in [`DebugTab.vue`](code:web/src/components/tabs/DebugTab.vue), translation keys in **both** languages (`locales.mjs` checks both).
