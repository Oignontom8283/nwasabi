---
title: "Decoding and instruction cache"
description: "How Thumb and Thumb-2 halfwords become Instr values, how the direct-mapped cache works and when it is flushed."
---

# Decoding and instruction cache

::: tip In short
Recognizing an instruction costs more than executing it. Nwasabi therefore keeps a **notebook** of the instructions it has already recognized, and **throws it away entirely** as soon as code may have changed.
:::


## At most two halfwords

A Thumb-2 instruction is 16 or 32 bits long. The first halfword `hw1` tells which: it is **32 bits** if `hw1 >> 11 >= 0b11101` (the first five bits are `11101`, `11110` or `11111`), otherwise 16 bits. `cpu::decode16(hw1)` and `cpu::decode32(hw1, hw2)` return `Option<Instr>`: `None` for an unrecognized encoding, which `step` turns into `Stop::Unimplemented { pc, halfword }`.

Separating decoding from execution (`decode.rs` / `exec.rs`) has three advantages: the decoder can be tested alone, the disassembler reuses it ([see below](./disassembler.md)), and the result can be **remembered**.

## The representation: `Instr`

`Instr` (`instr.rs`) is a `Copy` `enum` whose variants group instructions by family rather than by encoding. The families:

| Family | Variants |
|---|---|
| data processing | `Dp { op, rd, rn, rhs, flags }` (`and eor sub rsb add adc sbc orr orn bic mov mvn tst teq cmp cmn`), `Shift`, `Movw`, `Movt`, `AddSubImm12`, `Adr` |
| multiplication and division | `Mul`, `Mla`, `Mls`, `MulLong`, `Umaal`, `Div`, `Smul16`, `Smmul`, `Smulw`, `Smlalxy`, `Dual16`, `Dual16Long`, `Usad8` |
| DSP | `Saturating`, `Sat`, `Sat16`, `Parallel` (`s/q/sh/u/uq/uh` × `add16 asx sax sub16 add8 sub8`), `Sel`, `Pkh`, `Extend` (`sxtb uxth sxtab16`…), `Rev`, `Rbit`, `Clz`, `Bfi`, `Bfx` |
| branches | `B`, `BCond`, `Bl`, `Bx`, `Blx`, `Cbz`, `TableBranch` |
| memory | `Load`, `Store` (size `Byte/Half/Word`, sign, addressing `Imm/Reg/Literal`, `Offset/PreIndex/PostIndex`), `Ldrd`, `Strd`, `Ldm`, `Stm`, `Exclusive` |
| state and system | `It`, `Nop`, `Wfi`, `Wfe`, `Svc`, `Bkpt`, `Udf`, `Mrs`, `Msr`, `Cps`, `Barrier` (`dmb dsb isb`), `Clrex` |
| floating point | `Fp(FpInstr)` |

The second operand of a data-processing instruction is an `Rhs`: a constant (`Imm { value, carry }`, where the `carry` field is the carry produced by the `ThumbExpandImm` encoding, `None` if it does not change it) or a shifted register (`Reg { rm, kind, amount }`). `FlagMode` says whether the instruction updates the flags: `Always` (32-bit form with `S`, `cmp`, `tst`…), `Never`, or `OutsideIt`: 16-bit forms such as `adds r0, r1, r2` change the flags **only outside** an `IT` block.

The small shared arithmetic functions are in `alu.rs`: `add_with_carry`, `shift_with_carry`, `decode_imm_shift`, `thumb_expand_imm` (the encoding of 12-bit modified constants), `sign_extend`, `signed_saturate`, `unsigned_saturate`.

## The cache: `DecodeCache`

Decoding costs more than executing, and a program keeps going over the same instructions. `cache.rs` keeps, for an address, the decoded `Instr` and its size.

- **Direct mapping**: 4096 slots (`SLOTS`), indexed by `(address >> 1) & 4095`; an instruction is 2 or 4 bytes long, so 4096 slots cover 8 KiB of code without conflict. A slot keeps the full address to detect a conflict.
- An **epoch** (`Bus::code_epoch`) goes with the cache. When it changes, **the whole cache is flushed**. The memory increments it on every write that touches a line already marked "executed": code copied to RAM and then executed, or reprogrammed flash, therefore invalidates the cache without the processor having to watch every write.

