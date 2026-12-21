---
title: "System call implementation"
description: "Calling convention, table of svc numbers, heap and standard output handling, flash programming and the choices made when a number is unknown."
---

# System call implementation

::: tip In short
A system call is an `svc #N`: the application says "number N, here are my arguments". The kernel reads `r0`–`r3`, does the work and answers in `r0`.
:::


The list of numbers is in the [Reference](../../reference/system-calls.md). This page describes how `kernel/svc.rs` handles them.

## Convention

Arguments are in `r0`–`r3` and then on the stack; the result is in `r0` (`r0:r1` for 64 bits, `s0` for a float: `eadk_battery_voltage`). The kernel reads `[r0, r1, r2, r3]` **once**
on entry. A memory access error on an application pointer (`BusFault` in the kernel) becomes `KernelStop::BusFault`: the fault is reported on the `svc`, just before `pc`.

If the `Home` key has been requested (`exit_requested`), **any** `svc` first stops on `HomePressed`: an application that never calls `event_get` therefore quits at the next system call,
as on the device.

## Dispatch table

The big `match` in `Kernel::handle` groups:

- the **EADK calls** that the official firmware provides to applications: brightness (1, 2), screen (18, 19, 20, 21), events (22, 23, 24), keyboard (33, 34), randomness (45), time (48, 49, 50);
- the **optional calls** (battery 3, 4, 5; USB 52): they are **linked** only if `LinkOptions::extended_runtime` is true (see [Linker](../linking/runtime.md));
- the calls that the **Epsilon kernel** exposes to privileged applications such as KhiCAS: shift and alpha state (26, 28), erasing a sector (30), writing the flash (32);
- **information** calls (0: clearance level, 29: address of the FCC string, 39: PCB version, 47: serial number, 56: compilation flags, 57: bootloader CRC, 59: type of the last
  restart, 55: repeat counter);
- the **private Nwasabi calls** (`0x80` `drawString`, `0x81` `_sbrk`, `0x82` `_write`, `0x89` end);
- the empty entries of the table (`6..=17`, `27`, `31`, `35..=38`, `42..=44`, `51`, `53..=54`, `58`) answer `0`; `25`, `40`, `41` touch nothing. Numbers outside the table are **ignored** (as on the
  device), or stop the application with `strict_svc`.

## Cases that deserve an explanation

- **`eadk_event_get`** (23): the pointer in `r0` designates the timeout (milliseconds, negative: no end) and receives the remaining time on return. The first call remembers the start of the wait (`EventWait`); each resume
  recomputes the elapsed time, takes the oldest event in the queue or, failing that, the **repeat** event of the key held down (see [Keyboard](./keyboard.md)), and returns `EVENT_NONE` when the timeout has elapsed.
  The kernel resumes at the latest when the next repeat is due (`repeat_remaining_ms`).
