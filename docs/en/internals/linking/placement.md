---
title: "Layout in flash and RAM"
description: "The link script order reproduced by Nwasabi, the computation of alignments, the initial copy of .data, the placement of .bss and the commons, the heap and the capacity checks."
---

# Layout in flash and RAM

::: tip In short
The layout decides the **order** of the sections in flash and in RAM. It follows the order of the official link script: if the order differed by one byte, the addresses would no longer be the same.
:::


`linker.rs::layout` reproduces the **link script** of the official flashing tool: same order, same alignments, so same addresses.

## Classes and rank

Each live section receives a **class** (`Class`) and a **rank** (`classify`, `named_class`):

| Class | Sections | Rank |
|---|---|---|
| `ApiLevel`, `Name`, `Icon` | `.rodata.eadk_api_level`, `.rodata.eadk_app_name`, `.rodata.eadk_app_icon` | 0 |
| `Text` | `.text` (rank 0), `.text.*` (1), other executable sections (2, "orphans") | |
| `Rodata` | `.rodata` (0), `.rodata.*` (1), other read-only allocated sections (2) | |
| `Data` | `.data` (0), `.data.*` (1), other allocated writable sections (2) | |
| `Bss` | `.bss` (0), `.bss.*` (1), other sections without content (2) | |

Within a class, sections are sorted by rank, then by order of appearance (object, section): first the sections named exactly `.text`, then `.text.*`, then the other sections of the same kind.

## Order in flash

```mermaid
flowchart TB
  subgraph F["Flash: from flash_start upward"]
    direction TB
    h["App header (32 bytes)<br/>API level right after the magic"]
    n["names<br/>.rodata.eadk_app_name"]
    ic["icons<br/>.rodata.eadk_app_icon"]
    t["code<br/>.text, .text.*, executable "orphan" sections"]
    r["constants<br/>.rodata, .rodata.*, orphans<br/>→ end = app_end (_eadk_app_end)"]
    d["initial copy of .data<br/>(no alignment: _start copies it byte by byte)"]
    h --> n --> ic --> t --> r --> d
  end
```

`place(cursor, ids, min_align)` aligns the whole group on the strictest alignment of its members (at least `min_align`), then each section on its own.

## RAM

```mermaid
flowchart TB
  subgraph R["App RAM: from ram_start upward"]
    direction TB
    d[".data<br/>aligned on the maximum requirement of the group (at least 4)<br/>copied from flash by _start"]
    b[".bss<br/>_bss_section_start_ram … _bss_section_end_ram<br/>zeroed by _start"]
    c["COMMON variables that are used<br/>(outside the zeroed area!)"]
    h["heap<br/>_heap_start … _heap_end = end of the reserved RAM"]
    d --> b --> c --> h
  end
```

The **copy of `.data`** lives in flash right after the constants, at `data_flash`, and runs in RAM at `data_ram`; the flash address of each `.data` section is `data_flash + (ram_address − data_ram)`.

## Capacity checks

`image_end` (the highest end in flash, `.data` copy included) must fit in `[flash_start, flash_end)`: otherwise `LinkError::FlashOverflow { needed, available }`. In the same way, `commons_end` must fit in RAM
(`RamOverflow`). The heap is never checked: it is whatever is left.

## Special case: the header size

The size that the header writes (`app_end − flash_start`) **does not count** the `.data` copy. The flashing tool, for its part, places the next app according to the **real** size of the image. If the two sizes fall in different
64 KiB sectors, the system looks for the next app in the wrong place and "loses" it. This flaw of the official format is **reproduced as is**, and reported: `LinkWarning::AppSizeMismatch` (see
[`device::list_apps`](../memory/device.md#building-installing-reading-back)).

## In the code

| Where | What |
|---|---|
| [`Class`](code:src/link/linker.rs#Class), [`classify`](code:src/link/linker.rs#classify), [`named_class`](code:src/link/linker.rs#named_class) | the rank of each section |
| [`Placer`](code:src/link/linker.rs#Placer), [`place`](code:src/link/linker.rs#place) | place a group while respecting alignments |
| [`layout`](code:src/link/linker.rs#layout) | the flash and RAM order, the symbols, the checks |
| [`LayoutParams`](code:src/link/mod.rs#LayoutParams) | the available area |
| [`DeviceImage::app_layout`](code:src/device/mod.rs#app_layout) | where these parameters come from |
| [`link_images.tsv`](code:tests/golden/link_images.tsv) | the expected image for each app of the corpus |

## Why this exact order

It is the order of the official link script: **header, names, icons, code, constants, `.data` copy**. The order inside a class (`.text` before `.text.*` before orphans) changes the addresses of functions, so the values that apps computed at compile time (tables, pointers). Reproducing them to the byte is the condition for `link_corpus` to stay green.

## To modify

- **Change a layout rule**: [`layout`](code:src/link/linker.rs#layout), then regenerate the references **only if the change is intended** (`just update-golden <folder>`), explaining the difference in the commit message.
- **Add a RAM area** (another model): the values come from the profile ([Device](../memory/device.md)), not from here.
- **A `FlashOverflow` or `RamOverflow` error**: it gives "needed" and "available"; the image size includes the `.data` copy.
