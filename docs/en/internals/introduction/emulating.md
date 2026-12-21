---
title: "Emulating: the loop and its pitfalls"
description: "How a processor emulator is written: the read-decode-execute loop, its difficulties (accuracy, time, determinism), and Nwasabi's choices."
---

# Emulating: the loop and its pitfalls

::: tip In short
A processor emulator is a program that **holds the state** of the processor (its registers, its memory) in variables, and that, for each instruction, **applies by hand** what the real processor would do. The difficulty is not the idea, it is exactness.
:::

## The idea: a giant `match`

The processor's state fits in a few structures:

```rust
struct Cpu { r: [u32; 13], sp: u32, lr: u32, pc: u32, xpsr: u32 /* … */ }
// memory: an array of bytes (in reality split into zones)
```

And the loop, in its minimal version:

```rust
loop {
    let word = memory.read16(cpu.pc);          // read the instruction
    let instr = decode(word);                  // recognize it
    cpu.pc += 2;                               // advance
    match instr {
        Add { rd, rn, rm } => cpu.r[rd] = cpu.r[rn].wrapping_add(cpu.r[rm]),
        Ldr { rt, address } => cpu.r[rt] = memory.read32(address),
        BranchIfNotEqual { target } => if !cpu.z() { cpu.pc = target },
        // … a few hundred cases
    }
}
```

This is exactly the structure of Nwasabi ([Decoding](../processor/decoding.md), [Execution](../processor/execution.md)). Most of the work is **not forgetting anything**: each instruction has side effects on the flags, edge cases (overflow, shifts, saturation), and fault conditions.

## Why it is harder than it looks

| Pitfall | Example | What Nwasabi does |
|---|---|---|
| **Bit-for-bit exactness** | an `add` updates `N Z C V` in a precise way; a 32-bit shift does not do what `<<` does in Rust | tests against **QEMU**, a reference emulator, on thousands of cases ([Verification](../verification/index.md)) |
| **Time** | the app asks "what time is it?": how fast are we running? | a **virtual time** that advances with instructions, so it is reproducible ([Kernel](../kernel/index.md#time)) |
| **Non-determinism** | if the result depends on real time, a bug cannot be replayed | the core has **no clock** and no input or output: the host gives it everything |
| **Speed** | decoding every time is expensive | a **cache of instructions** already recognized ([Decoding](../processor/decoding.md)) |
| **The surrounding system** | an app expects headers, a screen, a keyboard | a **simulated kernel** and a "set" built in memory ([Device](../memory/device.md)) |
| **Faults** | an access outside memory, an unknown instruction | we **stop** and explain, instead of carrying on wrongly |

## Emulating the processor, not the machine

There are two main ways to do it:

```mermaid
flowchart LR
  subgraph A["Emulating the complete machine"]
    a1["official firmware"] --> a2["emulated processor"] --> a3["emulated peripherals<br/>screen, keyboard, flash…"]
  end
  subgraph B["Emulating the app alone (Nwasabi)"]
    b1["app"] --> b2["emulated processor"] --> b3["simulated kernel<br/>(answers svc)"]
  end
```

The first (QEMU in machine mode) is **faithful** but heavy, and requires the manufacturer's firmware. The second is **light**, depends on no official code, and is enough as long as the app only talks to the system through `svc`. This is Nwasabi's choice, and it explains its limits: no interrupts, no preemption, no peripherals ([Compatibility and limits](../../reference/compatibility.md)).

## The host and the guest

The **guest** is what is emulated (the app) and the **host** is what emulates it (Nwasabi, in a browser or a terminal). The guest does not know it is emulated; the host supplies everything the guest thinks comes from the hardware. In Nwasabi, the boundary is very clear:

```mermaid
flowchart LR
  subgraph invite["Guest"]
    app["app .nwa<br/>(Thumb-2 instructions)"]
  end
  subgraph coeur["Nwasabi core"]
    cpu["Cpu"] --- mem["Memory"]
    cpu --- kern["Kernel"]
  end
  subgraph hote["Host"]
    h["web page, server,<br/>command line"]
  end
  app --> cpu
  kern <-->|"screen, keys, time"| h
```

## And now?

You have the vocabulary. Go back to the [overview](../index.md): each box there points to a page that details what you have just seen.

| If you want to… | Start with… |
|---|---|
| understand the processor | [The processor](../processor/index.md) |
| understand how an app is placed in memory | [Linking](../linking/index.md) |
| understand what the app sees of the system | [The simulated kernel](../kernel/index.md) |
| understand the debugger | [Debugging](../debugging/index.md) |