- **Brightness** (1, 2): on 4 bits, in steps of 16: writing 100 then reading back gives 96.
- **`eadk_display_wait_for_vblank`** (21): increments `frames`, returns 1 and stops on `Frame`. With the virtual clock, time jumps to the next multiple of `FRAME_US`.
- **Private `drawString` `0x80`**: reads the C string (at most `MAX_STRING = 4096` bytes); `r1` is `x | y << 16`, `r2 & 0xFF` selects the large font, `r3` is the color, the background is read at the top of the stack. An application
  calls `eadk_display_draw_string` through the **userland function table** (see [Device](../memory/device.md#the-structures-built-structures-device-fabric-rs)): the linker
  reads the address there, which is the stub `svc #0x80 ; bx lr`.
- **`_sbrk`** (`0x81`): moves `brk` within `[heap.0, heap.1]`; outside these bounds, it returns `0xFFFFFFFF`. The heap is the one the linker reserves (see [Linking](../linking/placement.md)).
- **`_write`** (`0x82`): at most `MAX_WRITE = 65,536` bytes, appended to `stdout` (1 MiB at most); with `stdout_to_screen`, also drawn at `(0, 0)` in the small font, black on white.
- **Flash programming** (30, 32): copied from what `Ion::Device::Flash` does. `erase_sector(n)`: sectors 0 to 7 of 4 KiB (`0x9000_0000` to `0x9000_8000`), 8 of 32 KiB (`0x9000_8000`), then 9 to 135 of 64 KiB; it refuses
  (returns 0) any sector that starts before `flash_protected_end` (the firmware and the installed applications) and goes through `Bus::privileged_write` (writing `0xFF`). `write_flash(destination, source, length)` can only
  **turn bits to 0** (`old & new`), refuses anything beyond 1 MiB or outside the external flash, and refuses anything below `flash_protected_end`.
- **Serial number** (47): copies 16 characters plus a zero into the buffer at `r0`.
- **Event text** (22): copies like `strlcpy`, returns the length of the whole text (0 without text or with an unusable buffer); see [Keyboard](./keyboard.md).

## Why `Handled` almost everywhere

As long as the kernel handles the call itself, execution stays in `Cpu::run`: only a `KernelStop` interrupts it. The kernel never pushes an exception context: to it, an `svc` is a function call.

## In the code

| Where | What |
|---|---|
| [`Kernel::handle`](code:src/kernel/svc.rs#handle) | the `match` on all numbers |
| [`on_svc`](code:src/kernel/svc.rs#on_svc) | the entry point (`Hooks`), with the call log |
| [`event_get`](code:src/kernel/svc.rs#event_get), [`sleep`](code:src/kernel/svc.rs#sleep) | the replayed waits |
| [`erase_sector`](code:src/kernel/svc.rs#erase_sector), [`write_flash`](code:src/kernel/svc.rs#write_flash) | flash programming |
| [`copy_event_text`](code:src/kernel/svc.rs#copy_event_text) | text of an event |
| [`EADK_SVC`](code:src/link/runtime.rs#EADK_SVC) | the name → number table on the linking side |
| [`system-calls.md` (reference)](../../reference/system-calls.md) | the list of numbers |
| [`svcNames.ts`](code:web/src/svcNames.ts) | the names shown by the page |

## Why these choices

- **The numbers are Epsilon's**: an application linked against the real runtime does not need to be recompiled.
- **An unknown number is ignored by default** (as on the device) but stops the application with `strict_svc`: this makes it possible to **find** unhandled calls in a corpus without the default behavior differing from the machine.
- **Reading `r0`–`r3` once, on entry**: a call that writes `r0` must not read an argument that has already been overwritten.
- **The flash is protected by a bound** (`flash_protected_end`) and not by a list of calls: everything before the end of the installed applications is untouchable, everything after is programmable (this is what KhiCAS does to store data).

## Making changes

**Adding a system call**:

1. Add the number to the `match` of [`handle`](code:src/kernel/svc.rs#handle); read the arguments in `r0`–`r3`, write the result in `cpu.regs.r[0]` (or `s[0]`).
2. If the application must be able to **link it** (an `eadk_*` function), add it to [`EADK_SVC`](code:src/link/runtime.rs#EADK_SVC) (official firmware call) or to [`EADK_EXTENDED_SVC`](code:src/link/runtime.rs#EADK_EXTENDED_SVC) (optional).
3. If it must **wait**, return `stop_with(...)` after moving `pc` back by 2: see [`event_get`](code:src/kernel/svc.rs#event_get).
4. If it reads an application pointer: use the `Bus` received, and let the error come back up as `BusFault` (it becomes `KernelStop::BusFault`).
5. Add its name in [`svcNames.ts`](code:web/src/svcNames.ts) and in the table of the [reference](../../reference/system-calls.md).
6. Tests: a case in [`kernel/tests.rs`](code:src/kernel/tests.rs) and, if it is visible from an application, in a test application in [`tests/apps/src/`](code:tests/apps/src/).
