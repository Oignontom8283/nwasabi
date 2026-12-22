---
title: "Instruction execution"
description: "Details of Nwasabi's Thumb-2 execution: IT blocks, flags, writing to PC, multiple memory accesses, exclusivity, system registers and DSP operations."
---

# Instruction execution

::: tip In short
The cases that call for method: an `IT` block makes instructions **conditional**, writing to `PC` is a **jump**, and an **exclusive** access is an address reservation that can fail.
:::


`exec.rs` contains `Cpu::step`, `Cpu::run` and the big `match` of `execute`. This page notes what is not obvious when reading.

## `IT` blocks

The `IT` state lives in `xpsr` (bits 15–10 and 26–25) as on the chip. For each instruction:

1. `ctx.in_it` is `regs.in_it_block()` **before** execution;
2. if the instruction is not `It` itself and the current condition (`it_state >> 4`) is not met (`cond_passed`), it is **skipped**: it does not execute, but counts one cycle;
3. after it, if it was in the block, `advance_it` shifts the state.

The 16-bit forms that update the flags outside a block do **not** do so inside one (`FlagMode::OutsideIt`, tested by `sets_flags`). `cond_passed(cond)` evaluates the 14 ARM conditions from `N Z C V`.

## Writing to PC

A data-processing result whose destination register is `PC` is a branch (`write_result`); `bx_write_pc` enforces bit 0: if it is zero, it is a branch to ARM mode, hence `UsageFault::InvalidState`. In "handler" mode, a value of the `EXC_RETURN` kind (`0xFFFF_FFxx`) is an **exception return** (see [Exceptions](./exceptions.md)). Writing to `SP` masks its two low-order bits.

## Grouped reads and writes

`ldm`, `stm`, `push` and `pop` go through `exec_ldm` and `exec_stm`; `ldrd`, `strd`, the multiple accesses and the exclusive accesses require word alignment (or alignment on their size, for `ldrexh`): an unaligned access gives `UsageFault::Unaligned`. Simple unaligned accesses (`ldr`, `ldrh`, `str`…) are allowed, as on a Cortex-M7 whose `UNALIGN_TRP` is zero. Accesses go through `Bus` one byte, one halfword or one word at a time; `read_block` is used only by the kernel.

## Exclusive accesses

`ldrex`, `ldrexb`, `ldrexh`, `strex`, `strexb`, `strexh` go through `exec_exclusive`. The architecture's principle: `ldrex` **reserves** an address; `strex` writes only if the reservation still holds.

```mermaid
flowchart TD
  A(["ldrex / strex at address A"]) --> B{"A aligned on the size<br/>of the access?"}
  B -- no --> E1(["UsageFault::Unaligned"])
  B -- yes --> C["bus.check_exclusive(A)"]
  C -->|"refused (calculator RAM)"| E2(["BusFault::ExclusiveUnsupported"])
  C --> D{"ldrex or strex?"}
  D -- ldrex --> L["read the value → Rt<br/>exclusive = A"]
  D -- strex --> S{"exclusive == A?"}
  S -- yes --> W["write Rt at A<br/>Rd = 0 (succeeded)"]
  S -- no --> F["nothing written<br/>Rd = 1 (failed)"]
  W --> X["exclusive = none"]
  F --> X

  classDef arret fill:#fde2e2,stroke:#d9534f,color:#5a0000
  class E1,E2 arret
```

The bus check comes **first**: it can refuse the access with `FaultKind::ExclusiveUnsupported`. This is what the calculator does, whose RAM is "shareable" without a global monitor: `ldrex` on the stack causes a `BusFault` there. `Memory` reproduces this refusal by default (`allow_exclusive_accesses(false)`); the flash, for its part, accepts `ldrex`. The **local** monitor (`Cpu::exclusive`) is cleared by `clrex` and by any exception.

## System registers: `mrs`, `msr`, `cps`

| `SYSm` number | Register | Note |
|---|---|---|
| 0, 2 | `APSR`, `EAPSR` | `msr` writes `N Z C V Q` (mask bit 1) and `GE` (mask bit 0) |
| 1, 3 | `IAPSR`, `XPSR` | |
| 5, 7 | `IPSR`, `IEPSR` | |
| 6 | `EPSR` | reads as zero |
| 8, 9 | `MSP`, `PSP` | read according to the active stack (`CONTROL.SPSEL` in thread mode) |
| 16 | `PRIMASK` | |
| 17, 18 | `BASEPRI`, `BASEPRI_MAX` | `BASEPRI_MAX` writes only if the value has a higher priority |
| 19 | `FAULTMASK` | |
| 20 | `CONTROL` | changing `SPSEL` in thread mode swaps `sp` with `msp` or `psp` |

