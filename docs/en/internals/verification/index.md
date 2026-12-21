---
title: "Verification"
description: "How Nwasabi is verified: processor test vectors produced by QEMU, C test apps, third-party corpus, references, native and WebAssembly parity, a real GDB, site tests."
---

# Verification

::: tip In short
We verify from the smallest to the largest: one **instruction** against QEMU, one test **app**, **third-party apps**, **WebAssembly** against native, and a **real GDB**.
:::


An emulator is only worth something if it is right. Nwasabi's checks have several levels, from the smallest (one instruction) to the largest (a third-party app, a real GDB). No test depends on the network or on a NumWorks file.

```mermaid
flowchart BT
  A["1. One instruction<br/>QEMU vectors, unit tests"] --> B["2. One app<br/>C apps that check themselves"]
  B --> C["3. Third-party apps<br/>corpus: no fault, stable screen, linked image identical to ld"]
  C --> D["4. The core from the top<br/>session, formats, files, debugger"]
  D --> E["5. Native against WebAssembly<br/>parity, Player pacing"]
  E --> F["6. A real GDB<br/>gdb_real against --gdb-headless"]
  F --> G["7. The site<br/>types, translations, links, interface logic"]
```

## 1. The processor against QEMU

`tests/cpu/generate_vectors.py` writes small Thumb-2 programs that chain **hundreds of cases** per batch: each case loads initial values into `r0`–`r11` and into the flags, runs a few instructions, then copies the registers,
`APSR` and a 64-byte buffer into a results area (`OUT = 0x2001_0000`). **QEMU** (machine `mps2-an500`, Cortex-M7) runs the program: it is the **oracle**. `tests/cpu_vectors.rs` replays the same programs on `cpu::Cpu` and compares **byte for byte**
(a final `0x00C0FFEE` marker detects a truncated run). The initial values are boundary values (`0`, `1`, `0x7FFFFFFF`, `0x80000000`, `0xFFFFFFFF`, `0x55555555` patterns…) for 60% of them and random otherwise, with a fixed seed. The floating-point batches (`FP_CASE_WORDS = 62`) add
`FPSCR` and `s0`–`s31`. The `.bin`, `.expected` and `.cases` files (the text of each case, to read the differences) are versioned in `tests/golden/cpu/`; QEMU is only needed to **regenerate** them.

`tests/cpu_independence.rs` checks that `src/cpu/` uses nothing else in the crate. The unit tests of `cpu/tests.rs` (655 lines) cover the cases that the vectors do not cover: exceptions, exclusivity, `IT` blocks.

A systematic review of **all the Thumb-2 encodings** of ARMv7E-M was done: the decoder and the disassembler recognize the same things, and everything the Cortex-M7 cannot do (coprocessors, NEON, ARM mode) gives `Unimplemented`.

## 2. Compiled test apps

`tests/apps/` contains tiny `.nwa` apps in **C** compiled by GCC (`just build-test-apps`, binaries versioned in `bin/`) that **check themselves** (`CHECK` macro): `integer.c` (division, long multiplications, bit fields, `rev`, `clz`, table branches),
`float.c` (single precision), `keys.c`, `exclusive_flash.c` and `exclusive_ram.c` (`ldrex` accepted in flash, `BusFault` in RAM), `debugme.c` (for the debugger), `aux_flash.c` and `flash_rw.c` (auxiliary data and flash programming), `modifiers.c`. They prove that a real file
produced by a compiler goes through the **whole** chain (reading, linking, running). They return 0 if all is well, otherwise the number of the first failed line.

## 3. The third-party corpus

If the `local/nwa` folder (ignored by git) contains third-party `.nwa` files, tests use them; otherwise they are **skipped with a message** on the error output. `just test-corpus <folder>` gives another folder and makes the corpus **mandatory**: without it, or with an app that is missing from the references, the tests fail. `NWASABI_REQUIRE_CORPUS=1` gives the same behavior to any command (for example in a continuous integration that has a corpus).

