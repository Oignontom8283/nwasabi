---
title: "Exceptions and faults"
description: "What Nwasabi does with a processor exception or fault: context stacking, EXC_RETURN, no handlers, and simulated fault registers."
---

# Exceptions and faults

::: tip In short
On Nwasabi, a **fault stops** the app instead of launching a handler. The full exception mechanism (stack the context, jump to the vector) exists, but it is only used for unhandled `svc` calls and for tests.
:::


## Two cases kept apart

1. **A fault of the app** (forbidden access, undefined instruction, `bkpt`, `wfi`): execution **stops** with a reason (`Stop`). No handler runs. The emulator notes the cause in the simulated fault registers ([Device](../memory/device.md#fault-registers)) so that a debugger sees an ordinary crash.
2. **An `svc` that nobody handles** (`SvcAction::Raise`): the processor itself raises the `SVCall` exception (number 11). This is the mechanism of a future "full firmware" mode; the current simulated kernel handles every `svc` itself and does not use it. It is exercised by the processor tests.

## `take_exception`

`exception.rs` implements entry into an exception (`Cpu::take_exception(bus, number)`) as the ARMv7-M architecture describes it:

```mermaid
flowchart TD
  A(["take_exception(number)"]) --> B["clear the local exclusive monitor"]
  B --> C{"Floating-point context active<br/>(CONTROL.FPCA)?"}
  C -- yes --> D1["frame = 0x68 bytes<br/>(8 words + S0–S15 + FPSCR)"]
  C -- no --> D2["frame = 0x20 bytes (8 words)"]
  D1 --> E
  D2 --> E{"sp aligned on 8 bytes?"}
  E -- no --> F["add 4 bytes of padding<br/>and note XPSR bit 9"]
  E -- yes --> G
  F --> G["push r0–r3, r12, lr, pc (return address), xpsr"]
  G --> H["lr = EXC_RETURN<br/>F1 (from handler), F9 (thread, main stack),<br/>FD (thread, process stack);<br/>bit 4 zero if floating-point context"]
  H --> I["handler mode, main stack,<br/>SPSEL and FPCA cleared, IT reset to zero,<br/>IPSR = number"]
  I --> J["pc = vector read at vtor + 4 × number<br/>(bit 0 removed)"]
```

In words: 1) the local exclusive monitor is cleared; 2) the **context** is pushed (8 words, plus those of the FPU if it is active); 3) a padding word aligns the stack on 8 bytes if needed; 4) `lr` receives the **`EXC_RETURN`** value; 5) the processor switches to handler mode and jumps to the vector.

The return is triggered when `bx`, `pop {pc}` or a load into `pc` writes an `EXC_RETURN` value **in handler mode** (`bx_write_pc`): the context is popped and the previous state (mode, stack, `FPCA`) restored.

## What does not exist

No interrupt controller (NVIC), no priorities, no `SysTick`, no `PendSV` switching, no nesting of exceptions driven by priority, no MPU. **A preemptive scheduler therefore cannot run on Nwasabi**, and this is not a goal: the emulator runs the app, not the system. An app that sets up its own handlers runs into the same limit.

## From the stop to the fault

`Emulator::run_inner` converts each `Stop` into `RunStop::Fault(Fault)`:

| `Stop` | `Fault` | Fault register bits |
|---|---|---|
| `BusFault` on read or write, nonexistent zone or refused exclusive access | `Bus(...)` | `CFSR.PRECISERR` + `BFARVALID`, `BFAR` = address |
| `BusFault` on read or write, permissions refused | `Bus(...)` | `CFSR.DACCVIOL` + `MMARVALID`, `MMFAR` = address |
| `BusFault` on instruction fetch, permissions refused | `Bus(...)` | `CFSR.IACCVIOL` |
| `BusFault` on instruction fetch, nonexistent zone | `Bus(...)` | `CFSR.IBUSERR` |
| `Unimplemented` / `UsageFault::UndefinedInstruction` | `Unimplemented` / `UsageFault` | `CFSR.UNDEFINSTR` |
| `UsageFault::InvalidState` | `UsageFault` | `CFSR.INVSTATE` |
| `UsageFault::Unaligned` | `UsageFault` | `CFSR.UNALIGNED` |
| `Breakpoint` | `Breakpoint` | `DFSR.BKPT` |
| `WaitForInterrupt` | `WaitForInterrupt` | |
| `KernelStop::UnknownSvc` (with `strict_svc`) | `UnknownSvc` | |

Any fault that fills `CFSR` also sets `HFSR.FORCED` (fault escalated to HardFault) and `ICSR.VECTACTIVE` to 3. The bits **accumulate** and are only cleared when the app is restarted; `MMFAR` and `BFAR` keep the last address involved. An instruction fetch is recognized by `address == pc` on a read.

Faults are reported with the address of the faulting instruction (`fault_pc`), not that of the already advanced `pc`. A fault caused by a pointer passed to a system call (for example a buffer outside memory) is reported on the `svc` instruction, just before `pc`.

## In the code

| Where | What |
|---|---|
| [`take_exception`](code:src/cpu/exception.rs#take_exception) | entry into an exception |
| [`exception_return`](code:src/cpu/exception.rs#exception_return) | the return through `EXC_RETURN` |
| [`bx_write_pc`](code:src/cpu/exec.rs#bx_write_pc) | where an exception return is recognized |
| [`SvcAction`](code:src/cpu/hooks.rs#SvcAction) | `Raise`: the only path that raises `SVCall` |
| [`scb::record`](code:src/scb.rs#record) | fill the fault registers |
| [`Emulator::run`](code:src/emulator/mod.rs#run) | where a fault is converted and recorded |

## Why stop rather than run a handler

A NumWorks app has **no exception handler**: on the real machine, a fault gives control back to Epsilon, which decides. Emulating that would require emulating Epsilon. Nwasabi **stops**, says why, and fills the fault registers as the chip would: a debugger reads the cause and the address there, as after a crash on a board. The exception entry mechanism exists nonetheless, because it is **correct and testable** and would serve a "full firmware" mode; it is not exposed as long as nothing requires it.

## To modify

- **Report a new cause of fault**: add a variant to [`Stop`](code:src/cpu/mod.rs#Stop), convert it in [`run_inner`](code:src/emulator/mod.rs#run_inner), classify it in [`scb::record`](code:src/scb.rs#record) (`CFSR` bit, `DFSR`…), and add it to the table on this page.
- **Make handlers work**: this would need a real NVIC (priorities, masking, `PendSV`, `SysTick`), which is out of scope, see [Compatibility](../../reference/compatibility.md).
