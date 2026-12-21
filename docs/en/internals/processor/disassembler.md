---
title: "Disassembler"
description: "Nwasabi's Thumb-2 disassembler: unified syntax, IT block tracking, branch targets and use by the code views and GDB."
---

# Disassembler

`disasm.rs` turns the instructions that the decoder recognizes into text, in ARM's **unified syntax** (`adds r0, r1, #4`, `ldr.w r2, [r3, #8]`). It depends only on the decoder: it reads memory through a function that returns halfwords, so it works on the emulated memory as well as on a buffer.

`cpu::disassemble` returns `Line` values:

| Field | Content |
|---|---|
| `address`, `size` | address of the instruction, 2 or 4 bytes |
| `halfwords` | the halfwords of the instruction (the second is 0 for a 16-bit instruction) |
| `mnemonic`, `operands` | the text, split so that an interface can color the two |
| `target` | target of a branch, or address of a word read relative to `pc` (`ldr r0, [pc, #…]`) |

`it` blocks are tracked along a sequence of instructions: the instructions they make conditional take their **suffix** (`addeq`, `movne`). An instruction outside the decoder's reach appears as `.hword` or `.word` with its bytes.

It serves the **Code** view of the page, the `disasm` command of the [session](../debugging/session.md), the console's `x/Ni` and `disassemble`, and the estimated stack (recognizing the instruction that precedes a return address: `bl` or `blx`).

## In the code

| Where | What |
|---|---|
| [`disassemble`](code:src/cpu/disasm.rs#disassemble) | the entry point: an address range → [`Line`](code:src/cpu/disasm.rs#Line) values |
| [`decode16`](code:src/cpu/decode.rs#decode16), [`decode32`](code:src/cpu/decode.rs#decode32) | the reused decoding |
| [`disasm` command](code:src/session/observation.rs#disasm) | the JSON command |

## Why reuse the decoder

An independent disassembler would drift away from the processor: an instruction executed one way and displayed another. Here, **an instruction we cannot display is an instruction we cannot execute**, and conversely: both lists are those of `Instr`.

## To modify

Adding a variant to `Instr` forces the compiler to ask for a case in the `match` of `disasm.rs` (the `match` statements are exhaustive, with no `_ =>` on `Instr`). The syntax follows ARM's (**unified**: `adds`, `ldr.w`, conditional suffixes of `it` blocks).