| Test | What it checks |
|---|---|
| `emulator_corpus` | no app stops on an **emulation fault** (unknown instruction or system call, invalid access) and the screen after a fixed number of instructions is **always the same** (`tests/golden/screens.tsv`) |
| `link_corpus` | the size and CRC-32 of the **linked image** of each app, and its main addresses (`link_images.tsv`); these images were checked against `arm-none-eabi-ld` with the same script: **identical byte for byte** except for string merging |
| `corpus_elf`, `device_corpus` | ELF reading of all the apps; installation of each one into a built device |
| `debugger_corpus` | the debug information of real apps reads without error, their addresses are found again in the line table |

`just update-golden <folder>` regenerates the references after an intended change.

## 4. The core from the top

Native integration tests (`tests/*.rs`): `emulator_apps`, `emulator_exclusive`, `emulator_fs`, `emulator_memory`, `emulator_nested`, `session`, `settings`, `flash`, `apps_flash`, `formats`, `fixtures` (one file of each format), `inspect_structures`, `link_synthetic` (objects built
by `ObjectWriter`), `cli`, `server`, `gdb`, `debugger` (23 tests: expressions, calls, C++, Rust, expression history), `gdb_real`.

**`gdb_real`** launches a **real GDB** (`gdb-multiarch` or `arm-none-eabi-gdb`, variable `NWASABI_GDB`) against `nwasabi --gdb-headless` with the app's ELF: breakpoint on a function, stack, variables, source lines, `finish`, `watch`. It is skipped without GDB. Three test projects
(C, C++, Rust), compiled by hand, were used to validate all the expressions and commands against a real GDB.

### The recorded references

