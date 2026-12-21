---
title: "System calls"
description: "Table of the system calls (svc) handled by the simulated kernel: EADK, Epsilon kernel calls used by KhiCAS, optional calls and Nwasabi's own calls."
---

# System calls

An app talks to the system only through system calls (`svc`). These are the ones that are handled. The
[debugger](../guide/debug-in-emulator.md#system-call-log) logs them with their arguments.

## EADK calls

The numbers are those of the official library.

| No. | Function | Role |
|---|---|---|
| 1 | `eadk_backlight_brightness` | reads the brightness |
| 2 | `eadk_backlight_set_brightness` | sets the brightness |
| 18 | `eadk_display_pull_rect` | reads pixels from the screen |
| 19 | `eadk_display_push_rect` | writes pixels |
| 20 | `eadk_display_push_rect_uniform` | fills a rectangle with one color |
| 21 | `eadk_display_wait_for_vblank` | waits for the next frame |
| 23 | `eadk_event_get` | next event (key, with timeout) |
| 33 | `eadk_keyboard_pop_state` | keyboard state, cleared |
| 34 | `eadk_keyboard_scan` | keyboard state |
| 45 | `eadk_random` | random number |
| 48 | `eadk_timing_millis` | elapsed milliseconds |
| 49 | `eadk_timing_msleep` | wait in milliseconds |
| 50 | `eadk_timing_usleep` | wait in microseconds |

The other slots of the official table answer `0` or are ignored.

## Epsilon kernel calls used by KhiCAS

The [KhiCAS](../guide/khicas.md) launcher uses them, in addition to those of the EADK (which the official system does not offer to an
ordinary app).

| No. | Role |
|---|---|
| 26 | sets the state of `shift` and `alpha` (r0: 0 nothing, 1 shift, 2 alpha, 3 shift and alpha, 4 alpha locked, 5 shift and alpha locked) |
| 28 | reads this state (same encoding) |
| 30 | erases a sector of the external flash (r0: sector number; returns 1 if done, 0 if refused) |
| 32 | writes to the external flash (r0: destination, r1: source, r2: length; returns 1 if done, 0 if refused) |

Sectors are numbered as in the kernel: 0 to 7 of 4 KiB (`0x90000000` to `0x90008000`), 8 of 32 KiB, then 9 and following of
64 KiB (`0x90010000` to `0x907f0000`). Writing can only turn bits to 0: only erasing a sector sets them back to 1, as with
real flash. These two calls are **refused** (return 0) on the firmware and on installed apps; the rest of the
external flash is open. Writes are part of the device state (an [`.nds`](./formats/nds.md) keeps them) and reset the
[debugging history](../guide/debug-in-emulator.md#going-back-in-time).

## Optional calls

The official system does not offer them to apps; Nwasabi can provide them as an option: `eadk_battery_is_charging` (3),
`eadk_battery_level` (4), `eadk_battery_voltage` (5), `eadk_usb_is_plugged` (52).

## Nwasabi's own calls

They serve the embedded C library and cannot be linked from the app.

| No. | Role |
|---|---|
| `0x80` | text display on the screen |
| `0x81` | `_sbrk`: grow the heap |
| `0x82` | `_write`: write text to the output |
| `0x89` | end of the app (return from `main`) |

## Unknown call

With the `strict_svc` setting, a number that is not in these tables stops the app on a fault, which helps to spot
an unhandled function.
