---
title: "Linking"
description: "How Nwasabi turns a .nwa (relocatable ELF object) into an image ready to flash, like the official tool: five steps, inputs, the LinkedApp result and design choices."
---

# Linking

::: tip In short
A `.nwa` is a **puzzle whose pieces do not have an address yet**. The linker chooses where to put each piece in flash and in RAM, then computes all the addresses that refer to them.
:::


A `.nwa` file **is not a program**: it is a 32-bit ARM **relocatable** ELF object (`-Wl,--relocatable`), with relocations that do not have an address yet. NumWorks' official flashing tool links it with a small support object
(the **EADK runtime**) before writing it to the calculator's flash. Nwasabi does this work again: `link::link` produces an image, and `DeviceImage::install` places it in flash like the flashing tool. The images
obtained are **identical byte for byte** to those of the GNU linker (`arm-none-eabi-ld`) with the same link script, except for string merging (Nwasabi does not merge identical strings, which has no consequence).

```rust
link::link(nwa: &[u8], external_data: Option<&[u8]>, layout: &LayoutParams, options: &LinkOptions)
    -> Result<LinkedApp, LinkError>
```

## The inputs

| Input | Role |
|---|---|
| `nwa` | the app's object |
| `external_data` | bytes served to `eadk_external_data` (e.g. KhiCAS); without them, an app that uses them fails (`LinkError::MissingExternalData`) |
| `LayoutParams` | flash area `[flash_start, +flash_length)`, RAM area `[ram_start, +ram_length)`, address of the userland **trampoline**: they come from the `UserlandHeader` of the target firmware and change with the model and the version |
| `LinkOptions` | `limits` (read bounds) and `extended_runtime` (also provide battery and USB; off by default: a real device would refuse these apps) |

Three objects are linked, in this order: **runtime**, **app**, possibly **external data**. When a symbol has several definitions, **the first one wins** (like `eadk.o` before the app in the official tool):
the runtime therefore wins over an app that would define an EADK function itself.

## The five steps

```mermaid
flowchart LR
  in1[".nwa<br/>of the app"] --> P
  in2["EADK runtime<br/>(built by Nwasabi)"] --> P
  in3["external data<br/>(if the app wants it)"] --> P
  P["1. Symbols<br/>table of definitions,<br/>resolution"] --> G["2. Useful sections<br/>gc from _start"]
  G --> L["3. Layout<br/>flash and RAM,<br/>link script order"]
  L --> R["4. Relocations<br/>S + A − P,<br/>Thumb-2 branches"]
  R --> H["5. Header and image<br/>32 bytes, assembly,<br/>warnings"]
  H --> out(["LinkedApp"])
```

1. **Symbols** ([Symbols and useful sections](./symbols.md)): table of global definitions (strong > weak > common), resolution of each symbol that is used.
2. **Unused sections**: a reachability walk starting from `_start` and the three header sections; whatever nothing uses is discarded (the equivalent of `--gc-sections`).
3. **Layout** ([Layout](./placement.md)): classes and order of the link script, flash and RAM.
4. **Relocations** ([Relocations](./relocations.md)): computation of each location, including the long Thumb-2 branches.
5. **Header and image** ([App and ELF export](./application.md)): the 32-byte header, the assembly and the warnings.

## The result: `LinkedApp`

