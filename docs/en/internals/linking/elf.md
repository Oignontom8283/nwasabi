---
title: "Reading and writing ELF"
description: "Nwasabi's safe ELF reader (no panic on malformed input, configurable bounds) and the object writer that builds the runtime and the exported ELF."
---

# Reading and writing ELF

## Reading: `ElfObject::parse`

`elf/` reads 32-bit little-endian ARM relocatable ELF files. The reader is written to **never panic** on malformed input — the file may come from a stranger, dropped into a web page: all positions and
sizes are checked, with errors (`ElfError`: `Truncated`, `NotElf`, `UnsupportedClass`, `UnsupportedMachine`, `SectionOutOfBounds`, `TooMany`, `RelaNotSupported`, `Malformed`…) that say where.

Bounds (`Limits`, configurable): a file of at most **64 MiB**, 100,000 sections, 2,000,000 symbols, 8,000,000 relocations.

Structures read: the header (`Header`: class, byte order, ARM machine, number of sections), the sections (`Section`: name, type, flags `SHF_ALLOC/WRITE/EXECINSTR/TLS`, content, alignment, `link`, `info`), the symbols
(`Symbol`: name, value, size, binding `Local/Global/Weak`, type, section or `Abs`/`Common`/`Undefined`) and the **REL** relocations (without an explicit addend: the value already in place serves as the addend), grouped by the section to patch.
The useful relocation constants are in `elf/reloc.rs`.

## Writing: `ObjectWriter`

`elf/writer.rs` writes a minimal relocatable ELF object: sections, symbols, relocations. It is used to **build objects without a compiler**: the runtime's system call stubs, the external data object, the objects of the linker
tests. The result is a valid `.o` that `ElfObject::parse` reads back and that the GNU tools can read. The **executable** ELF that GDB reads (`LinkedApp::to_elf`) is written by the `link/export.rs` module: see
[App and ELF export](./application.md#elf-export-for-gdb).

## In the code

| Where | What |
|---|---|
| [`ElfObject::parse`](code:src/elf/mod.rs#parse) | the reader's entry point |
| [`Limits`](code:src/elf/mod.rs#Limits) | the bounds against excessive sizes |
| [`header.rs`](code:src/elf/header.rs), [`section.rs`](code:src/elf/section.rs), [`symbol.rs`](code:src/elf/symbol.rs), [`reloc.rs`](code:src/elf/reloc.rs), [`reader.rs`](code:src/elf/reader.rs) | the pieces of the format |
| [`ElfError`](code:src/elf/error.rs#ElfError) | the errors, all with their position |
| [`ObjectWriter`](code:src/elf/writer.rs#ObjectWriter) | writing a minimal object |
| [`elf/tests.rs`](code:src/elf/tests.rs) | tests (including truncated or malformed files) |

## Why a reader that never panics

The file can be **dropped by anyone into a web page**. A reader that panicked on a wrong offset would crash the tab (in WebAssembly, `panic = "abort"`). So every position and every size is checked by `reader.rs`, and the errors say **where** they happen. The bounds of [`Limits`](code:src/elf/mod.rs#Limits) also stop a small file from asking for gigabytes.

## To modify

- **Read a new field**: add it to the structure concerned (`section.rs`…), read it through `reader.rs` (never index directly), add a test with an invalid value.
- **Support `RELA`** (relocations with an explicit addend): today it gives `RelaNotSupported`; it would need reading here and applying in [`relocate.rs`](code:src/link/relocate.rs) (which assumes `REL`).
