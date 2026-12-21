---
title: "The processor"
description: "Nwasabi's cpu module: a standalone Cortex-M7 (ARMv7E-M, Thumb-2, DSP, FPv5-D16), its states, its stops, its seams with the memory and the kernel."
---

# The processor

::: tip In short
The processor is a **loop**: read an instruction, recognize it, execute it, start again. Everything it cannot do alone (reading memory, answering an `svc`) it asks from the outside through two "sockets": `Bus` and `Hooks`.
:::


The `src/cpu/` module emulates a **Cortex-M7**: the **Thumb-2** instruction set (ARMv7E-M), the **DSP** extension, and the **FPv5-D16** floating-point unit in single and double precision. It is written so that it could become a separate crate: it uses neither the rest of Nwasabi nor any external dependency, and contains nothing specific to NumWorks (no memory map, no system calls). `tests/cpu_independence.rs` forbids any `crate::` path in this folder.

## The seams

```mermaid
flowchart LR
  subgraph cpu["cpu module (standalone)"]
    C["Cpu<br/>registers, instruction cache"]
  end
  M["Memory<br/>(implements Bus)"]
  K["Kernel<br/>(implements Hooks)"]
  C -- "Bus: read / write / fetch an instruction" --> M
  C -- "Hooks: an svc is executed" --> K
  K -- "reads and writes the app's memory" --> M
```

```rust
pub trait Bus   { read8/16/32, write8/16/32, fetch16, read_block, write_block,
                  check_exclusive, code_epoch, privileged_write }
pub trait Hooks { fn on_svc<B: Bus>(&mut self, imm8: u8, cpu: &mut Cpu, bus: &mut B) -> SvcAction }
```

- **`Bus`** is the memory as the processor sees it. All the methods take `&mut self`: an access can have side effects (access tracking, watchpoints). Values are little-endian. `fetch16` tells apart fetching an instruction from reading data (execute permission versus read permission). `read_block` and `write_block` have a default byte-by-byte version, which a bus replaces with a block access. `code_epoch` gives the number that changes when code that has already run may have been modified: `None` (the default) turns off the instruction cache. `privileged_write` is the simulated kernel's write (flash programming), allowed even in a read-only zone.
- **`Hooks`** receives every `svc #imm8`. It returns `Handled` (carry on), `HandledAndStop` (execution gives control back to the host) or `Raise` (the processor itself raises the `SVCall` exception, see [Exceptions](./exceptions.md)). The simulated kernel is the implementation of `Hooks`.

## The state: `Cpu`

| Field | Role |
|---|---|
| `regs: Registers` | `r[0..=12]`, `sp`, `lr`, `pc`, `xpsr`, and the 32 floating-point registers `s[0..32]` (32-bit words); `fpscr` |
| `cycles: u64` | one cycle per executed instruction, **including those of an `IT` block that do not take place**: this is the virtual kernel's time |
| `msp`, `psp` | the stack that is not active (the active stack is `regs.sp`) |
| `control`, `handler_mode` | bit 0 `nPRIV`, bit 1 `SPSEL`, bit 2 `FPCA`; "handler" mode during an exception |
| `vtor`, `primask`, `faultmask`, `basepri` | system registers |
| `exclusive: Option<u32>` | **local** exclusive monitor (set by `ldrex`, consumed by `strex`) |
| `fault_pc` | address of the last instruction whose memory access was refused (`pc` has already moved on) |
| `cache` | cache of decoded instructions ([Decoding](./decoding.md)) |

`xpsr` keeps together the flags `N Z C V Q` (bits 31 to 27), the Thumb bit (24, always 1), `GE[3:0]` (19 to 16), the `IT` state (bits 26–25 and 15–10) and the exception number (`ipsr`, bits 8 to 0). `Registers` offers `n() z() c() v() q()`, `set_nz`, `set_nzcv`, `ge`, `it_state`, `advance_it`.

## The stops: `Stop`

`Cpu::run(bus, hooks, max)` executes at most `max` instructions and returns the reason it stopped:

| `Stop` | Cause |
|---|---|
| `Budget` | the `max` instructions are done |
| `Requested` | a hook asked to stop (frame ready, wait, end of the app…) |
| `BusFault(BusFault)` | memory access refused: address, direction, width, and `FaultKind` (`Unmapped`, `AccessDenied`, `ExclusiveUnsupported`) |
| `Unimplemented { pc, halfword }` | an encoding, valid or not, that the decoder does not recognize |
| `UsageFault { pc, kind }` | `udf`, branch to ARM mode (`InvalidState`), forbidden unaligned access (`Unaligned`) |
| `Breakpoint { imm8 }` | `bkpt` instruction |
| `WaitForInterrupt` | `wfi` or `wfe`: nothing could wake the processor up |

