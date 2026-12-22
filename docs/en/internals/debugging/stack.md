---
title: "Call stack"
description: "Exact unwinding with the CFI call tables of .debug_frame, stack estimation without debug information, case of hand-written support functions."
---

# The call stack

::: tip In short
To know "who called me?", you have to walk back up the stack. With `-g`, the compiler gives the **exact plan**; without it, Nwasabi **guesses** by looking, in the stack, for addresses that look like call returns.
:::


A Thumb instruction set **does not chain stack frames**: no register points to the caller's frame. Nwasabi therefore knows two methods.

```mermaid
flowchart TD
  A(["Request: the stack at the stop"]) --> B{"Does the application have<br/>debug information (.debug_frame)?"}
  B -- yes --> C["unwind(): CFI tables<br/>EXACT frames"]
  B -- no --> D["backtrace(): look in the stack<br/>for the words that follow a bl / blx<br/>ESTIMATED frames"]
  C --> E{"Does the CFI describe this code?"}
  E -- yes --> F["caller frame: registers + CFA"]
  E -- "no (hand-written eadk function)" --> G["leaf: return in lr<br/>(valid for the first frame only)"]
  F --> H{"lr undefined, or no progress?"}
  H -- yes --> Z(["top of the stack"])
  H -- no --> C
  G --> C
```

## Exact: the CFI tables (`debuginfo/unwind.rs`)

With `-g`, the application contains `.debug_frame`: for each code address, call tables (CFI, "Call Frame Information") that say **where the function stored its return address** and how to find the caller's frame.

- `cfa_at(regs, pc, is_return_address)` computes the **CFA** (the stack address at function entry) for the instruction `pc`;
- `caller(...)` returns the caller's frame: its registers (the registers that the function did not save keep their current value, for lack of better) and its CFA;
- `unwind(...)` repeats up to the top. It stops on an **undefined** `lr` ("we are at the top of the stack"), when the tables are missing, or **with no progress** (same stack or address): a loop cannot go on forever.

For frames other than the first, the address examined is `return_address − 1`, so as to land inside the call instruction and not on the next one (a function that never returns or that ends with a call).

**Code not described by the compiler** (the `eadk` functions written by hand in the runtime) is a **leaf**: the return address is in `lr`, the stack has not moved. Only the **first** frame can rely on it: this is what makes it possible to stop
in a system call and go back up to the application.

A frame (`Frame`) gives: the address of the instruction (the current one for frame 0, the return address for the others), the 16 registers, the CFA, and — through `DebugInfo` — the function, the line, the parameters and the variables.

## Estimated: without information

Without `.debug_frame` (or in code that it does not describe: a library compiled without `-g`), `session/debug.rs::backtrace` **rebuilds** the stack: it walks the stack looking for words that are **plausible return addresses**,
that is, that follow a call instruction (`bl` or `blx`) in the application code. For each candidate, `call_before(ret)` looks at the instruction that precedes the address (bit 0 removed), gives its size and, for a `bl`, its target. At most
8192 stack words are examined (`MAX_WORDS`).

This is an **estimate**: an old return address left in the stack can slip in (estimated frames are flagged as such). It is enough to locate "who called me" in an application without `-g`.

## The names

A function name comes from the debug information if there is some, otherwise from the **symbols of the `.nwa` file** (`LinkedApp::symbols`); without them, only addresses are known. `session/debug.rs::symbol_text` returns `function+0x10`. C++ and
Rust names are **demangled** ([C++ and Rust](./languages.md#readable-names-demangling)).

## In the code

| Where | What |
|---|---|
| [`unwind`](code:src/debuginfo/unwind.rs#unwind), [`caller`](code:src/debuginfo/unwind.rs#caller), [`cfa_at`](code:src/debuginfo/unwind.rs#cfa_at) | the exact stack |
| [`backtrace`](code:src/session/debug.rs#backtrace), [`call_before`](code:src/session/debug.rs#call_before) | the estimated stack |
| [`frames_of`](code:src/session/source.rs#frames_of) | the frames used by source-level debugging |
| [`symbol_text`](code:src/session/debug.rs#symbol_text) | "function+0x10" |

## Why two methods

The estimate works **everywhere** (code without `-g`, libraries) but can be wrong; the CFI is **exact** but only describes what the compiler described. Keeping both means there is **always** a stack, with the confidence level shown. The CFI relies on `.debug_frame` rather than `.eh_frame` or the ARM tables (`.ARM.exidx`): the latter are not placed by the linker and their format is less general.

## To modify

- **Debug hand-written code (assembly) better**: add `.cfi_*` directives to the assembly source; the stack becomes exact without touching Nwasabi.
- **A wrong stack at the first frame**: check whether the pc is in code that is **not described** (the function is then treated as a leaf).
