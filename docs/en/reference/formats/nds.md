---
title: ".nds format (emulation state)"
description: "Specification of the .nds format: the state of a paused emulation (device, app, memory, files, processor, kernel) to resume later."
---

# `.nds` files — Nwasabi Dump State

An **NDS** file is a **snapshot of a paused emulation**: app, memory, files,
processor registers, screen, keyboard, time. When you load it, the emulation resumes **exactly** where
it stopped: the two following runs (the original and the resumed one) give the same
screens, the same registers, instruction by instruction.

It is JSON, extension `.nds`, binary contents encoded in base64. A content can also be a link `"link:..."` to a file (see [Binary contents and links](./index.md#binary-contents-and-links)). The parts are **optional**: you
choose what you save.

## Parts

| Part | Contents | Useful for |
|---|---|---|
| `device` | **Always.** Model, firmware layout, modified profile settings (name, versions, FCC, serial number...). | rebuilding the device |
| `app` | The `.nwa` file and its external data. | restarting the app; **needed in practice**: without it, the device that loads the dump must already have the same app |
| `memory` | The memory pages (4 KiB) that **differ from a new device** with the same app, and the access flags (what the program read, wrote, executed: stack and heap marks). | the state of variables, stack, heap |
| `fs` | The calculator's files, in [`.nfs`](./nfs.md) format. | scripts and data of the app |
| `cpu`, `kernel` | Registers (r0–r12, SP, LR, PC, xPSR, s0–s31, FPSCR), modes, cycles; screen, keyboard (held keys, pending events, repeat), time, randomness, heap, current wait, battery, brightness. `cpu` and `kernel` go together: this is the "execution state" box. | resuming to the exact instruction |

Saving only what differs from a new device keeps the file small: an app that touched
only a few pages of RAM gives a few KB, not the 256 KiB of the SRAM.

## Example (shortened)

```json
{
  "nds": 1,
  "created_by": "nwasabi 0.88.0",
  "device": {
    "model": "n0110", "firmware": "24",
    "software_version": "24.11.0", "expected_userland_version": "24.11.0",
    "commit_hash": "a58aaa0", "security_level": 0, "active_slot": "a",
    "fcc_id": "…", "pcb_version": 0, "serial_number": "…", "device_name": "", "exam_mode": false
  },
  "app": { "name": "Keys", "file_name": "keys.nwa", "nwa": "…", "data": "…" },
  "memory": {
    "pages": [ { "address": 537124864, "content": "…" } ],
    "access": [ { "region": "ram", "runs": [ { "line": 120, "flags": "…" } ] } ]
  },
  "fs": { "nfs": 1, "files": [] },
  "cpu": { "r": [0, "…"], "sp": 0, "lr": 0, "pc": 0, "xpsr": 0, "s": ["…"], "fpscr": 0,
           "cycles": 123456, "msp": 0, "psp": 0, "control": 0, "handler_mode": false,
           "vtor": 0, "primask": false, "faultmask": false, "basepri": 0, "exclusive": null },
  "kernel": { "config": {}, "status": {}, "display": { "encoding": "rle16", "pixels": "…" },
              "keyboard": {}, "frames": 3, "extra_us": 0, "…": "…" }
}
```

## Details

- **`app`**: `name` is the name the app declares; `file_name` (optional, added by the hosts that know it, like the web emulator) is the name of the original `.nwa` file; the core does not read it. `flash` (optional) is the [`.nfd`](./nfd.md) document of the auxiliary flash data, reloaded with the app.
- **`memory.pages`**: `address` is a multiple of 4096; `content` covers one or several consecutive
  pages. The reference "new device" is built as at restore time: model,
  firmware, settings of `device`, then the `.nwa` of the `app` part **if it is present**.
- **`memory.access`**: per region, runs `{ line, flags }` of flags (one byte per line of 32
  bytes: 1 read, 2 written, 4 executed). Lines not listed are 0.
- **Files are never in `memory`**: the files buffer is excluded from the comparison,
  it has its own `fs` part.
- **`kernel.display`**: the 320×240 screen in RGB565, `encoding` is `raw16` (2 bytes per pixel,
  little-endian) or `rle16` (runs: repeat count on 2 bytes then pixel on 2 bytes), whichever is
  shorter.
- Large integers (the keyboard's `state`: 64 bits) are written as text so as not to lose precision.
- The document is **entirely checked before** replacing anything: if it is invalid,
  the current device is not touched.

## What a restore keeps from the current device

A part missing from the file is not erased: if the dump has no `app`, the app of
the current device is kept; if it has no `fs`, its files are kept. Without `cpu`/`kernel`,
the app **restarts** (the dump then contains only the data).

## Limits

- The state is saved **between two instructions, with the simulation paused**: the host must stop
  the execution before saving or restoring.
- A dump assumes the **same nwasabi**: the format describes the internal state, it is not guaranteed from
  one version of the core to another (the `nds` field gives the format version, `created_by` that of the core).
- Memory watchpoints and the history of changes are not saved.

## Loading a `.nds`

| Where | How |
|---|---|
| Web emulator | `.../emulator/?nds=https://example.org/state.nds` (CORS); "Load a state" button in the top bar; the "Memory" tab saves (check boxes: app, memory, files, execution state; everything is checked by default). Saving and changing memory require the pause. |
| `nwasabi` server | `nwasabi --nds state.nds`: the file is checked at startup. |
| `nwasabi-cli` | `run --nds state.nds` resumes (the app is optional); `run game.nwa ... --save-nds state.nds` saves after the run. |
| JSON session | `{"cmd":"dump","parts":["app","memory","fs","state"]}` returns `{"nds": ...}`; `{"cmd":"restore","nds":...}` replaces the device. |