There is **no exception handler for faults**: the processor stops, and the emulator notes the cause in the simulated fault registers ([Device](../memory/device.md#fault-registers)).

## What is not there

No pipeline, no data cache, no flash access time, no branch prediction: **one cycle per instruction**. No MPU, NVIC, SysTick, coprocessors, NEON (the Cortex-M7 has none), or ARM mode. The time model stays simple on purpose: an app's time is that of an ideal processor at the model's frequency, not that of the real chip.

## Pages

- [Decoding and instruction cache](./decoding.md)
- [Execution](./execution.md): `IT` blocks, flags, memory accesses, exclusivity, system registers
- [Floating point](./floating-point.md)
- [Exceptions and faults](./exceptions.md)
- [Disassembler](./disassembler.md)

## In the code

The module is the [`src/cpu/`](code:src/cpu/) folder. Each file has a single responsibility:

| File | Role | Look at |
|---|---|---|
| [`mod.rs`](code:src/cpu/mod.rs) | the state and the stops | [`Cpu`](code:src/cpu/mod.rs#Cpu), [`Stop`](code:src/cpu/mod.rs#Stop), [`UsageFault`](code:src/cpu/mod.rs#UsageFault) |
| [`bus.rs`](code:src/cpu/bus.rs) | the seam with the memory | [`Bus`](code:src/cpu/bus.rs#Bus), [`BusFault`](code:src/cpu/bus.rs#BusFault), [`FaultKind`](code:src/cpu/bus.rs#FaultKind) |
| [`hooks.rs`](code:src/cpu/hooks.rs) | the seam with the kernel | [`Hooks`](code:src/cpu/hooks.rs#Hooks), [`SvcAction`](code:src/cpu/hooks.rs#SvcAction) |
| [`regs.rs`](code:src/cpu/regs.rs) | registers, flags, `IT` state | [`Registers`](code:src/cpu/regs.rs#Registers), [`advance_it`](code:src/cpu/regs.rs#advance_it) |
| [`instr.rs`](code:src/cpu/instr.rs) | the representation of an instruction | [`Instr`](code:src/cpu/instr.rs#Instr), [`Rhs`](code:src/cpu/instr.rs#Rhs), [`FlagMode`](code:src/cpu/instr.rs#FlagMode) |
| [`decode.rs`](code:src/cpu/decode.rs) | bytes → `Instr` | [`decode16`](code:src/cpu/decode.rs#decode16), [`decode32`](code:src/cpu/decode.rs#decode32), [`is_32bit`](code:src/cpu/decode.rs#is_32bit) |
| [`exec.rs`](code:src/cpu/exec.rs) | `Instr` → effect | [`step_inline`](code:src/cpu/exec.rs#step_inline), [`run`](code:src/cpu/exec.rs#run), [`execute`](code:src/cpu/exec.rs#execute) |
| [`cache.rs`](code:src/cpu/cache.rs) | cache of decoded instructions | [`DecodeCache`](code:src/cpu/cache.rs#DecodeCache) |
| [`alu.rs`](code:src/cpu/alu.rs) | shared arithmetic | [`add_with_carry`](code:src/cpu/alu.rs#add_with_carry), [`thumb_expand_imm`](code:src/cpu/alu.rs#thumb_expand_imm) |
| [`fpu.rs`](code:src/cpu/fpu.rs), [`fpu_double.rs`](code:src/cpu/fpu_double.rs) | floating point | [`FpInstr`](code:src/cpu/fpu.rs#FpInstr), [`exec_fp`](code:src/cpu/fpu.rs#exec_fp), [`exec_double`](code:src/cpu/fpu_double.rs#exec_double) |
| [`exception.rs`](code:src/cpu/exception.rs) | exception entry and return | [`take_exception`](code:src/cpu/exception.rs#take_exception) |
| [`disasm.rs`](code:src/cpu/disasm.rs) | disassembler | [`disassemble`](code:src/cpu/disasm.rs#disassemble) |
| [`tests.rs`](code:src/cpu/tests.rs) | unit tests | |

## Why this split

- **Decoding and executing are separate**: `decode.rs` does not know the memory, `exec.rs` does not know the encodings. The decoder can be tested alone, the disassembler reuses the decoder (a single truth about encodings), and the result of decoding can be **cached**.
- **Two traits instead of dependencies**: the processor does not know there is a NumWorks. This keeps the module extractable as a standalone crate and testable with a three-line memory (see [`cpu_vectors.rs`](code:tests/cpu_vectors.rs)). [`cpu_independence.rs`](code:tests/cpu_independence.rs) makes the test suite fail to compile if someone slips a `crate::` in.
- **One cycle per instruction**: a finer time model (pipeline, cache, flash) would be wrong without measurements on the real chip and would make execution less predictable; an ideal model is enough for apps to run at the right apparent speed.
- **Stop rather than carry on**: an unknown encoding is a `Stop::Unimplemented`, not a `nop`. A wrong execution that carries on is much harder to diagnose than a stop that says where.

## To modify

**Add or fix an instruction**:

1. If no variant can represent it, add a variant to [`Instr`](code:src/cpu/instr.rs#Instr) (or to `FpInstr` for floating point). Prefer **grouping by family** (a single `Dp` for all data processing) rather than one variant per encoding.
2. Recognize it in [`decode16`](code:src/cpu/decode.rs#decode16) (16 bits) or [`decode32`](code:src/cpu/decode.rs#decode32) (32 bits).
3. Execute it in the `match` of [`execute`](code:src/cpu/exec.rs#execute): respect the `FlagMode` flag, write to `PC` through `write_result`/`bx_write_pc`, and return a `Stop` rather than panicking.
4. Display it in [`disasm.rs`](code:src/cpu/disasm.rs) (same variant, same unified syntax).
5. Test it: a case in [`tests.rs`](code:src/cpu/tests.rs) for the logic, and, for the exact behavior, a batch in [`generate_vectors.py`](code:tests/cpu/generate_vectors.py) replayed by QEMU, whose results are versioned in `tests/golden/cpu/`.

**To preserve**: the module must use only `std` and itself; `Cpu::step` must never call anything that reads the time; a refused memory access must set `fault_pc`.

**Tests to run**: `cargo test cpu` (unit tests), `cargo test --test cpu_vectors`, `cargo test --test cpu_independence`.
