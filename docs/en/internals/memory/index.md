---
title: "Emulated memory"
description: "The memory module: lazily-paged regions, access permissions, the fast access path, tracking of lines read, written and executed, dating of changes and snapshots."
---

# Emulated memory

::: tip In short
Memory is an **address space split into regions** (flash, RAM…), with permissions per region. It allocates only the pages that are touched, **records** what is read, written and executed, and can take **photos** of the RAM.
:::


`Memory` is what the processor sees through the `cpu::Bus` trait, and what the host inspects. It is only a **32-bit address space** split into
**regions**, with no peripheral at all: everything that looks like a hardware register is simulated by memory content (see
[Device](./device.md)).

## Regions

A region (`RegionSpec`) has a name, a base, a size, permissions (`Perms { read, write, execute }`), a kind (`RegionKind`: `Flash`, `Ram` or
`Reserved`) and a fill byte. The usual permissions are `READ_EXECUTE` (flash), `READ_WRITE_EXECUTE` (RAM), `READ_ONLY` (fault registers)
and `NONE` (kernel SRAM). `add_region` refuses (`MemoryError::BadRegion`) a region of size zero, whose base or size are not multiples of 4 KiB or which goes past 4 GiB, and (`Overlap`) a region that overlaps another.

- **Lazy pages**: a region allocates memory only for the 4 KiB pages (`PAGE_SIZE`) that are touched. An empty 8 MiB flash costs nothing; what
  is read in an unallocated page is the fill byte (`0xFF` for flash, the value of `DeviceOptions::ram_fill` for RAM).
  `allocated_pages(region)` measures the real consumption.
- **Finding the region**: `find(address, len)` first tries the **last two regions used** (`last`, `previous`): a program mostly alternates
  between its stack or heap (RAM) and its constants (flash), and the most recent one is tried first. Otherwise, a linear search.
- **Two kinds of access**: those **of the program** (through `Bus`: they check permissions, mark lines, trigger watchpoints) and those **of
  the host** (`read_bytes`, `write_bytes`, `read_u32`, `fill`…: they ignore permissions, mark nothing, do not count as program activity).
  Only the host builds the device image or reads its content without distorting the measurements.

## Path of a program access

Every read or write by the processor goes through a region and permission check, then leaves **traces** (marked lines, watching). Here are the two paths.

### Read (and instruction fetch)

```mermaid
flowchart TD
  A(["read_access(address, fetch)"]) --> B{"Does a region contain<br/>the whole access?"}
  B -- no --> E1(["BusFault::Unmapped"])
  B -- yes --> C{"fetch?"}
  C -- yes --> D1{"execute permission?"}
  C -- no --> D2{"read permission?"}
  D1 -- no --> E2(["BusFault::AccessDenied"])
  D2 -- no --> E2
  D1 -- yes --> F["read the bytes"]
  D2 -- yes --> F
  F --> G["mark the 32-byte line<br/>EXECUTE if fetch, otherwise READ"]
  G --> H{"Data read<br/>and watchpoint?"}
  H -- yes --> I["watches.check(...)"]
  H -- no --> OK(["bytes returned"])
  I --> OK

  classDef arret fill:#fde2e2,stroke:#d9534f,color:#5a0000
  class E1,E2 arret
```

### Write

```mermaid
flowchart TD
  A(["write_access(address, bytes)"]) --> B{"Does a region contain<br/>the whole access?"}
  B -- no --> E1(["BusFault::Unmapped"])
  B -- yes --> C{"write permission?"}
  C -- no --> E2(["BusFault::AccessDenied"])
  C -- yes --> D["tick += 1"]
  D --> E{"Is the line marked EXECUTE?<br/>(code has been run here)"}
  E -- yes --> F["code_epoch += 1<br/>→ the instruction cache will be emptied"]
  E -- no --> G
  F --> G["write the bytes<br/>mark WRITE<br/>date the line with tick"]
  G --> H{"Watchpoint?"}
  H -- yes --> I["watches.check(...)"]
  H -- no --> OK(["write done"])
  I --> OK

  classDef arret fill:#fde2e2,stroke:#d9534f,color:#5a0000
  class E1,E2 arret
```

`read_block` and `write_block` (used by system calls: pixels, texts, files) have a **fast path**: a single block copied page by page
when the whole block fits in a region that allows it **and** no watchpoint exists; otherwise they fall back to byte-by-byte access, which produces
exactly the same faults and the same observations.

## Line tracking

Each region keeps, for each **32-byte line** (`LINE_SIZE`), a byte of flags: `READ` (1), `WRITE` (2), `EXECUTE` (4). They are used for:

- the memory usage map (`usage`: heap and stack, highest written address of the heap, lowest of the stack, `access_extent`);
- the detection of **modified code** (`code_epoch`);
- the inspection of "touched" bytes in the page's memory editor;
- the access maps saved in a `.nds` state (`access_map`, `set_access_map`).

`clear_access` clears the flags (at each restart). Tracking is done at the line grain: the stack measurement is therefore exact to within 32 bytes.

