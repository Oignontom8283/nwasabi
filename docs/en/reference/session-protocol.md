---
title: "The session protocol"
description: "The JSON commands shared by the command-line tool, the server, the web page and the JavaScript library to drive an emulated device."
---

# The session protocol

The command line (`nwasabi-cli session`), the server, the JavaScript library and the GDB server all speak the same language:
JSON objects that drive an emulated device. To automate tests, it is the most complete entry point.

A request is an object `{"cmd": "…", …}` (with an optional `"id"`, returned as is). The response is `{"ok": true, …}` or
`{"ok": false, "error": "…"}`. The session touches neither the disk nor the clock: files are exchanged in base64, memory
in hexadecimal, and time advances only through `advance` (or `run`).

```json
{"cmd": "new", "model": "n0110"}
{"cmd": "load", "nwa": "<base64>"}
{"cmd": "key", "key": "OK", "action": "tap"}
{"cmd": "advance", "ms": 500}
{"cmd": "screen", "rgba": true}
```

The `help` command returns the up-to-date list with the parameters of each one; what follows gives an overview.

## Create and load

| Command | Effect |
|---|---|
| `new`, `load` | creates a device, or loads one with an app (`nwa` and `data` in base64). Options: `model`, `firmware`, `clock` (`virtual` or `host`), `speed`, `mhz`; with `load`, `nfd`: an [`.nfd`](./formats/nfd.md) document of [auxiliary flash data](./flash-data.md) |
| `launch` | launches the app |
| `dump`, `restore` | exports or restores the state (`parts`: `app`, `memory`, `fs`, `state`) |
| `settings_get`, `settings_set` | reads or changes the settings (`settings_get` gives the names) |

## Run

| Command | Effect |
|---|---|
| `run` | executes until an instruction limit or a stop (breakpoint, fault, end) |
| `key` | `press`, `release` or `tap` of a key |
| `advance` | lets time pass (`us` or `ms`) |
| `speed` | `model`, `custom` (with `mhz`) or `max` |
| `time` | elapsed time |
| `screen` | image of the screen (`rgba` or `rgb565`); the CRC-32 is always given |
| `stdout` | text written by the app (`clear` to empty it) |

## Observe

| Command | Effect |
|---|---|
| `cpu`, `cpu_set` | processor registers, read or change |
| `inspect`, `regions`, `usage` | system structures, memory areas, usage |
| `memory_read`, `memory_write` | reads or writes memory (hexadecimal, 1 MiB at most per read) |
| `changes` | bytes modified since the last request |
| `symbol`, `symbols`, `backtrace`, `disasm` | names, call stack, disassembly |
| `profile` | `start`, `stop`, `get` |
| `svc_stats`, `svc_log` | statistics and log of system calls (`start`, `stop`, `clear`, `get`, `since`) |

## Debug

| Command | Effect |
|---|---|
| `break` (with an optional `{register, op, value}` condition), `unbreak`, `breaks` | breakpoints |
| `watch`, `unwatch`, `watch_list`, `watch_hits` | watchpoints |
| `step` | one instruction |
| `history` (`start`, `stop`, `status`), `step_back`, `reverse_continue`, `history_goto` | [going back in time](../guide/debug-in-emulator.md#going-back-in-time) |

## Debug the source code

These require an app compiled with `-g` (otherwise, they answer with an error that says so): [Debugging the source
code](../guide/debug-in-emulator.md#debugging-source-code). `frame` (0: the current instruction) chooses the stack frame.

| Command | Effect |
|---|---|
| `debug_info` | `available`, the source files (`id`, `path`), the number of functions, global variables, lines |
| `line_at` (`address`) | function, file, line and column of this address |
| `source_lines` (`file` or `file_id`) | the line numbers that have code |
| `break_line`, `unbreak_line` (`file`/`file_id`, `line`) | sets or removes the breakpoints of a line (a line without code is set on the next one); returns the line and the addresses |
| `break_function` (`name`) | breakpoint after the function's prologue |
| `frames` (`max`) | the call stack: function, file, line, `pc`, `sp`; `estimated` if part of it comes from estimation |
| `locals` (`frame`) | visible parameters and local variables, with values (tree: fields, elements) |
| `globals` (`query`) | global variables |
| `eval` (`expr`, `frame`) | value of a C expression: type, summary, address, `children` |
| `assign` (`expr`, `value`, `frame`) | writes a number into the variable that the expression designates |
| `ptype` (`expr`, `frame`) | describes a type, or the type of an expression |
| `step_source` (`mode`: `into`, `over`, `out`) | step by line; returns the new position and the reason for stopping |
| `export_elf` | the linked app in ELF format (`elf`, in base64), for GDB |

## Calculator files

`fs_list`, `fs_stats`, `fs_read`, `fs_write` (a Python script with `python: true` and `text`, or contents `content` in base64),
`fs_remove`, `fs_rename`, `fs_export`, `fs_import`.

## Bytes in flash

`flash_load` (`nfd`: an [`.nfd`](./formats/nfd.md) document) places [auxiliary data](./flash-data.md) at addresses of the external flash, `flash_export` returns those
that are placed. They cannot overlap the firmware or the installed apps.
