---
title: "A processor, seen by a programmer"
description: "Registers, instructions, program counter, flags, stack and function calls explained for someone who programs but has never looked at machine code."
---

# A processor, seen by a programmer

::: tip In short
A processor runs **one instruction at a time**, reading and changing a small number of **very fast slots** called registers. Everything your program does (loops, calls, calculations) comes down to this.
:::

## Registers: variables built into the processor

A **register** is a memory slot **inside** the processor. It is tiny (32 bits on a Cortex-M7), extremely fast, and it has a **fixed name**, not an address. The Cortex-M7 has 16 general-purpose ones:

| Register | Usual role |
|---|---|
| `r0` to `r12` | temporary variables, for computing |
| `sp` (`r13`) | the **stack pointer**: where the top of the call stack is |
| `lr` (`r14`) | the **link register**: where to return at the end of the current function |
| `pc` (`r15`) | the **program counter**: the address of the next instruction |

There is also a status register, `xpsr`, which holds **flags** (see below), and registers for floating-point numbers.

## An instruction: a very small order

A processor does not understand `x = a + b * 2`. It understands elementary orders, roughly **one operation per instruction**:

```text
ldr  r0, [r1]        @ r0 ← the value read from memory at the address held in r1
add  r0, r0, r2      @ r0 ← r0 + r2
str  r0, [r3]        @ write r0 to memory, at the address held in r3
cmp  r0, #10         @ compare r0 and 10 (the result goes into the flags)
bne  next            @ jump to "next" if the two were not equal
```

These lines are **assembly**: a readable way to write instructions. What the processor really reads is numbers: each instruction of this instruction set (called **Thumb-2**) fits in **2 or 4 bytes**, for example `0x4408` for `add r0, r1`. That is exactly what `.nwa` files contain: long sequences of these numbers.

## The program counter: the read loop

The processor endlessly repeats:

```mermaid
flowchart LR
  A["Read the instruction<br/>at address pc"] --> B["Recognize it<br/>(decode it)"]
  B --> C["Execute it"]
  C --> D["Advance pc<br/>(or change it if it is a jump)"]
  D --> A
```

`pc` moves by itself from one instruction to the next. An `if`, a loop or a function call are just instructions that **change `pc`**: a **jump**.

## Flags: the memory of a comparison

A comparison does not hand a value back to a variable: it **updates flags** in `xpsr`.

| Flag | It is 1 when… |
|---|---|
| `N` (negative) | the result is negative |
| `Z` (zero) | the result is zero |
| `C` (carry) | the operation produced a carry (or a borrow) |
| `V` (overflow) | the signed result overflowed |

A **conditional** jump (`beq`, `bne`, `blt`…) looks at these flags: `if (a == b)` becomes "compare `a` and `b`, then jump if `Z` is 1". If you know binary operations: these are exactly tests on bits of a 32-bit word.

## The stack and function calls

Calling a function means: **remember where to come back to**, then **jump** to the function. The `bl address` instruction ("branch with link") puts the return address in `lr`, then jumps. The called function ends with a jump to `lr`.

If the function calls another one, it must first **save** `lr` and the registers it is going to overwrite. It stores them on the **stack**: a zone of memory that grows toward low addresses, whose top is `sp`.

```mermaid
sequenceDiagram
  participant M as main
  participant F as f
  participant G as g
  M->>F: bl f (lr = return into main)
  F->>F: push {r4, lr} : save on the stack
  F->>G: bl g (lr = return into f)
  G-->>F: bx lr
  F->>F: pop {r4, pc} : restore, and jump to the return of f
  F-->>M: (pc = return into main)
```

Arguments are passed in `r0`–`r3` (further ones on the stack) and the result comes back in `r0`. This convention is called the **ABI**; the compiler, the libraries and the emulator must all respect it together.

## System calls: asking for a service

A program cannot draw on the screen or read the keyboard by itself: that belongs to the system. It **asks** for it with the `svc #N` instruction ("supervisor call"), where `N` is the number of the service. On the calculator, Epsilon handles the call; on Nwasabi, it is the [simulated kernel](../kernel/index.md). This is **the only boundary** between the app and the system, and that is why one can be emulated without the other.

## To remember

- A processor is registers, a `pc` and a "read, recognize, execute" loop.
- `if`, loops and calls are **jumps**; comparisons go through **flags**.
- An app is a sequence of instructions that only talks to the system through `svc`.

Next: [Memory and addresses](./memory.md).