The execution state bits (Thumb, `IT`) always read as zero with `mrs`, as on the chip. `cps` acts on `PRIMASK` and `FAULTMASK`. `dmb`, `dsb`, `isb` do nothing (the memory is coherent at all times), `wfi` and `wfe` stop the execution.

## DSP operations

The instructions of the DSP extension (`parallel`, `extend`, saturations, dual products, `usad8`, `pkh`, `sel`) are coded in `exec.rs`:

- `parallel(op, a, b)` returns the result and, for the signed and unsigned forms, the four `GE` bits (updated in `xpsr`); the `q`, `uq`, `sh`, `uh` forms saturate or halve without touching `GE`;
- `sel` chooses each byte according to `GE`;
- `extend` (`sxtb`, `uxth`, `sxtab`, `uxtab16`…) applies the rotation before the extension, with the addition as an option;
- `Saturating` (`qadd`, `qsub`, `qdadd`, `qdsub`) and `Sat` (`ssat`, `usat`) set `Q` (sticky) when they saturate; so do `ssat16`/`usat16`.

The test vectors for these instructions come from QEMU ([Verification](../verification/index.md)).

## What is not executed

An encoding that the decoder does not recognize stops the app on `Stop::Unimplemented`: the app stops, with the address and the first halfword, rather than carrying on with a wrong execution. This is the case for coprocessor instructions, NEON instructions (meaningless on a Cortex-M7) and instructions of the ARM instruction set.

## In the code

| Where | What |
|---|---|
| [`step`](code:src/cpu/exec.rs#step), [`step_inline`](code:src/cpu/exec.rs#step_inline), [`run`](code:src/cpu/exec.rs#run) | one instruction, one loop |
| [`cond_passed`](code:src/cpu/exec.rs#cond_passed) | the 14 ARM conditions |
| [`execute`](code:src/cpu/exec.rs#execute) | the main `match` on [`Instr`](code:src/cpu/instr.rs#Instr) |
| [`exec_dp`](code:src/cpu/exec.rs#exec_dp) | data processing (flags, `FlagMode`) |
| [`exec_ldm`](code:src/cpu/exec.rs#exec_ldm), [`exec_stm`](code:src/cpu/exec.rs#exec_stm) | multiple accesses |
| [`exec_exclusive`](code:src/cpu/exec.rs#exec_exclusive) | `ldrex` / `strex` |
| [`read_sysreg`](code:src/cpu/exec.rs#read_sysreg), [`write_sysreg`](code:src/cpu/exec.rs#write_sysreg) | `mrs` / `msr` |
| [`parallel`](code:src/cpu/exec.rs#parallel), [`extend`](code:src/cpu/exec.rs#extend) | DSP operations |
| [`advance_it`](code:src/cpu/regs.rs#advance_it) | advance the `IT` state |

## Why it is done this way

- **`pc` advances before executing**: this is what an instruction that reads `PC` sees, and it simplifies jumps (writing `pc` replaces the value). Hence `fault_pc`, the memory of the faulting address.
- **A skipped instruction in an `IT` block counts one cycle**: on the real chip, it takes up its slot; the kernel's virtual time depends on it.
- **The stop is a return value (`Result<(), Stop>`)**, not a panic: `?` is enough to propagate it, and `run` has a single exit point.
- **The memory is called one access at a time** (`read8/16/32`), never in blocks, inside the processor: a behavior with a side effect (watchpoint, fault) must occur **at the exact instruction**.

## To modify

- **A wrong flag**: start with [`exec_dp`](code:src/cpu/exec.rs#exec_dp) and [`alu.rs`](code:src/cpu/alu.rs); check `FlagMode` (a 16-bit form updates the flags **outside** an `IT` block only).
- **A fault to report**: return a `Stop`; do not write to the fault registers from the processor (that is the job of [`scb::record`](code:src/scb.rs#record), on the emulator side).
- **Change the behavior of exclusive accesses**: [`Memory::allow_exclusive_accesses`](code:src/memory/mod.rs#allow_exclusive_accesses), not the processor: the rule ("the calculator's RAM refuses them") is a property of the **memory**.
- **Tests**: [`tests.rs`](code:src/cpu/tests.rs) (`IT` blocks, exclusivity, exceptions), [`cpu_vectors.rs`](code:tests/cpu_vectors.rs) (comparison with QEMU).
