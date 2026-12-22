---
title: "The calculator's file system"
description: "The record buffer in RAM, its format, the host's operations, change detection and the precautions taken when the application damages the buffer."
---

# Files

::: tip In short
The calculator's files are a **list of records** in a RAM buffer. Nwasabi never copies them: it re-reads the buffer on every operation, because the application may have modified it.
:::


On the calculator, files (Python scripts, settings…) live in a **RAM buffer** that the system and the applications read and modify directly. Nwasabi keeps **no copy** of it: each operation re-reads
the buffer in the emulated memory, and the host's writes modify it in place. The host acts only between two calls to `Emulator::run`, so never in the middle of an instruction: its modifications are atomic for
the application. The buffer is at `storage_address` of the `UserlandHeader` (`SRAM + 0x657C`) and is 42 KiB (`0xA800`).

## The format

```mermaid
flowchart LR
  subgraph T["The buffer (42 KiB) in RAM"]
    direction LR
    m["leading magic<br/>(4 bytes)"] --> r1["record 1"] --> r2["record 2"] --> rn["…"] --> fin["end:<br/>size = 0 (2 bytes)"]
  end
  subgraph R["A record"]
    direction LR
    t["size<br/>u16, little-endian<br/>counts its own 2 bytes"] --> nm["full name<br/>“name.ext” + zero"] --> c["body<br/>(the file's content)"]
  end
  r1 -.-> R
```

`size = 2 + name length + 1 + body length`.

A record does not exceed **65,535** bytes (`FsError::TooLarge`). A name is `name.extension` (never a zero, fewer than 256 bytes, a non-empty extension, a non-empty name: `check_name`).
`records.rs` works on a **copy** of the buffer (`&[u8]`): no access to the device's memory, hence simple tests. No index is kept: the buffer is re-read on every operation, because the emulated application may have modified it, or even damaged it.

## Kinds of files

| `FileKind` | Extension | Handling |
|---|---|---|
| `Python` | `.py` | the body is **one "auto-imported" byte then the text** (`PythonSource { auto_import, text }`), ended by a zero |
| `System` | `.sys` | system settings: do not delete |
| `Other` | everything else | formats that are unstable from one Epsilon version to another: handled as bytes |

## Operations

`Emulator::fs()` returns an `Fs` that offers: `list()` (`Listing { files, corrupt_at }`), `stats()` (`Stats { total, used, free, records }`), `read`, `write` (creates at the end or replaces the body **keeping its place**), `remove`
(the following ones move up), `rename` (keeps place and body), `read_python`, `write_python`, `raw()` / `restore_raw()` (copy of the buffer, to undo an operation that failed halfway) and `generation()`.

`generation()` increases each time the buffer has changed **since the last call**, whether by the host or by the application. Changes are detected at the call: two modifications between two calls
count as one. The page uses it to re-read the list only when useful, and the persistence of files in the browser copies on every change.

## Damaged buffer

A damaged structure **is not an error**: `parse` returns what could be read before it, and `corrupt_at`. Reading what comes before remains possible, **writing is refused** (`FsError::Corrupt { offset }`), so as not to
overwrite more. A file that no longer fits gives `FsError::NoSpace { needed }`; a missing name, `NotFound`.

## In the code

| Where | What |
|---|---|
| [`storage/mod.rs`](code:src/storage/mod.rs) | the API: [`Storage`](code:src/storage/mod.rs#Storage), [`Fs`](code:src/storage/mod.rs#Fs), [`FsError`](code:src/storage/mod.rs#FsError), [`generation`](code:src/storage/mod.rs#generation) |
| [`storage/records.rs`](code:src/storage/records.rs) | the format, without memory access: [`parse`](code:src/storage/records.rs#parse), [`write`](code:src/storage/records.rs#write), [`remove`](code:src/storage/records.rs#remove), [`rename`](code:src/storage/records.rs#rename), [`check_name`](code:src/storage/records.rs#check_name) |
| [`formats/nfs.rs`](code:src/formats/nfs.rs) | the `.nfs` format (exported files) |
| [`Session::fs`](code:src/session/fichiers.rs#fs) | the `fs_*` commands |
| [`emulator_fs.rs`](code:tests/emulator_fs.rs) | the tests |

## Why it is done this way

- **Two layers**: `records.rs` only knows `&[u8]`; `Fs` reads and writes the buffer in the emulated memory. The first can be tested without a device, the second contains only plumbing.
- **No in-memory copy of the list**: the application can add, delete or **damage** a file at any time; an index kept by the host would be wrong on the first turn.
- **Writing to a damaged buffer is refused**: this avoids making worse a damage that we do not know how to interpret.
- **`generation()` detects changes by comparison**: the host is not told about a write by the application; it therefore has to compare. Two modifications between two calls count as one: enough to know **whether to re-read**.

## Making changes

- **Adding a file type**: [`FileKind`](code:src/storage/mod.rs#FileKind) (recognized by extension). The body of an unknown type is handled as bytes.
- **Changing the record format**: only [`records.rs`](code:src/storage/records.rs); check that `parse` still returns "what could be read" and the position of the damage, with no fatal error.
- **Tests**: unit tests in `records.rs`/`mod.rs`, integration in [`emulator_fs.rs`](code:tests/emulator_fs.rs) and [`fixtures.rs`](code:tests/fixtures.rs).
