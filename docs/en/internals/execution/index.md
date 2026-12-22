---
title: "Cooperative execution"
description: "Emulator::run, the stop reasons, the instruction budget, breakpoints, step-by-step execution, the execution profile, app installation and launch."
---

# Cooperative execution

::: tip In short
The emulator is **cooperative**: it advances the app until the host has to step in (frame ready, wait, breakpoint, fault…), then **gives control back** and says why. It never sleeps and never looks at the time.
:::


`Emulator` brings together a device (`DeviceImage`: memory, profile), a processor (`Cpu`), the simulated kernel (`Kernel`) and the file system (`Storage`). It **never** sleeps and reads **no clock**: it advances the app **up to a point where the host has to step in**, and says why. It is up to the host to make time pass (`Kernel::advance_time`) and to give the keys.

## Getting started

```mermaid
flowchart LR
  A["Emulator::new / with_profile<br/>device + kernel + files"] --> B["install_nwa(nwa, data)"]
  B --> C["link for the free zone<br/>(link, app_layout)"]
  C --> D{"Overlaps a flash segment<br/>already placed?"}
  D -- yes --> X(["Error: EmulatorError::Flash"])
  D -- no --> E["install in flash<br/>protect firmware and apps<br/>keep the bytes of the .nwa"]
  E --> F["launch()"]
  F --> G(["ready: pc = _start"])
  H["install_flash(segments)<br/>(.nfd, after the app)"] -.-> E
```

1. **`Emulator::with_profile(profile, config)`** builds the device, the kernel and the file system; **`new(model)`** uses the model's default profile.
2. **`install_nwa(nwa, external_data)`** links the `.nwa`, refuses to let it overlap a flash segment already placed, installs it, protects the firmware and the apps (`kernel.flash_protected_end`), keeps the bytes (`AppSource`) so as to be able to **link it again** if the device changes (profile, slot), then calls `launch`.
3. **`install_flash(segments)`** places bytes in flash at fixed addresses ([`.nfd`](../../reference/formats/nfd.md)); they cannot overlap the firmware or an installed app.
4. **`launch()`** (re)starts: `clear_access`, `scb::reset`, forgotten waits, `Cpu::new()`, `sp` = the profile's process stack, `lr` = end stub `| 1`, `pc` = `_start`, heap set on the app's heap region. Refuses in exam mode (`EmulatorError::ExamMode`).

## `Emulator::run(max_instructions) -> RunStop`

`run` and `step` are the two entry points. `RunStop`:

| `RunStop` | Meaning |
|---|---|
| `Frame` | the frame is ready: the host displays it |
| `Sleep { ms }` | the app sleeps; virtual time has already advanced |
| `WaitEvent { remaining_ms }` | the app waits for a key; the host must make time pass or press a key before running again |
| `Exited(code)` | `main` returned |
| `Reset` | the app asked for a restart |
| `HomePressed` | the user left the app |
| `Budget` | `max_instructions` is used up |
| `Watchpoint(WatchHit)` | a watchpoint "with stop" was hit; the stop is just **after** the access |
| `Breakpoint { pc }` | execution reached an instruction where the host set a breakpoint (**not yet executed**) |
| `Fault(Fault)` | the app stopped on a fault (`Bus`, `Unimplemented`, `UsageFault`, `Breakpoint`, `WaitForInterrupt`, `UnknownSvc`) |

## Inner loop: `run_inner`

Here is what `run` does at each call. Diamonds are questions, rectangles are actions, and rounded shapes are the **exits** (what the host receives).

```mermaid
flowchart TD
  start([run_inner]) --> home{"Home key<br/>requested?"}
  home -- yes --> outHome(["RunStop::HomePressed"])
  home -- no --> mode["step by step =<br/>a watchpoint exists<br/>OR (breakpoints exist<br/>AND debugging not suspended)"]
  mode --> budget{"Is there<br/>budget left?"}
  budget -- no --> conv
  budget -- yes --> choose{"step by step?"}
  choose -- yes --> one["slice = 1 instruction"]
  choose -- no --> prof{"Profile started?"}
  prof -- yes --> slice["slice ≈ 509 instructions<br/>(length slightly variable)"]
  prof -- no --> all["slice = the whole remaining budget"]
  one --> brk{"pc has a breakpoint<br/>and we are not resuming from it?"}
  brk -- yes --> outBrk(["RunStop::Breakpoint<br/>(before executing the instruction)"])
  brk -- no --> pcw["memory.set_watch_pc(pc)"]
  pcw --> run
  slice --> run
  all --> run
  run["cpu.run(memory, kernel, slice)"] --> sample{"stop = Budget<br/>and profile started?"}
  sample -- yes --> add["profile sample<br/>at address pc"]
  sample -- no --> watch
  add --> watch{"A watchpoint<br/>with stop was hit?"}
  watch -- yes --> outWatch(["RunStop::Watchpoint<br/>(just after the access)"])
  watch -- no --> more{"stop ≠ Budget?"}
  more -- yes --> conv
  more -- no --> budget
  conv["Convert the last Stop into a RunStop<br/>(kernel.take_stop() for Requested)"] --> outEnd([RunStop returned to the host])

  classDef sortie fill:#e4f2c9,stroke:#74ad3a,color:#1b3a00
  class outHome,outBrk,outWatch,outEnd sortie
```

