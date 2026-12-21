---
title: "Debugging in the emulator"
description: "Breakpoints, watchpoints, step by step, call stack, source code, going back in time, a GDB-style console, profile and fault registers in the Nwasabi emulator."
---

# Debugging in the emulator

Nwasabi emulates the **processor** (a Cortex-M7), not the whole calculator: the system (Epsilon), the peripherals and the access
times of the real chip are replaced by simplified versions (see [Compatibility](../reference/compatibility.md)). You
therefore debug your code against this simulated system. This page describes what the emulation core can do; the same features are
offered by the web page, by the [session protocol](../reference/session-protocol.md) and by [GDB](./debug-c-cpp-rust.md#gdb). To debug a C, C++ or Rust project, see [Debugging a C, C++ or Rust project](./debug-c-cpp-rust.md).

## Breakpoints

A breakpoint is an instruction address: execution stops **before** running it. It can carry a **condition**
comparing a register with an unsigned value: `==`, `!=`, `<`, `<=`, `>`, `>=` or `&` (at least one bit in common), for example
`r0 == 5`. A disabled breakpoint is kept but has no effect.

As soon as a breakpoint exists, emulation advances instruction by instruction instead of running in large slices: it is slower.

## Watchpoints

A watchpoint watches a range of bytes for reads, writes or both, and records for each instruction
that touches it: the last address reached, the value and the number of accesses. It answers "who modifies this
variable?". With the interrupt option, execution stops just **after** the first access.

## Step by step

- **step**: one instruction;
- **step over**: like step, but a call (`bl`, `blx`) is run entirely;
- **step out**: until the current function returns.

## Call stack

With debug information (app built with `-g`), the stack is **exact**: Nwasabi reads the call tables
(`.debug_frame`, CFI) which say, for each address, where the function stored its return address and how to find the caller's
frame. Each frame gives its function, its line, its parameters and its variables.

Without them (or in code they do not describe, such as a library built without `-g`), the Thumb instruction set
does not chain stack frames: the stack is then **estimated**. Nwasabi looks in the stack for plausible return addresses
(those that follow a `bl` or a `blx` in the app's code); an old address left in the stack can slip in. Estimated
frames are flagged as such.

## Function names

They come from the debug information if there is any, otherwise from the symbols of the `.nwa` file (see
[Writing an app](./write-an-app.md)); without them, only addresses are known.

## Debugging source code

When the app is built with `-g`, its `.nwa` contains DWARF debug information (versions 2 to 5): Nwasabi draws from it the
**source lines**, the **functions**, the **variables** (parameters, locals, globals, nested blocks), the
**types** (integers, floats, characters, booleans, pointers, structures, unions, arrays, enumerations, `typedef`, bit
fields) and the **call tables**. They are read again at each load, with the final addresses of the linked app.

**The source text** is not in the `.nwa`: it only contains file names and line numbers. The web page
asks for the files (picker or drag and drop, matched by name) and keeps them for the app. With the local server
(`nwasabi --nwa game.nwa --src folder/`), it reads them itself from that folder, at each load: the text follows your
changes. The server only serves files from that folder, chosen by the end of their path; it never reads a path
that it is given.

What you can do:

- **breakpoints by line** (`file:line`, or `line`): a line with no code lands on the next one that has code; **by function**,
  the stop happens after the prologue;
- **line stepping**: *step into* (enters the called function if it has lines, otherwise runs it), *step over* (runs
  calls entirely) and *step out* (until return into the calling function, taking recursion into account);
- **expressions** with C syntax, evaluated in the chosen stack frame: variables, `a.b`, `p->b`, `t[2][3]`, `*p`, `&x`,
  enumeration constants, registers (`$r0`, `$sp`), arithmetic and bits, comparisons, `?:`, conversions (`(char)n`, `(Point *)p`),
  `sizeof`, assignments (`x = 5`, `n += 2`, `i++`) and **calls to the app's functions** (`fib(6)`, `rect.area()`): see
  [Debugging C, C++ and Rust](./debug-c-cpp-rust.md#expressions);
- **values** read according to their type: expandable structures and arrays, `char *` strings, enumerations by name, pointers
  that you expand to see what they point to;
- **modification** of a variable or a field in memory (`set var x = 5`, or a double click on its value);
- **watching a variable**: the watchpoint is set at the object's address, with its size;
- **types**: `ptype` describes a structure (fields, positions, size) or an enumeration, `whatis` gives the type of an expression.

The limits are those of the compiled code: with `-O2`, a variable can live in a register for a moment and then disappear
(`<optimized out>`), an "inline" function no longer has its own frame, and lines jump around. To follow a program step by step, build
the part you care about with `-O0 -g`.

Debugging works for **C**, **C++** (namespaces, classes, virtual functions, references, templates) and **Rust**
(enumerations with data, methods, slices); the function names of these two languages are shown in their readable form. See
[Debugging C, C++ and Rust](./debug-c-cpp-rust.md).

## Profile

The profile regularly samples the current instruction; the functions and addresses that come up most often are those where
the app spends its time. An app that waits (screen, keyboard) runs too few instructions to be profiled.

## System call log

Each call to the simulated system is noted: number, registers r0 to r3 on entry, return value, address of the call. The log
keeps the last 2000 calls. See [System calls](../reference/system-calls.md).

## Going back in time

Emulation is deterministic: the same start always gives the same sequence. When history is started, the emulator keeps regular
**restore points** (processor, RAM, screen) and records the keys pressed and the time that passes. Going back means restoring
the previous restore point and then replaying up to the wanted place: the result is exactly the state at that time. If you then move
forward, the history continues from that place.

Operations: step back, resume backwards (to the previous breakpoint or watchpoint, or to the start), jump to a moment.

The history covers a few tens of millions of instructions. **Modifying memory or registers by hand resets it
to zero**, because what has not been recorded cannot be replayed; the same happens if the app writes to the
calculator's files.

## Console commands

The actions above have GDB-inspired commands in the page's console.

| Command | Effect |
|---|---|
| `break main`, `b 0x90570398`, `break main if r0 == 5` | breakpoint, optionally conditional |
| `delete [address]`, `info breakpoints` | remove (all, without an argument), list |
| `watch 0x20020000 8`, `rwatch`, `awatch` | watch for writes, for reads, or both |
| `info watchpoints`, `unwatch 3` | list, remove |
| `continue`, `pause` | resume, interrupt |
| `stepi [n]`, `nexti [n]`, `finish` | one instruction, without entering calls, until return |
| `info registers [reg]`, `print $r0 + 4`, `set $r1 = 0x10` | registers, expressions |
| `x/NFU address` | read memory: N elements, format (`x d u o t c a s i`), size (`b h w g`) |
| `x/5i main`, `disassemble main 8` | disassemble |
| `backtrace`, `info symbol 0x…` | call stack, function name |

An address can be a number, a register (`$sp`, `$pc`…) or a function name, with `+N` or `-N` (`main+8`).

With the source debug information, GDB's commands on lines and variables are added:

| Command | Effect |
|---|---|
| `break file:line`, `break 42`, `break function` | breakpoint on a line, or after the prologue of a function |
| `list [line\|function\|file:line]` | show the source code around the current line (files are given in the Source view) |
| `step`, `next`, `finish` | advance one line entering calls, without entering them, until the function returns |
| `print expr`, `p expr` | value of a C expression (`shape->flags[1]`, `*p`, `n + 1`) |
| `ptype expr\|type`, `whatis expr` | describe a type, give the type of an expression |
| `set var x = 5` | modify a variable |
| `info locals`, `info args`, `info frame`, `info source`, `info line [n]`, `info variables [name]` | local variables, arguments, frame, files, addresses of a line, global variables |
| `frame [n]`, `up`, `down` | choose a stack frame: `print` and `info locals` follow it |
| `backtrace`, `watch variable` | stack with functions, lines and arguments; watch a variable's address |

Without this information, `step` and `next` remain instruction steps, like `stepi` and `nexti`.

## Fault registers

When an app does something forbidden (reading an address that does not exist, running an undefined instruction…), it
**stops** and the cause (in plain words), the faulting instruction and the registers are reported.

Nwasabi does not run an exception handler, but it fills in, as the real processor would, the fault registers of the
System Control Block (SCB), readable at their usual address:

| Register | Address | Content |
|---|---|---|
| `CPUID` | `0xE000ED00` | processor identifier (Cortex-M7) |
| `ICSR` | `0xE000ED04` | active exception (3: HardFault) |
| `CFSR` | `0xE000ED28` | cause of the fault (memory access, undefined instruction, invalid state, unaligned access) |
| `HFSR` | `0xE000ED2C` | fault "escalated" to HardFault |
| `DFSR` | `0xE000ED30` | debug event (`bkpt`) |
| `MMFAR` | `0xE000ED34` | address of a forbidden access |
| `BFAR` | `0xE000ED38` | address of an access to nonexistent memory |

The registers are read-only for the app; restarting the app resets them to zero. A debugger attached through GDB reads them like those of a
real board, after a crash.

## Limits

- **The system is simulated**: no STM32 peripherals, no boot, no cache, no flash access times.
- **No exception handlers**: a fault stops the app; only the fault registers are filled in.
- **Optimized code is hard to debug**: optimized-out variables, lines that jump, inline functions (build with `-O0 -g` to
  follow a program).
- **Without `-g`**, the call stack is estimated and there are no lines or variables, only the file's symbols.
- **The sources are not in the `.nwa`**: you have to give them to the page.
- **The history is bounded** and starts again from zero when you modify memory or registers by hand.
