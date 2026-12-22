---
title: ".nrp format (recording)"
description: "Specification of the .nrp format: the recording of a run (keys, time, checks) to replay and verify."
---

# `.nrp` files — Nwasabi RePlay

An **NRP** file is the **recording of a run**: the keys, the passing time, the runs, with what was observed at
each step (the stop reason, the instruction count, the screen CRC). Replayed on the same app, it must give back
exactly the same thing: it is a regression test that needs no reference image. It is JSON, extension
`.nrp`.

Emulation is deterministic (see [Compatibility](../compatibility.md)): the same requests on a new device give the
same states, which is what makes a recording valuable.

## Example

```json
{
  "nrp": 1,
  "created_by": "nwasabi 0.89.0",
  "device": { "model": "n0110", "firmware": "24" },
  "app": { "name": "game.nwa", "crc32": "7400335b" },
  "entries": [
    { "request": { "cmd": "key", "key": "ok", "action": "press" } },
    { "request": { "cmd": "run", "frames": 30 }, "expect": { "stop": "frame", "instructions": 161 } },
    { "request": { "cmd": "screen", "rgba": false, "rgb565": false }, "expect": { "crc32": "50eba01c" } }
  ]
}
```

## Fields

| Field | Role |
|---|---|
| `nrp` | **Mandatory.** Format version: `1`. |
| `device` | The model and firmware of the device, and the time settings (`clock`, `speed`, `mhz`) when they are not the default ones. |
| `app` | The expected app: `name`, `crc32` (of its `.nwa`), and `data_crc32` if it had external data, `flash` if it had [auxiliary flash data](../flash-data.md). The `.nwa` itself is not in the file. |
| `entries` | **Mandatory.** The requests, in order. |

Each entry has a `request` (a request of the [session protocol](../session-protocol.md)) and, most of the time, an `expect`
with what was observed:

| Observation | Contents of `expect` |
|---|---|
| `run`, `step`, `step_source`... | `stop` (the stop reason) and `instructions` |
| `screen` | `crc32` of the screen |
| `stdout` | `text_crc32` of the text written by the app |

Only the requests that change what the app sees or does are recorded (keys, time, run, writing to
memory or files, breakpoints...), with the screen and the text output as checkpoints. Reading memory or registers
is not recorded.

## Recording and replaying

| Where | How |
|---|---|
| `nwasabi-cli run` | `run game.nwa --press ok --frames 30 --record game.nrp` records this run |
| `nwasabi-cli session` | `session --record game.nrp` records the requests you send, until the end of the input |
| `nwasabi-cli replay` | `replay game.nrp game.nwa` replays and compares; `--data`, `--flash` give what came with the app, `--screenshot` keeps the final screen |

The exit code of `replay` is 0 if everything matches, **4** if an observation differs (each difference is printed with its rank,
what had been recorded and what was replayed), 1 if the file is unreadable or if loading fails. An app, data or
auxiliary data that are not those of the recording are reported with a warning.