Points to remember:

- **No breakpoints, no watchpoints: execution in bulk**. `Cpu::run` receives the whole budget, and the instruction cache does the rest. As soon as a point exists, emulation goes **instruction by instruction**: slower, but exact.
- **`resume_from`**: the breakpoint where we just stopped does not apply twice in a row to the same instruction; `stopped_at_breakpoint` and `resume_point`/`set_resume_point` save it when the debugger runs code for itself (calling a function from an expression: [Expressions](../debugging/expressions.md)).
- **Conditional breakpoints**: `Condition { register, compare, value }` with `Compare`: `==`, `!=`, `<`, `<=`, `>`, `>=` (unsigned) and `&` (at least one bit in common). The register is `r0`–`r12`, `sp`, `lr` or `pc`.
- **`suspend_debugging`**: during a replay of the history, breakpoints and watchpoints are ignored without being removed.
- **A profile slice of variable length**: `PROFILE_SLICE (509) + (cycles >> 3) % 31`. A fixed length would always land on the same place in a loop and skew the sampling.

## The execution profile

`start_profile` activates one counter per address: at the end of each slice, the address `pc & !1` gains a sample. `profile_samples` / `stop_profile` return `(address, count)`. The session groups them by function (addresses without a name in blocks of 256 bytes) and by address. An app that waits for the screen or the keyboard executes too few instructions to be profiled.

## Step by step

`step()` executes **one** instruction (`resume_from = pc` then `run(1)`) **even if a breakpoint is set on it**, and returns its `RunStop`. The "step over" and "step out" steps, as well as the source steps, are done **by the session** from `step` and temporary breakpoints, not by the emulator: see [Session](../debugging/session.md).

## Memory usage

`usage()` measures the heap (reserved range, `brk` limit, highest address written) and the stack (reserved range, lowest address written, current `sp`) from the memory's access flags, at a granularity of 32 bytes.

## Faults

When stopping on a fault, `Emulator` calls `scb::record` ([Device](../memory/device.md#fault-registers)) with the address of the faulting instruction (`cpu.fault_pc`, or that of the `svc` for a fault caused by a system call pointer).

## In the code

| Where | What |
|---|---|
| [`src/emulator/`](code:src/emulator/) | `mod.rs` (the device and its execution), `arrets.rs` (faults, conditions, stop reasons), `erreur.rs` (the errors), `usage.rs` (heap and stack) |
| [`Emulator`](code:src/emulator/mod.rs#Emulator) | the structure: device, processor, kernel, files, breakpoints |
| [`with_profile`](code:src/emulator/mod.rs#with_profile), [`install_nwa`](code:src/emulator/mod.rs#install_nwa), [`install_flash`](code:src/emulator/mod.rs#install_flash), [`launch`](code:src/emulator/mod.rs#launch) | getting started |
| [`run`](code:src/emulator/mod.rs#run), [`step`](code:src/emulator/mod.rs#step), [`run_inner`](code:src/emulator/mod.rs#run_inner) | the execution |
| [`RunStop`](code:src/emulator/arrets.rs#RunStop), [`Fault`](code:src/emulator/arrets.rs#Fault) | what is returned to the host |
| [`Breakpoint`](code:src/emulator/arrets.rs#Breakpoint), [`Condition`](code:src/emulator/arrets.rs#Condition), [`Compare`](code:src/emulator/arrets.rs#Compare) | the breakpoints |
| [`PROFILE_SLICE`](code:src/emulator/mod.rs#PROFILE_SLICE), [`start_profile`](code:src/emulator/mod.rs#start_profile) | the profile |
| [`usage`](code:src/emulator/mod.rs#usage) | heap and stack measurement |
| [`debug_info`](code:src/emulator/mod.rs#debug_info) | the DWARF, read on demand and kept |

## Why cooperative

- **A single caller decides**: `run` gives control back at **every** event that interests the host, with the reason. There is no thread, no callback, no clock: the host chooses how much time passes, when to display, when to wait.
- **Bulk execution is the default path**, step by step the **slow but exact** path: a breakpoint or watchpoint can only be detected between two instructions, so we impose `slice = 1` only when necessary.
- **Breakpoints stop *before* the instruction** and watchpoints *after* the access: this is GDB's convention, and it is what allows **resuming** without re-executing (`resume_from`).

## To modify

- **A new stop** (for example a new cause for giving control back): a variant of [`RunStop`](code:src/emulator/arrets.rs#RunStop) **and** its conversion to JSON ([`views::stop`](code:src/session/views.rs#stop) and [`debug::stop_json`](code:src/session/debug.rs#stop_json)), otherwise the host will see it as an unknown stop.
- **A new type of breakpoint condition**: [`Compare`](code:src/emulator/arrets.rs#Compare) and [`Compare::parse`](code:src/emulator/arrets.rs#parse), then the `break` command of the [session](../debugging/session.md).
- **If you touch `run_inner`**: reread the diagram above; the most fragile cases are "we resume from a breakpoint" (`resume_from`) and "a watchpoint hits on the last instruction of a slice".
- **Tests**: [`emulator_apps.rs`](code:tests/emulator_apps.rs), [`debugger.rs`](code:tests/debugger.rs), [`emulator_nested.rs`](code:tests/emulator_nested.rs).
