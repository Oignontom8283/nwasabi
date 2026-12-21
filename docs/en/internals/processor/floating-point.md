---
title: "FPv5 floating point"
description: "How Nwasabi emulates the Cortex-M7 floating-point unit: single and double precision, FPSCR, ARM special cases, rounding, conversions and transfers."
---

# FPv5-D16 floating point

::: tip In short
Rust can do correct floating-point calculations; ARM has a few **quirks** (NaN, denormals, flags). Nwasabi computes with Rust's `f32`/`f64`, then fixes by hand what differs.
:::


`fpu.rs` (decoding and execution in single precision) and `fpu_double.rs` (double precision and half precision) emulate the Cortex-M7 floating-point unit: **FPv5-D16**, that is sixteen double registers `D0`–`D15` that overlap the thirty-two single registers `S0`–`S31` (`Dk` = `S(2k)` for the low-order word and `S(2k+1)`). The registers are stored as **32-bit words** (`regs.s[i]`), never as `f32`: copying a register, a `vldr` or a `vmov` therefore does not change a single bit, even on a NaN.

## Implementation choices

The calculations use Rust's `f32` and `f64`, which round to nearest like the processor's default mode. What differs from "Rust-style" IEEE-754 is handled by hand:

| ARM particularity | Handling |
|---|---|
| **Default NaN** | a NaN result coming from two non-NaN inputs is the canonical NaN `0x7FC00000` (`0x7FF8…` in double); with `FPSCR.DN`, every NaN becomes that one |
| **NaN propagation** | a quiet NaN operand is propagated; a signaling NaN is made quiet and raises `IOC` |
| **Denormals** | `FPSCR.FZ` flushes denormal inputs and outputs to zero (`IDC` for an input) |
| **Rounding** | `FPSCR.RMODE` chooses nearest, toward +∞, toward −∞ or toward zero (`next_up`/`next_down` adjust the result); `ROUND_AWAY` and `ROUND_FPSCR` serve the instructions that impose or delegate their rounding |
| **Accumulated exceptions** | `IOC`, `DZC`, `OFC`, `UFC`, `IXC`, `IDC` are sticky flags (none of them is trapped: floating-point exceptions are never raised) |
| **Exactness** | to know whether a double-precision result is exact without a wider type, the **rounding errors are computed exactly** (two-term sum `TwoSum`, fused multiply-add) |

`vfma`, `vfms`, `vfnma`, `vfnms` (a single rounding) are obtained with `mul_add`; `vmla`, `vmls`, `vnmla`, `vnmls` (product rounded before the addition) with two operations.

## Supported instructions

`FpInstr` groups:

- **arithmetic** `Arith`: `vmla vmls vnmla vnmls vmul vnmul vadd vsub vdiv vfma vfms vfnma vfnms`;
- **unary** `Unary`: `vmov` (register to register), `vabs`, `vneg`, `vsqrt`;
- **constants** `MovImm` (`vmov.f32 Sd, #imm`, the constant is expanded at decoding);
- **comparisons** `Cmp` (`vcmp`, `vcmpe`, with zero or a register; `vmrs APSR_nzcv, FPSCR` copies `N Z C V` into `xpsr`);
- **conversions**: floating point → integer (`ToInt`, `vcvt` toward zero, `vcvtr` according to `FPSCR`), integer → floating point (`FromInt`), `ToIntRounded` (`vcvta vcvtn vcvtp vcvtm`), fixed point (`ToFixed`, `FromFixed`, on 16 or 32 bits with `fbits`), half precision (`vcvtb`, `vcvtt`);
- **roundings** `Rint` (`vrinta vrintn vrintp vrintm vrintz vrintr vrintx`);
- **selection** `Vsel`, `MaxMinNum` (`vmaxnm`, `vminnm`);
- **transfers**: `MovCore` (`vmov Rt, Sn`), `MovTwoCore` (two words or a double), `Vmrs`, `Vmsr`;
- **memory**: `Ldr`/`Str` (`vldr`, `vstr`), `Ldm`/`Stm` (`vldm`, `vstm`, `vpush`, `vpop`), with a `words` of 1 (single) or 2 (double); an access not aligned on a word gives `UsageFault::Unaligned`.

`Double(DInstr)` repeats the arithmetic, the conversions, the comparisons, the square root, the transfers and the single↔double conversions on `D0`–`D15`.

## What is not handled

- the **alternative half-precision** format (`FPSCR.AHP`);
- the registers `D16`–`D31`: they do not exist on a Cortex-M7 (FPv5-**D16**);
- trapped floating-point exceptions (`FPSCR` has no useful enable bits, no handler runs);
- **NEON** (`vadd.i32 q0, q1, q2`…): the Cortex-M7 has none, the encoding is an `Unimplemented`.

## Floating-point context and exceptions

The `CONTROL.FPCA` bit says whether the floating-point context is active; it enlarges the frame pushed on exception entry (`S0`–`S15` and `FPSCR`, see [Exceptions](./exceptions.md)). Lazy stacking (`FPCCR.LSPACT`) is not reproduced: the context is copied right away.

## In the code

| Where | What |
|---|---|
| [`FpInstr`](code:src/cpu/fpu.rs#FpInstr), [`decode`](code:src/cpu/fpu.rs#decode) | single-precision floating-point instructions and their decoding |
| [`exec_fp`](code:src/cpu/fpu.rs#exec_fp) | the execution (single precision and dispatch to double) |
| [`FpArith`](code:src/cpu/fpu.rs#FpArith), [`FpUnary`](code:src/cpu/fpu.rs#FpUnary) | the operations |
| [`next_up`](code:src/cpu/fpu.rs#next_up), [`next_down`](code:src/cpu/fpu.rs#next_down) | adjust a result for a directed rounding |
| [`FPSCR_FZ`](code:src/cpu/fpu.rs#FPSCR_FZ), [`FPSCR_DN`](code:src/cpu/fpu.rs#FPSCR_DN) | control bits |
| [`DInstr`](code:src/cpu/fpu_double.rs#DInstr), [`decode_data`](code:src/cpu/fpu_double.rs#decode_data), [`exec_double`](code:src/cpu/fpu_double.rs#exec_double) | double precision |

## Why 32-bit words and not `f32`

The registers are stored as `u32` (`regs.s[i]`). A copy (`vmov`, `vldr`) must keep **all the bits**, including the payload of a NaN, which Rust's operations can modify when going through an `f32`. A `Dk` is simply the pair `S(2k)`, `S(2k+1)`: the double view costs nothing and stays consistent with the single view.

## Why compute in Rust and then fix

Writing an exact rounding by hand in single and double precision would be long and full of traps; Rust's `f32` and `f64` already round **to nearest** correctly. Only what differs from ARM is fixed: default NaN, flushing denormals to zero (`FZ`), sticky flags, directed roundings. To know whether a result is **exact** (`IXC` flag) without a wider type, the **rounding error** is computed exactly (two-term sum, `mul_add`).

## To modify

1. Add the variant to `FpInstr` or `DInstr`, recognize it in [`decode`](code:src/cpu/fpu.rs#decode) (or `decode_data` / `decode_v8` / `decode_half`).
2. Execute it in [`exec_fp`](code:src/cpu/fpu.rs#exec_fp) / [`exec_double`](code:src/cpu/fpu_double.rs#exec_double), going **through the existing flag helpers** (never write `fpscr` by hand).
3. Add a batch in [`generate_vectors.py`](code:tests/cpu/generate_vectors.py) (`cases_fp_arith`, `cases_fp_double`…): the boundary values (signaling NaN, denormals, `±0`, infinities) are what catches errors.
