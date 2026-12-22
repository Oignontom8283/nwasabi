---
title: "The device: profiles, OS structures and fault registers"
description: "How Nwasabi builds in memory what Epsilon would leave behind after booting: firmware profiles, slots, headers, userland tables, empty file system and SCB registers."
---

# The device

::: tip In short
Since Nwasabi does not run Epsilon, it **builds the scenery** that Epsilon would leave in memory after booting: headers, tables, an empty file system. An application that looks around finds what it expects there.
:::


Nwasabi does not run Epsilon. `device/` **builds** what Epsilon would leave in memory once started (headers, userland tables, empty file system)
so that applications that look at memory find what they expect there. What these structures contain comes from observations of behavior
on devices and on published firmwares; no Epsilon code is used.

## The firmware profile

`profile/` gathers **everything that changes from one model or one Epsilon version to another** and that applications can observe. None of this is hard-coded elsewhere: the address
of the `UserlandHeader`, for example, depends on the firmware version and not only on the model.

`FirmwareProfile`: the model (`N0110`, `N0115`, `N0120`), the Epsilon version (`software_version`), the expected userland version, the commit, the security level, the size of
the signed payload, the two slots, the active slot, the size of the SRAM and of the kernel part, the address of the file system and the size of its buffer, the applications' RAM,
the initial stacks of the userland and of the kernel, the frequency in MHz, the FCC identifier, the serial number and the device name. `validate()` checks consistency: ASCII strings of the right
size, addresses in the right region, ranges that do not overlap (`ProfileError`).

Two layouts, chosen by name (`FirmwareProfile::for_layout("24", model)` or `"26.4.0"`):

| | `24` (default) | `26.4.0` |
|---|---|---|
| Source | values observed on devices (N0110 in 24.11.0, N0115 in 24.3.0, N0120 in 23.2.6) | values measured in the official firmwares of the three models |
| `UserlandHeader` | `slot + 0x10000` (N0110, N0115), `slot + 0x20000` (N0120) | `slot + 0x20000` |
| Bootloader copy in the slot | no (N0110, N0115) | yes, 64 KiB |
| Provenance (`Provenance`) | `Measured` for observations, `Derived` for what is deduced from the Epsilon 23.2.3 sources or taken from 26.4.0 | `Measured` (except `pcb_version` and serial number, which are made up) |

The difference matters: applications that guess the model from memory (those that rely on `eadkp`) get N0110 and N0115 wrong with the `26.4.0` layout, hence the default.

## The slots and the external flash

The external flash is 8 MiB at `0x9000_0000` and is shared into two **slots** of 4 MiB (`SLOT_B_OFFSET = 0x40_0000`). A slot contains, in this order: the security header (8 bytes), the kernel (with
its `KernelHeader`), possibly the bootloader copy, the userland (with its `UserlandHeader`), the area of the external applications, and the persistent bytes. The device runs **a single slot**
(`active_slot`); it is the one indicated by the `SlotInfo`, at the start of the SRAM, and whose applications area is published. Sectors are 64 KiB (`EXTERNAL_APP_SECTOR`): applications are aligned to them.

```mermaid
flowchart LR
  subgraph FL["External flash: 8 MiB at 0x9000_0000"]
    direction LR
    subgraph SA["Slot A (4 MiB)"]
      direction TB
      a1["security header (8 bytes)"] --> a2["kernel + KernelHeader"] --> a3["bootloader copy<br/>(26.4.0 layout)"] --> a4["userland + UserlandHeader"] --> a5["external applications"] --> a6["persistent bytes"]
    end
    subgraph SB["Slot B (4 MiB)<br/>= slot A shifted by 0x40_0000"]
      direction TB
      b1["same organization"]
    end
  end
  SI["SlotInfo<br/>(start of the SRAM)"] -- "points to the active slot" --> SA
```

## The structures built (`structures/`, `device/fabric.rs`)

| Structure | Magic | Content |
|---|---|---|
| `SlotHeader` (8 bytes) | | security level, size of the signed payload |
| `KernelHeader` (24 bytes) | `0xDEC00DF0` at the start and at the end | Epsilon version, commit |
| `UserlandHeader` | `0xDEC0EDFE` at the start and at the end | expected kernel version, address and size of the file system, flash and RAM regions of the applications, device name area |
| `SlotInfo` | `0xEFEEDBBA` | at the start of the SRAM: points to the active slot |
| `AppHeader` (32 bytes) | `0xDEC0BEBA` at the start and at the end | API level, offsets of the name and of the icon, entry point, size |

