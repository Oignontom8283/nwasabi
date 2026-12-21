---
title: "The kernel"
description: "What Nwasabi provides in place of Epsilon: the Hooks trait, the stop reasons, the configuration, the virtual and host clocks, time and waiting for events."
---

# The simulated kernel

::: tip In short
The kernel is the **counter** the application talks to through `svc`. It gives back the screen, the keyboard, the time and the files. When it has to wait, it does not block: it **stops** and lets the host decide.
:::


`Kernel` (`src/kernel/`) answers in place of Epsilon when the application runs `svc`. It uses **no Epsilon code**: it reproduces the behavior that can be observed at the boundaries
(returned values, screen, keyboard, time). It implements `cpu::Hooks`: the processor hands it every `svc #N`, and it returns `Handled`, `HandledAndStop` or, never, `Raise`.

```mermaid
flowchart LR
  K(("Kernel"))
  K --> display["display<br/>320×240 RGB565 screen"]
  K --> keyboard["keyboard<br/>keys, event queue,<br/>shift/alpha, repeat"]
  K --> status["status : DeviceStatus<br/>battery, USB, brightness,<br/>FCC, serial, clearance…"]
  K --> config["config : KernelConfig<br/>clock, speed, strict_svc,<br/>standard output, random seed"]
  K --> stats["stdout, frames,<br/>svc_counts[256], svc_log"]
  K --> heap["heap (start, end), brk"]
  K --> prot["flash_protected_end<br/>what the application cannot write"]
  K --> st["stop : Option&lt;KernelStop&gt;<br/>wait : Option&lt;EventWait&gt;"]
```

## Why the kernel stops

A call that has to hand control back to the host sets a `KernelStop` and returns `HandledAndStop`; `Cpu::run` then stops on `Stop::Requested`, and the emulator reads the reason with
`take_stop()`.

| `KernelStop` | Trigger | What the host does |
|---|---|---|
| `Frame` | `eadk_display_wait_for_vblank` (svc 21) | shows the screen |
| `Sleep { ms }` | `msleep`, `usleep` (49, 50) | lets `ms` milliseconds of real time go by |
| `WaitEvent { remaining_ms }` | `eadk_event_get` (23) with no event; `remaining_ms`: time left (`None`: no end) | waits for a key or for the timeout |
| `Exited(code)` | return from `main` (private svc `0x89`) | the application is finished |
| `Reset` | svc 46 | restart requested |
| `HomePressed` | `Home` key | the user leaves the application |
| `BusFault` | a pointer passed by the application falls outside memory | fault, reported on the `svc` instruction |
| `UnknownSvc(n)` | unknown number **with** `strict_svc` | fault |

## Replaying the call instead of blocking

A wait (`event_get` with no event, `usleep` with the host clock) **does not block**: the emulator has no thread to put to sleep. The kernel does two things: it **moves `pc` back by 2 bytes** (the `svc` instruction is 2 bytes long) and it **stops**. When execution resumes, the processor lands on the same `svc` and **evaluates the condition again**.

```mermaid
sequenceDiagram
  participant A as Application
  participant K as Kernel
  participant H as Host
  A->>K: svc 23 (eadk_event_get, timeout 500 ms)
  K->>K: no event: note the start of the wait<br/>pc ← pc − 2
  K-->>H: KernelStop::WaitEvent { remaining_ms: 500 }
  H->>K: lets 200 ms go by (advance), or presses a key
  H->>A: restarts run
  A->>K: svc 23 (the same instruction, replayed)
  alt an event has arrived
    K-->>A: r0 = event, remaining time written
  else the timeout has elapsed
    K-->>A: r0 = EVENT_NONE
  else nothing yet
    K-->>H: WaitEvent { remaining_ms: 300 }
  end
```

This is what makes the wait **interruptible**, **deterministic** and **thread-free**: the whole state of the wait fits in `EventWait { started_us, timeout_ms }` (or `sleep_until_us`), and is saved in a `.nds`.

## Time

There are two clocks (`ClockMode`):

| Mode | `micros(cycles)` | Use |
|---|---|---|
| `Virtual` (default) | `cycles / cycles_per_µs + extra_us`: time moves forward with the instructions run **and** with the application's waits | tests, command line, recordings: same run, same result, never any real waiting |
| `Host` | `extra_us` only: time moves forward only through `advance_time(us)`, which the host calls with the time that really passed | the page: when paused, the application does not see time go by |

```mermaid
flowchart LR
  subgraph V["Virtual clock (default)"]
    v1["cycles run"] --> v2["÷ model MHz"] --> v3["+ wait time"] --> v4(["micros()"])
  end
  subgraph H["Host clock (the page)"]
    h1["advance(µs)<br/>given by the host<br/>= time really passed"] --> h4(["micros()"])
  end
```

`cycles_per_us` is the model's frequency in MHz (192 on N0110 and N0115, 540 on N0120), or the chosen frequency (`CpuSpeed::Custom`, `DEFAULT_CUSTOM_MHZ = 192`, at most 100,000), or the model's own for
`CpuSpeed::Max`, which puts no **limit** on the host (`limit_mhz()` returns `None`) but keeps virtual time at the model's frequency. A frame lasts `FRAME_US = 16,667 µs` (60 Hz): with the virtual clock,
`wait_for_vblank` jumps to the next multiple; with the host clock, the host sets the pace.

