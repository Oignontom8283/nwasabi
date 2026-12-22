---
title: "Models and memory map"
description: "The N0110, N0115 and N0120 models, firmware layouts, the memory map, flash slots and SRAM."
---

# Models and memory map

## The models

| Model | Processor | SRAM (start) | Apps flash (start) |
|---|---|---|---|
| N0110 | Cortex-M7, 192 MHz | `0x2000_0000` | `0x9020_0000` |
| N0115 | Cortex-M7, 192 MHz | `0x2000_0000` | `0x9020_0000` |
| N0120 | Cortex-M7, 540 MHz | `0x2400_0000` | `0x9018_0000` |

The model is chosen in Settings, with `--model` on the command line, or with the `model` option of the
[session protocol](./session-protocol.md). The speed can follow the model, follow a chosen frequency, or be unlimited.

## Firmware layouts

- **`24`** (default): the layout measured on real devices (N0110 on 24.11.0, N0115 on 24.3.0, N0120 on 23.2.6).
- **`26.4.0`**: the layout of the recent official system. Some apps that guess the model from memory are wrong on N0110
  and N0115 with this layout.

## The memory map

| Area | Start | Size | Contents |
|---|---|---|---|
| External flash | `0x9000_0000` | 8 MiB | system and installed apps |
| SRAM | start of the model | `0x40000` (256 KiB) | stack, heap, app data |
| Kernel | in the SRAM | `0x1000` | system structures, inaccessible to the app |

## The two flash slots

The external flash is split into two **slots** of 4 MiB: slot A at `0x9000_0000`, slot B at `0x9040_0000`. Each one can hold
a firmware, followed by the area for external apps (which ends at `0x903f_0000` for slot A, `0x907f_0000` for B). The device
runs only one of them, the **active slot** (`active_slot` setting): apps are installed in the area of that slot.

Start of the apps area, depending on the firmware layout:

| Layout | N0110 | N0115 | N0120 |
|---|---|---|---|
| `24` (measured devices) | `0x9057_0000` (slot B active) | `0x9017_0000` (slot A active) | `0x9059_0000` (slot B active) |
| `26.4.0` | `0x9020_0000` (slot A) | `0x9020_0000` (slot A) | `0x9018_0000` (slot A) |

With the other slot active, the addresses are shifted by `0x40_0000`. A program placed in flash separately (see [`.nfd`](./formats/nfd.md))
cannot overlap the active slot's firmware or the installed apps.

## In the SRAM

The layout is the system's:

- the storage buffer (`0xA800` bytes, 42 KiB) is at `SRAM + 0x657c`; this is where the files live
  ([formats](./formats/nfs.md));
- app memory goes from `SRAM + 0x118a4` to `SRAM + 0x37000`;
- the top of the process stack is at `SRAM + 0x3eff8`.

The session command
`regions` returns them. Any read or write outside a declared area causes an access fault
([fault registers](../guide/debug-in-emulator.md#fault-registers)).