`write_structures` writes the two slots, the `SlotInfo` and an empty file system. After the `UserlandHeader` come the **userland function table** (offset `0x38`: the "trampoline" from which
the linker reads `eadk_display_draw_string`) and a few small **stubs** that are never Epsilon's:

| Offset | Content | Role |
|---|---|---|
| `0x40` | `svc #0x80 ; bx lr` | userland `drawString` |
| `0x44` | `b .` | userland entry point (never run: it is the application that is) |
| `0x48` | `svc #0x89 ; b .` | **return address of `main`** (`lr` at launch): end of the application |
| `0x50` | FCC string (16 bytes) | the `fcc_id` system call returns its address |

## Building, installing, reading back

`DeviceImage` gathers the `Memory`, the profile and the next free location.

- **`DeviceImage::new(profile)`**: creates the regions (see below) and writes the structures.
- **`app_layout()`** gives the linker the flash and RAM regions of the application, according to the active slot.
- **`install(app)`** writes the application to flash "like the flashing tool": after the previous ones, padded with `0xFF` up to the end of its last 64 KiB sector; it must have
  been linked with `app_layout` (otherwise `DeviceError::WrongPlace`); `DeviceError::NoRoom` if the area is full.
- **`list_apps`** reads the applications area back **like Epsilon**: the first at the start of the area, each following one at the end of the previous one (header size) rounded up to the sector; it stops at the
  first location without a valid header; in **exam mode**, all external applications are hidden. The format's flaw is reproduced: the header size does not count the copy
  of `.data`, so an application whose copy crosses a sector "loses" the next one (`LinkWarning::AppSizeMismatch`).
- **`update_profile`** rewrites the structures when the profile changes (version, slot, name…) without touching the applications or the files.

## The memory map

`build_memory(profile, ram_fill)` creates the regions: `flash_ext` (`0x9000_0000`, 8 MiB, read + execute), `sram` (start of the model, up to the kernel SRAM, read + write + execute),
`sram_kernel` (no permissions, but present), `scs` (see below), and depending on the model the internal flash: `internal_flash` (`0x0800_0000`, 64 KiB) and `bootloader_itcm` (`0x0020_0000`) on N0110 and N0115,
`internal_flash` of 512 KiB on N0120. The internal flash is **empty**: Nwasabi embeds no Epsilon code.

## Fault registers

`scb.rs` simulates the system control block (SCB) in the `scs` region (`0xE000_E000`, 4 KiB, **read-only for the application**; only the host writes it):

| Register | Address | Starting value / fill |
|---|---|---|
| `CPUID` | `0xE000_ED00` | `0x411FC270` (ARM, ARMv7-M, part `0xC27` = Cortex-M7, revision 0) |
| `ICSR` | `0xE000_ED04` | `VECTACTIVE` = 3 (HardFault) after a fault |
| `SHCSR` | `0xE000_ED24` | |
| `CFSR` | `0xE000_ED28` | accumulated bits: `IACCVIOL` (0), `DACCVIOL` (1), `MMARVALID` (7), `IBUSERR` (8), `PRECISERR` (9), `BFARVALID` (15), `UNDEFINSTR` (16), `INVSTATE` (17), `UNALIGNED` (24) |
| `HFSR` | `0xE000_ED2C` | `FORCED` (bit 30) |
| `DFSR` | `0xE000_ED30` | `BKPT` (bit 1) |
| `MMFAR`, `BFAR` | `0xE000_ED34`, `0xE000_ED38` | last address involved |

`scb::record` is called by `Emulator` when a fault stops the application. `scb::reset` sets everything back to zero (except `CPUID`) at each restart.

## Settings (`settings.rs`)

`Settings` gives access to the settings **where the device keeps them**, so that the application sees them as on a real device: read in memory (versions, commit, device name, rewritten in flash
as an update would do) or answered by a system call (FCC, serial number, battery, voltage, brightness, USB, clearance level, compilation flags, restart type). Exam
mode hides the external applications (only the effect is reproduced). The profile setters check consistency and change nothing in case of error.

## Inspection (`inspect/`)

