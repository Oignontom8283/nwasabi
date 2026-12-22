---
title: "Symbols and useful sections"
description: "Resolution of symbols between the runtime, the app and the external data, strength of definitions, link script symbols, common variables and removal of unused sections."
---

# Symbols and useful sections

## Table of definitions

The global definitions of all objects are gathered in one table (`linker.rs`). Their **strength** is ordered: a **strong** symbol wins over a **weak** one, which wins over a **common** one (`COMMON`).
With equal strength, **the first definition wins** (the equivalent of `--allow-multiple-definition`): the order of the objects decides, runtime first.

A symbol used by a relocation resolves (`Resolved`) to:

| Resolution | Case |
|---|---|
| defined in an object | the one that uses it or another one |
| defined by the linker | the nine symbols of the "link script" |
| weak, defined nowhere | equals **0** (a `bl` to it becomes `nop.w`) |
| undefined | **error** `LinkError::UndefinedSymbol` if someone really uses it |

The symbols that the linker defines itself (`runtime::linker_symbols`):

| Symbol | Value |
|---|---|
| `_userland_trampoline_address` | address of the userland function table (`LayoutParams::trampoline_address`) |
| `_heap_start`, `_heap_end` | heap: after `.bss` and the commons, up to the end of the reserved RAM |
| `_data_section_start_flash`, `_data_section_start_ram`, `_data_section_end_ram` | initial copy of `.data` in flash, and its run-time location |
| `_bss_section_start_ram`, `_bss_section_end_ram` | `.bss` |
| `_eadk_app_end` | end of the code and constants |

Plus `_eadk_external_data_start` and `_eadk_external_data_size`, defined by the external data object.

## Useful sections

The "`gc-sections`" step (`Reachability`) starts from the **roots**: `_start` and the three sections that the app header reads (API level, name, icon). It marks everything that these sections reference through a relocation,
recursively. Relocations of type `R_ARM_NONE` **count as dependencies** (this is how an exception table keeps its routine). The unwind tables `.ARM.exidx` are kept with the code they describe
(they point to routines `__aeabi_unwind_cpp_pr0`… that the official linker also keeps) but **are not placed**: nobody reads them on Epsilon. `.ARM.extab` is ignored in the same way.

## Common variables

`SHN_COMMON` symbols are gathered **by name**: maximum size, maximum alignment. Only those that the app really uses (`Reachability::commons`) are placed. The official link script has no provision for `COMMON`: these
variables are placed **after `.bss`**, so **outside the area that `_start` zeroes** — observed behavior of the official tool, reproduced as is: an uninitialized common variable is not guaranteed to be zero.

## Special sections

`TLS` (thread-local variables) is refused (`LinkError::Unsupported`). A section that is not allocated in memory (`!SHF_ALLOC`) is not placed; the `.debug_*` sections follow a separate path
([App and ELF export](./application.md#debug-information)).

## In the code

| Where | What |
|---|---|
| [`Obj`](code:src/link/linker.rs#Obj) | an input object (origin + ELF) |
| [`resolve`](code:src/link/linker.rs#resolve), [`Resolved`](code:src/link/linker.rs#Resolved) | resolution of a symbol |
| [`rank`](code:src/link/linker.rs#rank), [`build_globals`](code:src/link/linker.rs#build_globals) | strength strong / weak / common, and table of definitions |
| [`Reachability`](code:src/link/linker.rs#Reachability) | the useful sections and the commons used |
| [`LINKER_SYMBOLS`](code:src/link/linker.rs#LINKER_SYMBOLS), [`linker_symbols`](code:src/link/runtime.rs#linker_symbols) | the "link script" symbols |

## Why "the first definition wins"

The runtime is linked **before** the app, like `eadk.o` before the app in the official tool, and the official linker is run with the equivalent of `--allow-multiple-definition`. Reproducing this behavior, including in the cases where it can be surprising (an app that redefines `eadk_random` uses the runtime's one), is what makes the images **identical**.

## To modify

- **Change the order of the objects**: [`link`](code:src/link/mod.rs#link) builds the vector; the order changes **which definition wins**.
- **Add a link script symbol**: [`linker_symbols`](code:src/link/runtime.rs#linker_symbols), [`LINKER_SYMBOLS`](code:src/link/linker.rs#LINKER_SYMBOLS), and its value in [`layout`](code:src/link/linker.rs#layout).
- **Symptom "undefined symbol" on an app that works on the device**: check whether the function is missing from the runtime ([`EADK_SVC`](code:src/link/runtime.rs#EADK_SVC)) or whether it is **weak** and undefined (value 0, branch replaced by `nop.w`).
