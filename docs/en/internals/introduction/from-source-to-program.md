---
title: "From source code to a running program"
description: "Compilation, object file, symbols, relocations, linking, flash and startup: what a .nwa contains and why it has to be linked before it runs."
---

# From source code to a running program

::: tip In short
The compiler produces a file whose **addresses are not yet known**. The **linker** decides where to put each piece in memory, then fills in the addresses. A `.nwa` is that file **before** this step; Nwasabi does the step itself, like NumWorks' official tool.
:::

## 1. The compiler does not know the addresses

You write:

```c
int counter = 0;
void increment(void) { counter++; }
int main(void) { increment(); return counter; }
```

The compiler translates each file into **instructions**, but it does not know where `counter` and `increment` will be placed in memory (that depends on the rest of the program and on the machine). So it leaves **holes**: "here, the address of `counter`", "here, the address of `increment`".

## 2. An object file: sections, symbols, relocations

The file produced (**ELF** format, extension `.o`) contains:

| Element | Role | Example |
|---|---|---|
| **sections** | blocks of bytes grouped by kind | `.text` (code), `.rodata` (constants), `.data` (initialized variables), `.bss` (zero variables) |
| **symbols** | the **names** defined and used | `main`, `increment`, `counter`, and `eadk_display_push_rect` (used, defined elsewhere) |
| **relocations** | the **holes** to fill and how | "at byte 12 of `.text`, put the address of `counter`" |

## 3. The linker places everything and fills the holes

```mermaid
flowchart LR
  o1["object file 1<br/>(sections, symbols, holes)"] --> L
  o2["object file 2"] --> L
  lib["libraries"] --> L
  L["Linker<br/>1. resolve symbols<br/>2. discard what is unused<br/>3. place sections<br/>4. fill the holes"] --> exe["Image ready<br/>to put in memory"]
```

In order: it **matches** each name used with its definition, **throws away** the sections nobody uses, **places** the sections at addresses (code in flash, variables in RAM), then **computes** each address and writes it into the holes. The details are in [Linking](../linking/index.md).

## 4. Why a `.nwa` is "almost" a program

NumWorks distributes external apps as an **unlinked object file** (`.nwa`). The calculator does not know how to link: it is the **flashing tool** (`nwlink`, on the computer) that links the app with a small support file, **the EADK runtime**, then writes the result to flash.

```mermaid
flowchart LR
  src["your code (C, C++, Rust)"] --> cc["compiler"] --> nwa[".nwa<br/>(unlinked object)"]
  nwa --> link["linker<br/>+ EADK runtime"]
  link --> flash["image in the<br/>calculator's flash"]
  flash --> run["the calculator<br/>runs it"]
```

**Nwasabi replaces the last two boxes**: it links the `.nwa` itself (with its own implementation of the runtime), places the image in a **simulated** flash, then has the emulated processor execute the instructions.

## 5. At startup: `_start`

The runtime provides `_start`, the very first function executed. It prepares memory (copying `.data` from flash to RAM, zeroing `.bss`) then calls `main`. When `main` returns, the app is finished.

## 6. The runtime: the "system" functions

The `eadk_*` functions (`eadk_display_push_rect`, `eadk_keyboard_scan`…) do not exist in your code: they come from the runtime, which reduces them to **an `svc` followed by a return**. The app therefore asks the system for a service without knowing its code. This is the boundary that Nwasabi replaces with its simulated kernel.

## To remember

- An object file = sections + symbols + holes (relocations).
- The linker places and fills: without it, a `.nwa` has no addresses.
- Nwasabi does itself what the flashing tool does, then simulates the calculator around the app.

Next: [Emulating: the loop and its pitfalls](./emulating.md).