## Settings

`KernelConfig`: `clock`, `speed`, `custom_mhz`, `strict_svc` (an unknown call stops the application; otherwise it is counted in `unknown_svcs` and ignored, as on the device), `stdout_to_screen` (the text
of the C library's `write` is also drawn at the top of the screen) and `random_seed` (xorshift32; same seed, same sequence).

`DeviceStatus`: battery level and voltage, charging, USB, brightness (4 bits: read and written in steps of 16), clearance level (`clearance_level`), compilation flags, bootloader CRC, type of the last
restart, PCB version, serial number, address of the FCC string, processor frequency. The starting values come from the firmware profile.

## Instrumentation

- `svc_counts[n]` counts each number (the page's statistics);
- `svc_log` (started on demand) keeps the **last 2000** calls: number, address of the `svc`, `r0`–`r3` on entry, `r0` on return, current frame (`SvcLog::CAPACITY`);
- `stdout` keeps at most 1 MiB (`MAX_STDOUT`).

## Saving the state

`state.rs` implements `to_state` and `restore_state`: screen, keyboard (held keys, pending events, repeat), time, counters, randomness, heap, wait in progress, settings. Only `stop` is missing: it is always
consumed before the host takes control again. The screen is saved as `raw16` (two bytes per pixel) or as `rle16` (a repeat count on two bytes, then the pixel), whichever is shorter. If reading fails, the kernel is not
modified.

## Pages

- [System calls](./system-calls.md)
- [Screen and font](./screen-and-font.md)
- [Keyboard and events](./keyboard.md)
- [Files](./files.md)

## In the code

The module is [`src/kernel/`](code:src/kernel/):

| File | Role | Where to look |
|---|---|---|
| [`mod.rs`](code:src/kernel/mod.rs) | the state, the configuration, time | [`Kernel`](code:src/kernel/mod.rs#Kernel), [`KernelStop`](code:src/kernel/mod.rs#KernelStop), [`KernelConfig`](code:src/kernel/mod.rs#KernelConfig), [`ClockMode`](code:src/kernel/mod.rs#ClockMode), [`micros`](code:src/kernel/mod.rs#micros), [`next_event`](code:src/kernel/mod.rs#next_event) |
| [`svc.rs`](code:src/kernel/svc.rs) | the handling of each call | [`handle`](code:src/kernel/svc.rs#handle), [`on_svc`](code:src/kernel/svc.rs#on_svc) |
| [`display.rs`](code:src/kernel/display.rs) | the screen | [`Display`](code:src/kernel/display.rs#Display), [`Rect`](code:src/kernel/display.rs#Rect), [`draw_text`](code:src/kernel/display.rs#draw_text) |
| [`keyboard.rs`](code:src/kernel/keyboard.rs) | keys and events | [`Keyboard`](code:src/kernel/keyboard.rs#Keyboard), [`press`](code:src/kernel/keyboard.rs#press), [`Key`](code:src/kernel/keyboard.rs#Key) |
| [`event_text.rs`](code:src/kernel/event_text.rs) | the table of event texts | [`event_text`](code:src/kernel/event_text.rs#event_text) |
| [`font/`](code:src/kernel/font/) | the font | [`draw_glyph`](code:src/kernel/font/mod.rs#draw_glyph) |
| [`state.rs`](code:src/kernel/state.rs) | saving and restoring the state | [`to_state`](code:src/kernel/state.rs#to_state), [`restore_state`](code:src/kernel/state.rs#restore_state) |
| [`tests.rs`](code:src/kernel/tests.rs) | unit tests | |

## Why it is done this way

- **The kernel implements `Hooks`** ([`impl Hooks for Kernel`](<code:src/kernel/svc.rs#~impl Hooks for Kernel>)): the processor does not know there is a kernel. Another `Hooks` could be plugged in (for example to test the processor alone, as the QEMU vectors do).
- **An `svc` never blocks**: a wait sets a [`KernelStop`](code:src/kernel/mod.rs#KernelStop) and **moves `pc` back**. A sleeping thread would have required a second thread or an outside state machine; with replay, the state of the wait fits in a few fields that can be **saved** (`.nds`) and **copied** (restore points).
- **The kernel does not write to the device's memory by its own paths**: it uses the `Bus` it is given, so its accesses are tracked and observable like the application's.
- **No dependency on the hardware**: the screen is an array of `u16`, not a surface; the host reads it and draws it.

## Making changes

- **Adding a system call**: see [System call implementation](./system-calls.md#making-changes).
- **Adding state to the kernel**: the field must also be in [`to_state`](code:src/kernel/state.rs#to_state) and [`restore_state`](code:src/kernel/state.rs#restore_state), otherwise a `.nds` or a step back in the history would lose that information. The kernel is `Clone` (this is how the history copies it): a field that cannot be cloned is a design problem.
- **Changing time**: everything goes through [`micros`](code:src/kernel/mod.rs#micros); never read a real clock in the core.
- **Tests**: [`kernel/tests.rs`](code:src/kernel/tests.rs), [`session.rs`](code:tests/session.rs), [`emulator_apps.rs`](code:tests/emulator_apps.rs).