Four files in [`tests/golden/`](code:tests/golden/) keep a **complete transcript** of a behavior, so that a refactoring of the code is proven to have no effect: [`protocol.snap`](code:tests/golden/protocol.snap) (the session protocol: each command with its exact response), [`gdb.snap`](code:tests/golden/gdb.snap) (a GDB session), [`disasm.snap`](code:tests/golden/disasm.snap) (the disassembler on all Thumb encodings) and [`errors.snap`](code:tests/golden/errors.snap) (the message of each library error). They are managed by the [`insta`](https://crates.io/crates/insta) library: a failing test shows the **difference**, and `INSTA_UPDATE=always cargo test --test <name>` rewrites the file after an intended change.

### Randomly drawn values and speed

[`proptests.rs`](code:src/cpu/proptests.rs) compares the processor's arithmetic, flags, shifts, multiplication and division to a reference computation on randomly drawn values (with the boundary values). Few cases per property: the suite stays fast.
The **real speed** of the processor is measured with [`benches/cpu.rs`](code:benches/cpu.rs) (`cargo bench --bench cpu`, `divan` library), which `cargo test` never runs.

## 5. Native against WebAssembly

`tests/wasm/*.mjs` (under Node.js, `just test-wasm`) run the **WebAssembly module**: `parity.mjs` replays the same requests as in native and compares the checksums of the screen, of the instruction count and of the stops; `player.mjs` and `speed.mjs` check the pacing of the `Player`;
`state.mjs`, `step.mjs`, `debug.mjs`, `flash.mjs`, `data.mjs` and `keymap.mjs` cover states, step by step, source code debugging, flash, external data and key mappings (parity with `keymap/` in Rust).

## 6. The site and the interface

`tests/web/*.mjs`: pure logic under Node.js (GDB console, selection, GIF, snapshots, value search, fault registers, instruction descriptions, launch), plus `locales.mjs`, which checks that **every translation key used exists** in both languages, and that no key is unused.
`web/tests/` uses `vitest` in a simulated DOM (no browser): the **HTML structure** of a component is recorded (`structure.test.ts`) so that the interface stays identical during a refactoring, and the logic of the command palette is tested; `just test-web` also runs `biome` on the TypeScript. `just typecheck-web` (`vue-tsc`) checks the types; `just build-docs` builds the whole site (VitePress, emulator, diagrams) and fails on a dead link.

## The commands

| Recipe | Content |
|---|---|
| `just ci` | version agreement, formatting, clippy, native tests, WebAssembly, interface types: **the quick sequence** before a change |
| `just check-all [corpus]` | everything: in addition, building everything, WebAssembly tests, emulator, documentation site, content of the npm packages |
| `just test`, `just test-wasm`, `just test-corpus` | the tests on their own |

## Continuous integration

The same recipes run on GitHub (`.github/workflows/`):

| When | What runs |
|---|---|
| a push on any branch | clippy |
| a pull request | clippy, formatting, version agreement (`just version-check`), all native, WebAssembly and web tests: what is needed to merge |
| a push on `main` | the same, plus the files of a release (`just release-files`) and the crates.io package, built without publishing anything |
| a published release | the same, then the binaries for each system, publication (crates.io, npm) and putting the site online |

A new push stops the checks still running for the same branch. The CI does not have the third-party corpus: these tests are
skipped there, as on a machine without `local/nwa`. The test with a real GDB runs there (`gdb-multiarch` is installed).

## What is not verified

There is no test **against a real calculator**: the fidelity of a system behavior (for example the order of the events of a long press, or the value of an information call) comes from recorded observations. **Time** is a model (one cycle per instruction): a speed comparison with the real
chip makes no sense. The graphical interface has no end-to-end test in a browser: they are too heavy for the suite.

## In the code

| Folder or file | Content |
|---|---|
| [`tests/cpu/generate_vectors.py`](code:tests/cpu/generate_vectors.py) | the batch generator for QEMU |
| [`tests/cpu_vectors.rs`](code:tests/cpu_vectors.rs), [`tests/cpu_independence.rs`](code:tests/cpu_independence.rs) | replay of the batches, independence of the processor |
| [`tests/golden/`](code:tests/golden/) | references: vectors, screens, linked images, transcripts (`.snap`) |
| [`tests/protocol_golden.rs`](code:tests/protocol_golden.rs), [`tests/gdb_golden.rs`](code:tests/gdb_golden.rs), [`tests/disasm_golden.rs`](code:tests/disasm_golden.rs), [`tests/error_texts_golden.rs`](code:tests/error_texts_golden.rs) | the transcripts |
| [`tests/apps/`](code:tests/apps/) | test apps in C, sources and `.nwa` |
| [`tests/support/mod.rs`](code:tests/support/mod.rs) | shared helpers |
| [`tests/session.rs`](code:tests/session.rs), [`tests/debugger.rs`](code:tests/debugger.rs), [`tests/gdb.rs`](code:tests/gdb.rs), [`tests/gdb_real.rs`](code:tests/gdb_real.rs) | session, debugger, GDB |
| [`tests/emulator_corpus.rs`](code:tests/emulator_corpus.rs), [`tests/link_corpus.rs`](code:tests/link_corpus.rs) | the third-party corpus |
| [`tests/wasm/`](code:tests/wasm/) | WebAssembly under Node.js |
| [`tests/web/`](code:tests/web/) | interface logic |
| [`justfile`](code:justfile) | `ci`, `check-all`, `test`, `test-wasm`, `test-corpus` |

## Why this stacking

An error in an `add` corrupts every program that uses it, and is barely visible on a screen: only an independent oracle (QEMU) catches it. An error in the linker shifts the whole app: only a comparison of the **linked image** reveals it. A **parity** error between native and WebAssembly cannot be seen in native. Each level catches what the others let through; none is enough on its own.

The **references** (`golden`) are versioned with the code: changing a behavior by changing the reference **without explaining it** is what review must refuse.

## To modify

- **A new instruction test**: a `cases_*` in [`generate_vectors.py`](code:tests/cpu/generate_vectors.py); run again with QEMU (`python3 tests/cpu/generate_vectors.py`), read the diff of the `.expected` files (it must show only the new cases).
- **A new test app**: a `.c` in [`tests/apps/src/`](code:tests/apps/src/) with the `CHECK` macro, `just build-test-apps`, and a case in [`emulator_apps.rs`](code:tests/emulator_apps.rs).
- **A reference that changes**: `just update-golden <folder>` (linked images and screens), or `INSTA_UPDATE=always cargo test --test <name>` (transcripts); then **check** that the difference is the intended one.
- **Before proposing a change**: `just ci`; before merging, `just check-all`.
