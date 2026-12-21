---
title: "Compatibility and limits"
description: "What Nwasabi reproduces from the NumWorks calculator and what it does not: processor, system, timing, peripherals, exceptions."
---

# Compatibility and limits

What the emulator reproduces, and what it does not. The goal is that a well-written app behaves the same here and on the
calculator; it is not a reproduction of the chip, and you should keep the differences below in mind.

## What is reproduced

- **The processor**: a Cortex-M7 (Thumb-2 instruction set, ARMv7E-M), with memory accesses, flags, `it` blocks, divisions, long
  multiplications, **the whole DSP extension** (parallel arithmetic on eight and sixteen bits, saturations, dual
  multiplies, `usad8`…), bit fields and the FPv5 floating-point unit (D0 to D15).
- **The system calls seen by the app**: screen, keyboard, time, randomness, brightness, external data, heap, text output
  ([the list](./system-calls.md)).
- **The memory map**: external flash, SRAM, memory reserved for the kernel, headers and system structures read by some
  apps ([Models and memory](./models-and-memory.md)).
- **The calculator's file system**: the 42 KiB buffer where Python scripts and app files live, with the same format.
- **Faults**: a memory access fault, an undefined instruction or an unaligned access stops the app, and the processor's
  fault registers are filled in as on the chip.
- **Determinism**: with the same inputs (keys and time), execution is identical every time. This is what makes
  [going back in time](../guide/debug-in-emulator.md#going-back-in-time) possible.

## What is not

### The system

The calculator's operating system (Epsilon) **is not emulated**: it is not provided, and its calls are replaced by functions
written for Nwasabi. Consequences:

- system functions that the EADK does not expose are not available;
- apps that read the system's memory (versions, identifiers, header positions) see plausible values, which are not those of
  a specific device;
- exam mode hides external apps and prevents them from being launched; only this effect is reproduced.

### The processor

- **Execution time** is a simple model: one cycle per instruction. There is no cache, no flash access time and no
  pipeline. An app that is sensitive to real speed (wait loops timed by instruction count) will not behave exactly as on the
  chip. The displayed speed can be the model's (192 or 540 MHz), a chosen frequency, or the maximum the computer allows.
- **No exceptions usable by the app**: a fault stops execution instead of calling a handler; only the fault registers are
  filled in. There are no hardware interrupts.
- **No STM32 peripherals** (clocks, DMA, communication buses…): the app does not see them.
- **No MPU**: access rights are limited to those of the memory map (flash readable and executable, kernel memory
  inaccessible).
- **The instruction set** is that of ARMv7E-M with FPv5-D16. It was checked in two ways: the encoding space (both the 16-bit
  and the 32-bit ones) was walked through and compared with independent disassemblers, and hundreds of test programs (all
  instruction families, including the DSP extension and floating point) were run by QEMU, and their results
  are compared byte for byte with those of Nwasabi. An instruction that does not exist on a Cortex-M7 (coprocessor
  instructions, NEON vector computation, registers D16 to D31, ARMv8-A instructions) stops the app with an undefined
  instruction, as on the chip, except that the fault register does not give the exact cause (coprocessor absent).

### The screen, the keyboard

- The screen is 320 × 240 pixels; the backlight is only a darkening of the image (adjustable or can be turned off), not a
  brightness measurement.
- The keyboard is the calculator's: the computer's keys are linked by an editable [key mapping](./formats/nmk.md).
  The mapping's touch gestures (swipes, two fingers) are translated into key presses.

## Models and firmwares

Three models (N0110, N0115, N0120) and two firmware layouts: a "24" (the devices that were measured, the one that apps written
with certain libraries assume) and "26.4.0" (the recent official system). A model or version that is not in this list is not
reproduced. Details: [Models and memory](./models-and-memory.md).

## If something differs from the real calculator

This is a useful case to report: first look at the reported fault and at the system call log to see whether the app asks for
something the emulator does not reproduce (a system call, an instruction, a memory area). The limits above are the known
ones; a difference that is not listed there is probably a defect of the emulator.
