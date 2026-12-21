---
title: "Going back in time"
description: "Nwasabi's deterministic history: restore points of the processor, the kernel and the RAM, input journal, replay, reverse execution and the cases where it is reset to zero."
---

# Going back in time

::: tip In short
Going back in time means **reloading a photo** of the device, then **replaying** up to the wanted moment. This works because emulation is deterministic: same inputs, same result.
:::


Emulation is **deterministic**: the same start and the same inputs always give the same sequence. Going backward therefore means **restoring a restore point** then **replaying** up to the wanted instruction. `session/history.rs` does this while recording nothing but a few
copies and the journal of the host's inputs.

## What is kept

```mermaid
classDiagram
  class History {
    interval : 250,000 instructions
    capacity : 100 points
    checkpoints : queue of Checkpoint
    inputs : input journal
    flash_cursor
  }
  class Checkpoint {
    cycles
    cpu : Cpu (instruction cache included)
    kernel : Kernel (screen, keyboard, time, waits)
    memory : VolatileImage (everything but flash)
    frames
  }
  class Input {
    cycles
    request : a key or a passage of time
  }
  History "1" o-- "*" Checkpoint
  History "1" o-- "*" Input
```

On a timeline, this gives:

```mermaid
flowchart LR
  c0["restore point<br/>cycle 0"] --> c1["point<br/>250,000"] --> c2["point<br/>500,000"] --> c3["point<br/>750,000"] --> now(["now<br/>≈ 900,000"])
  k1(("key OK")) -.-> c1
  k2(("key ↓")) -.-> c3
```

The points are **photos** of the device; the keys in the journal are the **only inputs** from the outside: with both, the execution can be redone identically.

- **Restore points**: a copy of the processor (instruction cache included), of the kernel (screen, keyboard, time, waits…) and of **volatile** memory (all the areas that are not flash: RAM, simulated registers). A point is taken every
  **250,000 instructions** (`DEFAULT_INTERVAL`) and **100** are kept (`DEFAULT_CAPACITY`): the history covers `250,000 × 100 = 25 million instructions`. `history start` accepts other values (`interval` of at least 1000, `capacity` between 2 and 2000).
- **The journal**: each command that is a host **input** (`key`, `advance`) is recorded with the cycle counter at which it happened. Inputs older than the oldest restore point are dropped (`inputs.retain`).
- **Flash is not copied**: `flash_changed_since(cursor)` detects that it changed (files written by the application, programming by `svc` 30 and 32). In that case, everything before is no longer replayable: the points and the journal are emptied.

`history_slice()` forces the next execution slice not to go past the time of the next point: `Session::run` cuts its slices accordingly, so as never to miss one.

## Going back: `restore_before` and `replay_to`

To go to the moment `target`: take the **closest photo before it**, then **replay** up to `target`.

```mermaid
sequenceDiagram
  participant S as Session
  participant H as History
  participant E as Emulator
  S->>H: restore_before(target)
  H->>E: restore the most recent point with cycles ≤ target<br/>(processor, kernel, volatile memory)
  Note over E: restore_volatile empties the instruction cache
  S->>E: replay_to(target)
  loop until cycles = target
    S->>E: apply the journal inputs at their moment
    S->>E: run (breakpoints and watchpoints suspended)
  end
  E-->>S: exact state at the moment "target"
```

1. **`restore_before(target)`** looks, from the most recent to the oldest, for the restore point with `cycles <= target`, restores processor, kernel and memory, and the frame counter;
2. **`replay_to(target, scan)`** replays instruction after instruction: the journal **inputs** are applied at the right moments, **breakpoints and watchpoints are suspended** (`suspend_debugging`), to rebuild the state exactly.
   If `scan` is given, it collects every stop that a breakpoint or watchpoint **would have** caused, with its moment (used by `reverse_continue`). A guard of **100,000 rounds with no progress** (`STALL_LIMIT`) prevents going around in circles.

### `reverse_continue`: searching backward

```mermaid
flowchart TD
  A(["reverse_continue"]) --> B["upper = current cycles"]
  B --> C{"A restore point<br/>strictly before upper?"}
  C -- no --> D["go to the oldest point<br/>stop = history_start"]
  C -- yes --> E["restore that point (start)"]
  E --> F["replay start → upper − 1,<br/>points active, noting<br/>each stop they would have caused"]
  F --> G{"A noted stop<br/>before upper and before now?"}
  G -- yes --> H["go to the most recent of these stops"]
  G -- no --> I["upper = start"]
  I --> C
```

Commands that follow from it:

