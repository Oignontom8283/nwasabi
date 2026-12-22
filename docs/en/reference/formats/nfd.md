---
title: ".nfd format (flash data)"
description: "Specification of the .nfd format: chunks of bytes placed at addresses of the external flash, next to an app."
---

# `.nfd` files — Nwasabi Flash Data

An **NFD** file contains the [**auxiliary flash data**](../flash-data.md) of an app: **bytes to place at
addresses of the external flash**, next to the app (this is the case for [KhiCAS](../../guide/khicas.md)). It is JSON, extension `.nfd`, with
contents in base64.

## Example

```json
{
  "nfd": 1,
  "active_slot": "a",
  "segments": [
    { "name": "khia", "address": "0x90260000", "content": "AAAA…" },
    { "name": "khi120ab.tar", "address": "0x90400000", "content": "AAAA…" }
  ]
}
```

## Fields

| Field | Role |
|---|---|
| `nfd` | **Mandatory.** Format version: `1`. |
| `active_slot` | Optional, `"a"` or `"b"`: the firmware slot the device must run. Use it when the segments occupy the other slot (see below). |
| `segments` | **Mandatory.** The list of chunks, at most 64. |

Each segment:

| Field | Role |
|---|---|
| `address` | Address of the first byte, in the external flash (`0x90000000` to `0x907fffff`). A number, or a text `"0x90400000"`. |
| `content` | The bytes, in base64. At least one. Or a link `"link:..."` to a file that contains these bytes ([prefixes](./index.md#binary-contents-and-links)). |
| `name` | Optional: an indicative name (usually that of the original file). |

A segment must fit entirely in the external flash, and two segments cannot overlap.

## Slots and overlaps

A segment **cannot overlap** the firmware or the installed apps: it is rejected with the address at fault. To put
a program at `0x90400000`, the firmware must therefore be in slot A: this is the role of `active_slot`, which loading
applies before building the device. See [Auxiliary flash data](../flash-data.md#where-to-place-the-data) and
[Models and memory](../models-and-memory.md#the-two-flash-slots).

## Making and loading a `.nfd`

| Where | How |
|---|---|
| `nwasabi-cli` | `flash pack -o output.nfd [--active-slot a] 0x90400000=program.tar ...` gathers files; `flash list file.nfd` describes them; `run app.nwa --flash file.nfd` loads before running. |
| Web emulator | `.../emulator/?nwa=...&flash=https://example.org/file.nfd` (CORS as for `?nwa=`); or drag the file onto the page: the app is restarted with its data. |
| `nwasabi` server | `nwasabi --nwa app.nwa --flash file.nfd`: the file is checked at startup, read again when it changes. |
| JSON session | `{"cmd":"load","nwa":...,"nfd":...}` loads the app with its data; `{"cmd":"flash_load","nfd":...}` adds some to the device; `{"cmd":"flash_export"}` returns the ones that are placed. |
| `.nds` | the `app` part of a [saved state](./nds.md) keeps the segments (`app.flash`). |

## Loading rules

- The document is **entirely checked before** writing anything (addresses, overlaps); an error is reported with
  its location (`segments[1] : ...`) and nothing is changed.
- Segments are added to those already placed; a segment at the same address as another replaces it.
- An app installed afterwards cannot overlap a segment already placed.
