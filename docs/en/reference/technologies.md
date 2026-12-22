---
title: "Supported technologies"
description: "Languages, compilers, instruction set, debug information, tools, file formats and platforms that Nwasabi supports or does not support."
---

# Supported technologies

What Nwasabi understands and what it does not. The "tested" entries were tried from end to end; the rest is what the
format or the instruction set allows, without any particular test.

## Languages and compilers

| | Status | Notes |
|---|---|---|
| **C** | tested | GCC 14.2 (`arm-none-eabi-gcc`), C11; DWARF 5 |
| **C++** | tested | GCC 14.2 (`arm-none-eabi-g++`), C++14; without exceptions, without RTTI, without global objects with constructors |
| **Rust** | tested | `rustc` 1.96, target `thumbv7em-none-eabihf`, `no_std`; DWARF 4 |
| **Assembly** | supported | any ARM Thumb-2 ELF object file can be linked |
| Other languages (Zig, Go, Nim…) | not tested | possible if they produce ARM Thumb-2 ELF objects for a Cortex-M7 |
| Clang / LLVM | not tested | |
| MicroPython, Lua | exist as apps (`.nwa`) | they are C programs, run like the others |

The linking chain is NumWorks's: the app is a relocatable ELF object (`-Wl,--relocatable`), which Nwasabi links in place of the
calculator's system ([Writing an app](../guide/write-an-app.md)).

## Processor

| | Status |
|---|---|
| Thumb-2, full ARMv7E-M (Cortex-M7) | supported; checked against QEMU and by walking through all encodings |
| DSP extension (parallel arithmetic, saturations, dual multiplies) | supported |
| FPv5 floating point, single and double precision (D0 to D15), half precision, fixed point | supported |
| Coprocessor instructions, NEON, registers D16 to D31 | no: they do not exist on a Cortex-M7 (undefined instruction) |
| ARM instruction set (non-Thumb), ARMv8-A | no |
| Exceptions, interrupts, handlers, SysTick, MPU | no (see [Compatibility](./compatibility.md)) |
| Cache, pipeline, flash access time | no: one cycle per instruction |

## Debug information

| | Status |
|---|---|
| DWARF 2 to 5: lines, functions, variables, types, nested blocks | supported |
| `.debug_frame` call tables (exact stack) | supported |
| Location lists (variables that change register) | supported |
| C: structs, unions, arrays, enumerations, bit fields, function pointers | supported |
| C++: namespaces, classes, inheritance, virtual functions, references, templates, overloads, static members | supported |
| Rust: structs, enums with data, slices, methods, traits | supported |
| Readable names: C++ (Itanium), Rust (legacy and v0) | supported |
| `.eh_frame`, ARM exception tables (`.ARM.exidx`) | no: the stack is estimated without `.debug_frame` |
| Compressed debug sections, split DWARF (`.dwo`, `.dwp`), external debug files | no |
| Optimized code (`-O1` to `-O3`) | partial: see [Debugging C, C++ and Rust](../guide/debug-c-cpp-rust.md#what-does-not-work-yet) |

## Tools

| | Status |
|---|---|
| GDB, `gdb-multiarch`, `arm-none-eabi-gdb` (Remote Serial protocol, exported ELF) | tested with GDB 17 in C, C++ and Rust |
| LLDB, VS Code (extension that drives GDB) | not tested |
| Line breakpoints, step by line, variables, expressions, function calls | supported |
| Debugging by going back in time (`reverse-stepi`, `reverse-continue`) | supported |
| Watchpoints | supported (hardware, based on memory) |
| Several threads of execution, processes | no: one app, one thread |

## Files

| | Format |
|---|---|
| App | `.nwa` (relocatable ELF object) |
| Key mapping, calculator files, auxiliary flash data, state, recording | `.nmk`, `.nfs`, `.nfd`, `.nds`, `.nrp`: [File formats](./formats/index.md) |
| Linked app for GDB | executable ELF (`nwasabi-cli link --elf`) |

## Platforms

| | Status |
|---|---|
| Server and command line: Linux, macOS, Windows | release binaries (Linux x86_64 and ARM64, Windows x86_64 and ARM64, macOS Intel and Apple Silicon), or `cargo install nwasabi` (Rust 2024; Node.js and the `wasm32-unknown-unknown` target to build the interface) |
| Browser | WebAssembly with SIMD and bulk memory operations: Chrome or Edge 91+, Firefox 89+, Safari 16.4+ |
| Calculators | N0110, N0115, N0120 |
| Firmware | layouts `24` (measured devices) and `26.4.0` |

As for **operating systems**, only Linux (under WSL) was used for this project's tests; the code does not depend on any
system.