| Command | Effect |
|---|---|
| `step_back` | one instruction backward: `history_to(c − 1)` (`restore_before` then `replay_to`); refuses at cycle 0 |
| `history_goto` | goes back to the given moment (in instructions) |
| `reverse_continue` | goes up **from restore point to restore point**: for each interval, restores the point then replays up to the starting moment while **noting where a breakpoint or watchpoint would have stopped** the execution (points are re-enabled for this sweep); goes to the most recent earlier stop, otherwise to the oldest point (`stop.kind = history_start`) |

At the start of the history, GDB receives `replaylog:begin` ("we cannot go back any further").

## Moving forward again: `history_fork`

When you have gone back and then **move forward** (`run`, `step`, `key`…), **what was recorded afterward will not happen any more**: it is another path. `history_fork` cuts the journal and the restore points at the current moment before execution restarts. The history then continues
from that place.

## What resets to zero: `effect_of`

Each session command is classified by `effect_of(cmd)`:

| `Effect` | Commands | Consequence |
|---|---|---|
| `Input` | `key` (`press`, `release`), `advance` | **recorded** for replay; **except `key` as `tap`** (default), which runs instructions during the press and therefore resets the history to zero |
| `Forward` | `run`, `step`, `step_source`, `step_back`, `reverse_continue`, `history_goto` | moves the execution forward (handled by the command itself) |
| `None` | reads: `cpu`, `regions`, `memory_read`, `changes`, `disasm`, `symbol`, `backtrace`, `fs_list`, `settings_get`, `dump`…, breakpoints, **and all source-level debugging** (`debug_info`, `line_at`, `source_lines`, `break_line`, `break_function`, `frames`, `locals`, `globals`, `eval`, `assign`, `ptype`, `export_elf`) | no effect |
| `Reset` | **everything else**: `memory_write`, `cpu_set`, `load`, `launch`, `fs_write`, `flash_load`, `settings_set`… | the history **restarts from zero** (a new point is taken right away) |

`eval` and `assign` are classified `None` but **report themselves** whether they modified the device (assignment, function call) and then trigger `history_reset`: pure-read expressions therefore do not cost the history.
Any command unknown to `effect_of` is `Reset` by default — a rule of caution: better to lose the history than keep a wrong one.

## In the code

| Where | What |
|---|---|
| [`History`](code:src/session/history.rs#History), [`Checkpoint`](code:src/session/history.rs#Checkpoint), [`Input`](code:src/session/history.rs#Input) | the structures |
| [`take`](code:src/session/history.rs#take), [`due`](code:src/session/history.rs#due) | taking a restore point |
| [`restore_before`](code:src/session/history.rs#restore_before), [`replay_to`](code:src/session/history.rs#replay_to) | going back |
| [`step_back`](code:src/session/history.rs#step_back), [`history_goto`](code:src/session/history.rs#history_goto), [`reverse_continue`](code:src/session/history.rs#reverse_continue) | the commands |
| [`history_fork`](code:src/session/history.rs#history_fork), [`history_reset`](code:src/session/history.rs#history_reset), [`history_record`](code:src/session/history.rs#history_record) | maintaining the journal |
| [`effect_of`](code:src/session/history.rs#effect_of) | **the table that classifies each command** |
| [`snapshot_volatile`](code:src/memory/mod.rs#snapshot_volatile), [`restore_volatile`](code:src/memory/mod.rs#restore_volatile) | the memory photos |
| [`suspend_debugging`](code:src/emulator/mod.rs#suspend_debugging) | ignoring the points during a replay |

## Why photos rather than recording every instruction

Recording every write (an "undo log") would cost memory and time **at every instruction**, even when nobody goes back. Photos only cost one point every 250,000 instructions, and the **replay** takes advantage of emulation being deterministic: everything that happened between two photos can be recomputed. It is the same trade-off as in reverse debuggers (rr, UDB), on a much simpler scale.

## Why `effect_of` classifies **as Reset by default**

A command unknown to the table is assumed to modify the device: **better to lose the history than keep it wrong**. This is the most important rule of the page: when you add a command that changes nothing, you must **declare** it (`Effect::None`), otherwise it empties the history at every call.

## To modify

- **Add a read command**: put it in [`effect_of`](code:src/session/history.rs#effect_of) with `Effect::None`. The test of the table is in [`session.rs`](code:tests/session.rs).
- **Change the frequency or the capacity**: [`DEFAULT_INTERVAL`](code:src/session/history.rs#DEFAULT_INTERVAL) and [`DEFAULT_CAPACITY`](code:src/session/history.rs#DEFAULT_CAPACITY); the memory used is `capacity × size of a photo` (a photo only contains the allocated RAM pages).
- **Put state in the kernel or the processor**: it must be in the `Clone` (see [The kernel](../kernel/index.md#making-changes)), otherwise going back would lose it.
