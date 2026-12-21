---
title: "ARM relocations"
description: "The relocation types handled, the S + A − P formula, the encoding of long Thumb-2 branches and of movw/movt, and the errors detected."
---

# Relocations

::: tip In short
A relocation is an **address to fill in**. The compiler writes "put the address of `my_function` here"; the linker, which finally knows the addresses, fills the hole.
:::


ARM files use **REL** relocations: the value already present at the location serves as the **addend** `A`. To it we add the address of the symbol `S` and, if the value is relative, we subtract the address of the location
itself `P`. `T` is 1 when the symbol is a **Thumb function**: bit 0 of `S` then signals Thumb mode. `relocate::apply(kind, section, offset, place, target)` computes the value and writes it.

| Type | Computation | Notes |
|---|---|---|
| `R_ARM_NONE` | nothing | serves as a dependency (see [Symbols](./symbols.md#useful-sections)) |
| `R_ARM_ABS32`, `R_ARM_TARGET1` | `S + A` (32-bit word) | `TARGET1` equals `ABS32` on this system |
| `R_ARM_REL32` | `S + A − P` | |
| `R_ARM_PREL31` | `S + A − P` on 31 bits | for exception tables; a value that does not fit in 31 bits is an error (`Overflow`) |
| `R_ARM_THM_CALL`, `R_ARM_THM_JUMP24` | long branch `bl` / `b.w`, ±16 MiB | see below |
| `R_ARM_THM_MOVW_ABS_NC`, `R_ARM_THM_MOVT_ABS` | low or high 16-bit constant of `S + A` | `movw`/`movt` |

## Long branches: `link/thumb.rs`

A 32-bit Thumb-2 instruction is written as two half-words `hw1`, `hw2`. `classify_branch` recognizes `bl`, `blx` or `b.w` (encoding T4) from them; `decode_branch_offset` reads the encoded offset (field "target − (address + 4)") and
`encode_branch_offset` writes it back while **keeping everything else** in the instruction. The range is ±16 MiB (`BRANCH_RANGE`): beyond it, or for an odd offset, `None` and `RelocError::Overflow`. `movw` and `movt` are recognized by
`classify_mov16`; `decode_mov16` and `encode_mov16` handle the constant `imm4:i:imm3:imm8` without touching the register or the opcode.

## Consistency rules

- `THM_CALL` accepts `bl` or `b.w`; `THM_JUMP24` accepts only `b.w`. A `blx` (a call to **ARM** code, which does not exist on Cortex-M) is refused: `RelocError::Interworking`.
- An instruction that is not the one expected for the relocation type: `RelocError::BadInstruction { kind, hw1, hw2 }`.
- A call (`bl`) to a **weak symbol that stayed undefined** is replaced by `nop.w` (`NOP_W = 0xF3AF, 0x8000`): `S` equals 0 but the call does not crash.
- `MOVW` applied to a `movt`, or the reverse, is refused.
- An unknown relocation type: `RelocError::Unsupported`. A location that goes beyond the section: `RelocError::OutOfSection`.

Each error comes back as `LinkError::Relocation` with the **symbol**, the **section** and the **object** concerned.

## In the code

| Where | What |
|---|---|
| [`apply`](code:src/link/relocate.rs#apply) | one relocation: the `match` on the type |
| [`RelocError`](code:src/link/relocate.rs#RelocError) | the errors |
| [`classify_branch`](code:src/link/thumb.rs#classify_branch), [`decode_branch_offset`](code:src/link/thumb.rs#decode_branch_offset), [`encode_branch_offset`](code:src/link/thumb.rs#encode_branch_offset) | the long branches |
| [`classify_mov16`](code:src/link/thumb.rs#classify_mov16), [`encode_mov16`](code:src/link/thumb.rs#encode_mov16) | `movw` / `movt` |
| [`NOP_W`](code:src/link/thumb.rs#NOP_W) | the replacement for an undefined weak call |
| [`elf/reloc.rs`](code:src/elf/reloc.rs) | the type constants |
| applying a relocation to a section | [`linker.rs`](code:src/link/linker.rs#~relocate::apply) |

## Why only these types

These are the ones that **GCC and `rustc`** produce for non-PIC Thumb-2 code: absolute addresses (`ABS32`), relative ones (`REL32`, `PREL31`), long calls and jumps (`THM_CALL`, `THM_JUMP24`) and 16-bit constants (`MOVW`/`MOVT`). The third-party app corpus uses no others; the linker refuses with `Unsupported(type)` rather than guess: the error gives the relocation number, which you look up in ARM's ELF documentation.

**Symptoms in practice**:

| Message | Probable cause |
|---|---|
| `Unsupported(n)` | the compiler used a mode (PIC, GOT, TLS…) that the EADK does not provide for |
| `Interworking` | a call to ARM code (not Thumb): the file mixes two modes |
| `Overflow` on a branch | the target is more than ±16 MiB away: the app's code is too big or badly placed |
| `BadInstruction` | the relocation does not fall on the expected instruction: corrupted object file |

## To modify

To add a type: a branch in [`apply`](code:src/link/relocate.rs#apply), the constant in [`reloc.rs`](code:src/elf/reloc.rs), and **two tests** (a value that passes, one that overflows) in [`relocate.rs`](code:src/link/relocate.rs). Write the formula in the table of this page.
