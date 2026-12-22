---
title: "Writing an app for the emulator"
description: "Build a NumWorks app (.nwa) in C, C++ or Rust that runs in Nwasabi: entry points, compiler flags, system calls and limits of the simulated system."
---

# Writing an app that works in the emulator

A NumWorks external app is a C (or C++, Rust…) program compiled for a Cortex-M7 and linked with NumWorks' tool
(`nwlink`), which produces a **`.nwa`** file. Nwasabi reads this file, does the linking the way the calculator's system would,
installs the app in "flash" and runs it. This page sums up what matters if you want it to run
here **and** on the real device.

## The build chain

1. Compile the sources for Cortex-M7 (`arm-none-eabi-gcc -mcpu=cortex-m7 -mthumb`, with the single-precision floating-point unit if
   needed), without a hosted standard library.
2. Link with `nwlink` to get the `.nwa`.

The repository's test apps (`tests/apps/`) are small complete examples, with their `just build-test-apps` recipe.

## What the app can call

The functions of the **EADK** (the external apps library) are system calls: the emulator recognizes them by their
name, as the official linking would. These are provided: the screen (`eadk_display_push_rect`, `…_push_rect_uniform`,
`…_pull_rect`, `…_wait_for_vblank`), the keyboard (`eadk_keyboard_scan`, `eadk_keyboard_pop_state`,
`eadk_event_get`), time (`eadk_timing_millis`, `eadk_timing_msleep`, `eadk_timing_usleep`), randomness (`eadk_random`), the
backlight (`eadk_backlight_brightness`, `eadk_backlight_set_brightness`) and external data (`eadk_external_data`,
`eadk_external_data_size`). The table of numbers is in [System calls](../reference/system-calls.md).

Unknown system calls stop the app with an explicit fault (the `strict_svc` setting).

## Constraints to know about

- **Screen**: 320 × 240 pixels in 16 bits (RGB565). Nothing appears until the app has pushed pixels;
  `eadk_display_wait_for_vblank` returns once per frame (60 frames per second).
- **Time**: by default, the emulator keeps a deterministic *virtual* time (see [Compatibility](../reference/compatibility.md)):
  an app that sleeps (`eadk_timing_msleep`) does not make the computer wait.
- **Memory**: the RAM available to the app, the stack and the heap come from the emulated model. The `usage` session command gives
  their occupation (stack and heap, with the highest values reached). See [Models and memory](../reference/models-and-memory.md).
- **Exclusive accesses**: on the real calculator, `ldrex` and `strex` on RAM cause a fault (RAM is declared there as
  shareable and there is no global monitor). The emulator reproduces this behavior: an app that uses them crashes
  here as it does there. On flash, they are accepted.
- **Floating point**: single precision is fully handled; double precision (D0 to D15) is handled for the common operations.
  See the [limits](../reference/compatibility.md#the-processor).
- **Text output**: `printf` to standard output is possible; the text appears in the emulator's output (and on standard output with the command line).

## Building for debugging

For C++ or Rust, and for expressions, see [Debugging C, C++ and Rust](./debug-c-cpp-rust.md).

- **`-g`**: the compiler writes the debug information into the `.nwa` (source lines, variables, types, call tables).
  Nwasabi reads it: breakpoints by line, exact stack, variables, expressions (see
  [Debugging source code](./debug-in-emulator.md#debugging-source-code)). It does not change the generated code or the file flashed
  to the calculator: it is not in the image.
- **`-O0`** for the part you follow step by step: with `-O2`, variables live in registers, disappear, and functions
  are merged into their caller.
- **`-fdebug-prefix-map=$(pwd)=.`** rewrites the build folder in the source paths: the file does not contain the path of
  your machine, and it is identical from one machine to another.
- Do not remove the symbols or the debug information (`strip`) while you are debugging: without symbols, only
  addresses are shown.

For **GDB**, `nwasabi-cli link game.nwa --elf game.elf` writes the linked app in ELF format, with the final addresses:
see [Using GDB](./debug-c-cpp-rust.md#gdb).

## When the app crashes

The emulator stops on the first fault and explains which one: access to an address that does not exist (null or corrupted pointer),
undefined instruction (jump into data), unaligned access with an instruction that forbids it, unknown system call… It
gives the faulting instruction and fills in the Cortex-M7 fault registers, which GDB reads as on a real board:
[Debugging in the emulator](./debug-in-emulator.md#fault-registers).