`read_structures` **reads the structures back** from memory, not from the configuration: if an application overwrites them, the inspection shows it. Each structure comes back with its address (`Found<T>`)
and a validity flag (magics and pointers in place) rather than being hidden when it is damaged. `detect_sram_base` tells an SRAM at `0x2000_0000` (N0110, N0115, which cannot be
told apart by memory) from one at `0x2400_0000` (N0120).

## In the code

| File | Role | Where to look |
|---|---|---|
| [`profile/firmware.rs`](code:src/profile/firmware.rs) | the profile and its checks | [`FirmwareProfile`](code:src/profile/firmware.rs#FirmwareProfile), [`ProfileError`](code:src/profile/firmware.rs#ProfileError) |
| [`profile/presets.rs`](code:src/profile/presets.rs) | the ready-to-use profiles | [`epsilon_24`](code:src/profile/presets.rs#epsilon_24), [`epsilon_26_4_0`](code:src/profile/presets.rs#epsilon_26_4_0), [`for_layout`](code:src/profile/presets.rs#for_layout) |
| [`profile/layout.rs`](code:src/profile/layout.rs) | the layout of the external flash | [`SlotLayout`](code:src/profile/layout.rs#SlotLayout), [`EXTERNAL_FLASH_BASE`](code:src/profile/layout.rs#EXTERNAL_FLASH_BASE) |
| [`device/mod.rs`](code:src/device/mod.rs) | the built device | [`DeviceImage`](code:src/device/mod.rs#DeviceImage), [`install`](code:src/device/mod.rs#install), [`update_profile`](code:src/device/mod.rs#update_profile) |
| [`device/fabric.rs`](code:src/device/fabric.rs) | writing the structures | [`write_structures`](code:src/device/fabric.rs#write_structures) |
| [`device/map.rs`](code:src/device/map.rs) | the memory map | [`build_memory`](code:src/device/map.rs#build_memory) |
| [`device/apps.rs`](code:src/device/apps.rs) | reading the applications back like Epsilon | [`list_apps`](code:src/device/apps.rs#list_apps) |
| [`structures/`](code:src/structures/) | the binary formats of the headers | [`AppHeader`](code:src/structures/app.rs#AppHeader), [`KernelHeader`](code:src/structures/kernel.rs#KernelHeader), [`UserlandHeader`](code:src/structures/userland.rs#UserlandHeader) |
| [`inspect/`](code:src/inspect/) | reading the structures back from memory | [`read_structures`](code:src/inspect/read.rs#read_structures) |
| [`scb.rs`](code:src/scb.rs) | fault registers | [`record`](code:src/scb.rs#record), [`reset`](code:src/scb.rs#reset) |
| [`settings.rs`](code:src/settings.rs) | modifiable settings | [`Settings`](code:src/settings.rs#Settings) |

## Why a profile, and why two layouts

Applications **look at** memory: some guess the model from the address of the `UserlandHeader`, others look for the file system at an address deduced from the version. These addresses change from one Epsilon version to another. Hard-coding them in ten places would make one of them guess a wrong value; a **single profile** centralizes them, with the **provenance** of each value (`Measured`, `Derived`) so that we know what is observed and what is assumed. Two layouts exist because **the same model** (N0110) has different addresses under 24.x and 26.4.0, and today's applications (`eadkp`, KhiCAS…) depend on them.

The structures are **built**, then **read back** by `inspect` from memory: if an application overwrites them, we see it. This is also what makes it possible to test that `write_structures` produces what `read_structures` expects.

## Making changes

- **Adding an Epsilon version**: a new function in [`presets.rs`](code:src/profile/presets.rs) (modeled on `epsilon_24`), registered in [`for_layout`](code:src/profile/presets.rs#for_layout); state the provenance of **each** value. [`validate`](code:src/profile/firmware.rs#validate) must pass for the three models.
- **Adding a calculator model**: [`Model`](code:src/profile/mod.rs#Model), its map in [`build_memory`](code:src/device/map.rs#build_memory), its values in both layouts, then `Model::ALL`.
- **Modifying an OS structure**: encoding and decoding live **together** in [`structures/`](code:src/structures/), so they do not diverge.
- **Tests**: [`device_image.rs`](code:tests/device_image.rs), [`inspect_structures.rs`](code:tests/inspect_structures.rs), [`settings.rs`](code:tests/settings.rs).
