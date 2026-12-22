---
title: "Memory and addresses"
description: "Addresses, pointers, byte order, memory zones with permissions, flash and RAM, peripherals: the memory model an emulator has to reproduce."
---

# Memory and addresses

::: tip In short
For the processor, memory is a **huge array of bytes** numbered from 0 to 4,294,967,295 (2³² − 1). A **pointer** is nothing more than an integer used as an index into this array. But most of the slots do not exist, and the ones that do not all have the same permissions.
:::

## An array of bytes, a pointer is an index

On a 32-bit processor, an **address** is a 32-bit number. Reading `*p` (in C) amounts to: "read the value at the index held in `p`". What you learned about pointers remains exactly true, with no wrapping.

## Zones: not all of the space is memory

The 4 GiB of addresses are not all working memory. The manufacturer places **zones** in it:

```mermaid
flowchart TB
  subgraph espace["32-bit address space (NumWorks Cortex-M7)"]
    direction TB
    a["0x0800_0000 : internal flash (bootloader)"]
    b["0x2000_0000 : SRAM — the RAM, read and write"]
    c["0x9000_0000 : external flash, 8 MiB<br/>the system, then the apps"]
    d["0xE000_E000 : core registers (SCB…)"]
    e["the rest : nothing at all"]
  end
```

Each zone has its **permissions**: read, write, execute.

| Zone | Read | Write | Execute |
|---|---|---|---|
| flash | yes | no (by the program) | yes |
| RAM | yes | yes | yes |
| memory reserved for the system | no | no | no |
| address with no zone | no | no | no |

Accessing an address **with no zone**, or **without the required permission**, is a **fault**: the processor stops (on the real device, it jumps to an exception handler; Nwasabi stops the app and says so). This is the famous "segmentation fault".

## Flash and RAM

- **Flash** keeps its content without power: this is where the program is **installed** (its code and constants).
- **RAM** is erased when the power goes off: this is where variables, the stack and the heap live.

An initialized global variable (`int x = 5;`) therefore has **two** existences: its starting value in flash, and its slot in RAM. At startup, a small routine **copies** flash to RAM: this is what `_start` does ([EADK runtime](../linking/runtime.md)).

## Byte order

A 32-bit integer takes up **4** consecutive bytes. In which order? The Cortex-M7 is **little-endian**: the **least** significant byte is at the **lowest** address.

| Address | `0x2000_0000` | `0x2000_0001` | `0x2000_0002` | `0x2000_0003` |
|---|---|---|---|---|
| Content of `0x12345678` | `78` | `56` | `34` | `12` |

This is a detail that causes silent errors when neglected, and it is everywhere in Nwasabi (file formats, buffers, JSON).

## Peripherals are addresses too

On a real microcontroller, writing to certain addresses does not change memory: it **drives a peripheral** (turn on an LED, start a timer). NumWorks apps do not touch them: they go through `svc`. Nwasabi therefore has **no peripheral** to emulate, apart from a few core fault registers ([Device](../memory/device.md#fault-registers)).

## To remember

- A pointer is an index into a 4 GiB array of bytes.
- Only a few zones exist, each with its permissions; going outside them is a fault.
- Flash keeps the program, RAM keeps its variables; at startup, one is copied into the other.
- Integers are stored **little end first**.

Next: [From source code to a running program](./from-source-to-program.md).
