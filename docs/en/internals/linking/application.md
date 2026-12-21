---
title: "App and ELF export"
description: "The 32-byte app header, installation in flash, the DWARF debug information kept with its relocations, and the executable ELF given to GDB."
---

# App and ELF export

## The app header

The first 32 bytes of the image (`structures::AppHeader`, `APP_HEADER_SIZE`):

| Offset | Word | Content |
|---|---|---|
| 0 | `header` | magic `0xDEC0BEBA` |
| 4 | `api_level` | `.rodata.eadk_api_level` |
| 8 | `name_offset` | position of the name (zero-terminated string), from the start of the app |
| 12 | `icon_size` | size of the icon |
| 16 | `icon_offset` | position of the icon |
| 20 | `entry_offset` | position of `_start`, **without the Thumb bit** ("even offset": the GNU link script reads the address without it, the system adds it) |
| 24 | `size` | size according to the header: `app_end − flash_start` (without the `.data` copy) |
| 28 | `footer` | magic `0xDEC0BEBA` |

`AppHeader::is_valid` requires both magics. The offsets are **relative to the start of the app**. The icon is an image in NWI format, kept raw.

## Installation

`DeviceImage::install` writes the image after the apps already installed, pads it with `0xFF` up to the end of the 64 KiB sector, and updates the next free position. The app must have been linked with the
`LayoutParams` of `app_layout()`: `flash_start` must match the free address (otherwise `DeviceError::WrongPlace`). An app that changes model or firmware layout is therefore **linked again** (this is what
`Emulator::install_nwa` does when the profile changes).

## Debug information

The `.debug_*` sections of the app do not go into the image: they have **no address**. `link/linker.rs` gathers them in `LinkedApp::debug` (`DebugSection { name, data }`) **with their relocations already applied**:

- a relocation that targets **code** receives its final address;
- one that targets **another debug section** equals an offset in that section;
- one that targets code **removed** at link time equals 0: the DWARF reader then ignores the function;
- the **Thumb bit** of functions is not added: DWARF gives even addresses.

The reader ([Debug information](../debugging/dwarf.md)) then works on bytes that are already "linked": it does not need to know about relocations.

## ELF export for GDB

`LinkedApp::to_elf()` (`link/export.rs`, the `nwasabi-cli link --elf` command, the "Download the application's ELF" button of the GDB view, the `export_elf` session command) writes the linked app in the **executable ELF** format that GDB expects from `file app.elf`: one
section per placed section (`.text`, `.rodata`, `.data`, `.bss`, with their run-time addresses, flags `ALLOC`/`WRITE`/`EXECINSTR`), the **symbol table**, and the `.debug_*` sections (without address). GDB reads the symbols and the DWARF there at the
final addresses; **the code and the run-time data come from Nwasabi** through the `target remote` connection.

The addresses depend on the model and the firmware (layout `24` or `26.4.0`): an ELF produced for one layout is not valid for the other.

## In the code

| Where | What |
|---|---|
| [`AppHeader`](code:src/structures/app.rs#AppHeader), [`APP_MAGIC`](code:src/structures/app.rs#APP_MAGIC) | the header |
| [`run`](code:src/link/linker.rs#run) (end) | writing the header and the warnings |
| [`debug_sections`](code:src/link/linker.rs#debug_sections) | the `.debug_*` sections with relocations applied |
| [`DebugSection`](code:src/link/mod.rs#DebugSection), [`LinkedApp::debug`](code:src/link/mod.rs#LinkedApp) | their container |
| [`to_elf`](code:src/link/export.rs#to_elf) | the export for GDB |
| [`DeviceImage::install`](code:src/device/mod.rs#install) | installation in flash |
| [`list_apps`](code:src/device/apps.rs#list_apps) | reading back like Epsilon |
| [`export_elf`](<code:src/session/source.rs#~"export_elf">) | the command that exports the ELF |

## Why the debug relocations are applied at link time

A DWARF file is full of addresses that are worth nothing before linking. Applying them **once** here (and not in the DWARF reader) keeps the reader simple and makes the ELF exported for GDB contain the **same** bytes as what Nwasabi reads: GDB and the page see exactly the same lines.

## To modify

- **One more field in the header**: [`AppHeader`](code:src/structures/app.rs#AppHeader) (encoding and decoding together), the writing in `run`, [`list_apps`](code:src/device/apps.rs#list_apps) and the [specification](../memory/device.md); the official tool only reads the fields it knows: do not add any without a reason.
- **One more debug format** (compressed DWARF, for example): first here ([`debug_sections`](code:src/link/linker.rs#debug_sections) would have to decompress), not in [`debuginfo`](code:src/debuginfo/mod.rs).