```mermaid
sequenceDiagram
  participant P as Processor
  participant C as Cache
  participant M as Memory
  P->>M: fetch16(A): execute code in RAM
  M->>M: mark the line of A "EXECUTED"
  P->>C: insert(A, decoded instruction)
  Note over P,M: later, the program rewrites this code
  P->>M: write32(A, new instruction)
  M->>M: the line is "EXECUTED" → code_epoch + 1
  P->>M: code_epoch() ?
  M-->>P: epoch changed
  P->>C: flush the whole cache
  P->>M: fetch16(A): read the new code again
```

- **A bus that answers `None`** (the trait's default) turns the cache off: the processor stays correct with any bus.

The cache does not get in the way of debugging: it is transparent (it changes no observable value), and a watchpoint or a breakpoint makes `Emulator` advance the execution instruction by instruction, without changing anything in what the cache holds.

## Basic loop: one instruction

```mermaid
flowchart TD
  A(["Cpu::step"]) --> B["addr = pc<br/>epoch = bus.code_epoch()"]
  B --> C{"In the cache?<br/>(address + epoch)"}
  C -- yes --> G
  C -- no --> D["fetch16 (and a 2nd halfword<br/>if the instruction is 32 bits)"]
  D -->|access refused| E(["Stop::BusFault"])
  D --> F{"decode16 / decode32<br/>recognizes the instruction?"}
  F -- no --> U(["Stop::Unimplemented"])
  F -- yes --> H["cache.insert(addr, size, instr)"]
  H --> G["pc = addr + size<br/>cycles += 1"]
  G --> I{"In an IT block<br/>and condition not met?"}
  I -- yes --> K["the instruction is skipped<br/>(but counts one cycle)"]
  I -- no --> J["execute(instr)"]
  J -->|"error"| S(["Stop::…"])
  J --> L
  K --> L["if in an IT block: advance_it()"]
  L --> OK([instruction finished])

  classDef arret fill:#fde2e2,stroke:#d9534f,color:#5a0000
  class E,U,S arret
```

`pc4` (address + 4) is the value an instruction reads when it uses `PC` as an operand, as on the chip; the register `pc`, for its part, already designates the next instruction during execution (hence `fault_pc`, which keeps the address of the faulting instruction).

## In the code

| Where | What |
|---|---|
| [`is_32bit`](code:src/cpu/decode.rs#is_32bit) | the two-halfword rule |
| [`decode16`](code:src/cpu/decode.rs#decode16), [`decode32`](code:src/cpu/decode.rs#decode32) | the two decoders (a big `match` on bit fields) |
| [`Instr`](code:src/cpu/instr.rs#Instr) | the result of decoding |
| [`DecodeCache`](code:src/cpu/cache.rs#DecodeCache), [`lookup`](code:src/cpu/cache.rs#lookup), [`insert`](code:src/cpu/cache.rs#insert) | the cache |
| [`step_inline`](code:src/cpu/exec.rs#step_inline) | where the cache is consulted |
| [`code_epoch`](<code:src/memory/mod.rs#~code_epoch: u64>) | the source of the epoch in the memory |

## Why a "direct-mapped" cache

- A decoded instruction is kept in the **slot** that its address designates (`(address >> 1) & 4095`): no hash table, no search, one access per instruction. A conflict (two addresses for the same slot) simply replaces the old one: correct, just a bit slower.
- The **epoch** avoids **watching every write** in the processor: it is the memory, which already sees all the writes, that increments a counter when an already executed line changes. The processor compares one integer per instruction.
- The cache is **in `Cpu`**, not in `Memory`: it belongs to whoever decodes. A `Bus` that does not track its modifications (`code_epoch() = None`) turns the cache off: correctness never depends on it.

## To modify

- **Change the cache size**: [`SLOTS`](code:src/cpu/cache.rs#SLOTS) (a power of two). Measure with `just test-wasm` (the `speed.mjs` test gives an order of magnitude) before and after.
- **Add an event that must flush the cache**: make it go through `code_epoch` (never flush the cache by hand from outside). This is what [`restore_volatile`](code:src/memory/mod.rs#restore_volatile) already does.
- **The cache must never change a result**: if a test gives a different answer with and without the cache, it is an invalidation bug, not a decoding bug.
