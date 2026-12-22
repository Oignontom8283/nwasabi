---
title: "Introduction to emulation"
description: "For someone who can program but has never touched an emulator: what it means to emulate a processor, what a compiled program contains, and how Nwasabi goes about it. Four pages to read in order."
---

# Introduction to emulation

::: tip In short
A compiled program is a **sequence of numbers** that a processor knows how to read. **Emulating** means writing another program that reads those same numbers and does exactly what the real processor would do. Nothing magic: one big loop and a lot of special cases.
:::

These four pages are for someone who **knows how to program**: variables, functions, pointers, bit operations, `if` and loops. They do not require you to know what a register is, what a linker does, or why people say "Thumb-2". The rest of the "How it works" section assumes this vocabulary; here, we build it.

| Page | Question it answers |
|---|---|
| [A processor, seen by a programmer](./processor.md) | What does a processor do, concretely? What is a register, an instruction, a jump? |
| [Memory and addresses](./memory.md) | What is an address? Why does memory have "zones"? What is byte order? |
| [From source code to a running program](./from-source-to-program.md) | What does a `.nwa` contain? Why does it have to be "linked" before it runs? |
| [Emulating: the loop and its pitfalls](./emulating.md) | How do you write an emulator? What makes it hard, and what does Nwasabi choose? |

## The context in three lines

- A **NumWorks** calculator runs a system, **Epsilon**, and can install **external apps**: `.nwa` files, written in C, C++ or Rust.
- Its processor is an **ARM Cortex-M7**, from the same family as many microcontrollers.
- **Nwasabi** runs these apps **without the calculator and without Epsilon**, in a browser or on the command line.

Once you have read these pages, the [overview](../index.md) of the section should read easily.