| Field | Content |
|---|---|
| `name`, `api_level`, `icon` | read from `.rodata.eadk_app_name`, `.rodata.eadk_api_level` (exactly 4 bytes) and `.rodata.eadk_app_icon` (raw NWI image) |
| `flash_start`, `flash` | the image to write to flash: header, code, constants, initial copy of `.data` |
| `entry` | address of `_start`, bit 0 set to 1 (Thumb) |
| `app_end` | end of the constants (`_eadk_app_end`), the value written in the header |
| `data`, `bss`, `heap` | `DataSegment { address, flash_address, size }`, `Region { address, size }`; the **heap** goes from the end of `.bss` (and of the common variables) to the end of the reserved RAM |
| `sections`, `symbols` | the `PlacedSection` (name, origin, class, address, flash address, size, alignment) and the `LinkedSymbol` of the final image |
| `debug` | the `.debug_*` sections with their relocations applied ([App and ELF export](./application.md#debug-information)) |
| `warnings` | `LinkWarning`, for example `AppSizeMismatch` |

`installed_size()` gives the space taken once installed: the flashing tool rounds up to the next **64 KiB sector** (`APP_SECTOR_SIZE = 0x1_0000`), and **adds a whole sector** when the size is already aligned.

## Errors: `LinkError`

`Elf` (unreadable file), `MissingSection` (a section required by the app format), `InvalidApiLevel`, `UndefinedSymbol` (a symbol that is used but defined nowhere), `MissingExternalData`, `Relocation` (a relocation could not be
applied), `DiscardedSection` (an active symbol points to a discarded section: an abnormal case), `FlashOverflow`/`RamOverflow` (with what is needed and what is available) and `Unsupported` (thread-local variables). The messages give the symbol, the
section and the object.

## Pages

- [Reading ELF](./elf.md)
- [Symbols and useful sections](./symbols.md)
- [Layout](./placement.md)
- [Relocations](./relocations.md)
- [The EADK runtime](./runtime.md)
- [App and ELF export](./application.md)

## In the code

| File | Role | What to look at |
|---|---|---|
| [`link/mod.rs`](code:src/link/mod.rs) | the API and the types | [`link`](code:src/link/mod.rs#link), [`LinkedApp`](code:src/link/mod.rs#LinkedApp), [`LayoutParams`](code:src/link/mod.rs#LayoutParams), [`LinkOptions`](code:src/link/mod.rs#LinkOptions), [`LinkWarning`](code:src/link/mod.rs#LinkWarning) |
| [`link/linker.rs`](code:src/link/linker.rs) | the core: symbols, sorting, layout, image | [`run`](code:src/link/linker.rs#run), [`Reachability`](code:src/link/linker.rs#Reachability), [`layout`](code:src/link/linker.rs#layout), [`classify`](code:src/link/linker.rs#classify) |
| [`link/relocate.rs`](code:src/link/relocate.rs) | one relocation | [`apply`](code:src/link/relocate.rs#apply), [`RelocError`](code:src/link/relocate.rs#RelocError) |
| [`link/thumb.rs`](code:src/link/thumb.rs) | the encoding of branches and of `movw`/`movt` | [`encode_branch_offset`](code:src/link/thumb.rs#encode_branch_offset), [`encode_mov16`](code:src/link/thumb.rs#encode_mov16) |
| [`link/runtime.rs`](code:src/link/runtime.rs) | the built EADK runtime | [`build_runtime`](code:src/link/runtime.rs#build_runtime), [`EADK_SVC`](code:src/link/runtime.rs#EADK_SVC), [`START_CODE`](code:src/link/runtime.rs#START_CODE) |
| [`link/export.rs`](code:src/link/export.rs) | the executable ELF for GDB | [`to_elf`](code:src/link/export.rs#to_elf) |
| [`link/error.rs`](code:src/link/error.rs) | the errors | [`LinkError`](code:src/link/error.rs#LinkError) |
| [`elf/`](code:src/elf/) | ELF reading and writing | [`ElfObject`](code:src/elf/mod.rs#ElfObject), [`ObjectWriter`](code:src/elf/writer.rs#ObjectWriter) |

## Why write the linker again

- **The behavior of the official tool is the contract**: its addresses, its section order, its quirks (the header size that forgets `.data`, `COMMON` outside `.bss`) are what apps assume. Using an existing linker (GNU `ld`) would have required embedding a foreign tool in a web page; writing it in Rust makes it available in the browser, with the same clear errors as the rest.
- **The proof of fidelity is automatic**: [`link_corpus.rs`](code:tests/link_corpus.rs) compares the image of each app in the corpus to a reference, itself checked against `arm-none-eabi-ld` with the same script. If a change alters one byte, the test fails.
- **The runtime is built, not copied**: the official runtime belongs to NumWorks; here each function is a `svc` written as bytes and checked with the assembler, which depends on no third-party file.

## To modify

- **A new relocation type**: [`relocate.rs`](code:src/link/relocate.rs) (one branch of `apply`), its constants in [`elf/reloc.rs`](code:src/elf/reloc.rs), and an encoding test in the same file. If it touches a 32-bit instruction, go through [`thumb.rs`](code:src/link/thumb.rs).
- **A new section order**: [`classify`](code:src/link/linker.rs#classify) and [`layout`](code:src/link/linker.rs#layout); check that `tests/golden/link_images.tsv` does not change for a change that should change nothing.
- **A new EADK function**: [`EADK_SVC`](code:src/link/runtime.rs#EADK_SVC) and the kernel ([System calls](../kernel/system-calls.md#making-changes)).
- **A new diagnostic**: a variant of [`LinkError`](code:src/link/error.rs#LinkError) **with the names** (symbol, section, object); a message that says "relocation error" and nothing more costs hours.
- **Tests**: [`link_synthetic.rs`](code:tests/link_synthetic.rs) (objects built by `ObjectWriter`), [`link_corpus.rs`](code:tests/link_corpus.rs), [`emulator_apps.rs`](code:tests/emulator_apps.rs).