## Dating and changes

A `tick` counter increases on every write. Each written line keeps the date of its last write (the `stamps` vector exists only from the first write
in the region). `change_cursor()` returns the current counter, and `changes_since(cursor)` returns the `ChangedRange` ranges modified since then, **merged per region** and sorted
by address. This is how the page re-reads only what has changed. `flash_changed_since` detects a write to flash (files written by the application): the history
concludes from it that what precedes can no longer be replayed.

## Snapshots

`snapshot_volatile()` copies the allocated pages of **all the regions that are not flash** (`VolatileImage`, `bytes()` gives its weight);
`restore_volatile` puts them back and **empties the instruction cache** (`code_epoch += 1`), because executable RAM may have changed. The access flags are not
restored. These snapshots are the basis of the restore points of the [history](../debugging/history.md).

## Watchpoints

`Watchpoints` watches ranges `[start, start+len)` for reading, writing or both (`WatchKind`). `check` is called by every program access when at
least one watchpoint exists; an access that overlaps the range, even partly, triggers. A hit (`WatchHit`) keeps the identifier, the address, the width (1, 2 or 4),
the direction, the value read or written and the address of the instruction (`pc`, known as long as a watchpoint exists: the emulator sets it before each instruction). Hits
accumulate in a queue limited to **4096** (`MAX_HITS`, the oldest are lost and counted in `dropped`). A watchpoint with `stop` sets a `stop_hit` that the emulator
reads after the instruction: execution stops **right after** the access. A history replay **suspends** the watchpoints without removing them.

As soon as a watchpoint exists, the fast block path is disabled and the emulator runs [instruction by instruction](../execution/index.md).

## Exclusive accesses

`allow_exclusive_accesses(false)` (the default) makes `ldrex`/`strex` refused in RAM (`FaultKind::ExclusiveUnsupported`): on the calculator, RAM is shareable and has no global
monitor. Flash accepts exclusive accesses.

## In the code

The module is [`src/memory/`](code:src/memory/):

| File | Role | Where to look |
|---|---|---|
| [`mod.rs`](code:src/memory/mod.rs) | the memory and its host API | [`Memory`](code:src/memory/mod.rs#Memory), [`add_region`](code:src/memory/mod.rs#add_region), [`snapshot_volatile`](code:src/memory/mod.rs#snapshot_volatile), [`changes_since`](code:src/memory/mod.rs#changes_since) |
| [`bus.rs`](code:src/memory/bus.rs) | the implementation of the [`Bus`](code:src/cpu/bus.rs#Bus) trait | [`read_access`](code:src/memory/bus.rs#read_access), [`write_access`](code:src/memory/bus.rs#write_access), [`block_region`](code:src/memory/bus.rs#block_region) |
| [`region.rs`](code:src/memory/region.rs) | storage of a region: pages, flags, dates | [`Region`](code:src/memory/region.rs#Region), [`Perms`](code:src/memory/region.rs#Perms), [`PAGE_SIZE`](code:src/memory/region.rs#PAGE_SIZE) |
| [`watch.rs`](code:src/memory/watch.rs) | watchpoints | [`Watchpoints`](code:src/memory/watch.rs#Watchpoints), [`check`](code:src/memory/watch.rs#check) |
| [`error.rs`](code:src/memory/error.rs) | host API errors | [`MemoryError`](code:src/memory/error.rs#MemoryError) |

## Why it is done this way

- **Lazy pages**: the external flash is 8 MiB and the SRAM 256 KiB; allocating everything for each device (and for each history **restore point**) would be wasteful. Only the touched pages exist, which makes a snapshot proportional to what the application has used.
- **Two kinds of access**: if the host (page, debugger) read through the program's path, it would mark lines as "read" and trigger watchpoints: **observing would change what is observed**. Hence `read_bytes` / `write_bytes` on the host side, which touch nothing.
- **Watchpoints and tracking are in the memory**, not in the processor: the memory sees **all** accesses (processor, kernel system calls) in one place.
- **The code epoch** is the only channel between memory and the instruction cache: see [Decoding and cache](../processor/decoding.md).

## Making changes

- **Adding a region** (for example another calculator model): [`device/map.rs`](code:src/device/map.rs#build_memory) (never directly in `Memory`). `add_region` refuses regions that overlap or are not aligned to 4 KiB: the `build_memory` tests check this for the three models.
- **Changing what tracking keeps** (for example a finer granularity than 32 bytes): [`LINE_SIZE`](code:src/memory/region.rs#LINE_SIZE), but be careful: `usage`, the access maps of a `.nds` and the page's memory editor depend on it.
- **A fast path that changes an observation** is a bug: [`block_region`](code:src/memory/bus.rs#block_region) steps aside when a watchpoint exists, so that blocks produce **the same** faults and hits as byte-by-byte access.
- **Tests**: [`memory/tests.rs`](code:src/memory/tests.rs), [`emulator_memory.rs`](code:tests/emulator_memory.rs).
