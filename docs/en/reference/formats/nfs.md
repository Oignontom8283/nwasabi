---
title: ".nfs format (calculator files)"
description: "Specification of the .nfs format: Python scripts and other files of the calculator's file system."
---

# `.nfs` files — Nwasabi File System

An **NFS** file contains the **calculator's files** (Python scripts, settings...), the ones
you see in the "Python" app and that external apps read and write. It is
JSON, extension `.nfs`. Binary contents are encoded in base64: the file contains only text.

It describes files, not the raw image of the calculator's buffer: a `.nfs` can therefore be reloaded on
any model and any firmware layout.

## Example

```json
{
  "nfs": 1,
  "capacity": 43008,
  "files": [
    { "name": "main.py", "content": "cHJpbnQoMSk=" },
    { "name": "scores.py", "content": "eCA9IDQy" }
  ]
}
```

## Fields

| Field | Role |
|---|---|
| `nfs` | **Mandatory.** Format version: `1`. |
| `capacity` | Size of the buffer of the device the export comes from, in bytes. Informative: when reading, the real space of the device is what counts. |
| `files` | **Mandatory.** The list of files, in the order of the buffer. |

Each file:

| Field | Role |
|---|---|
| `name` | Name of the form `name.extension`, with no null character. A name can appear only once. |
| `content` | The body of the file (bytes, encoded in base64 in the JSON). At most 65,535 bytes. Or a link `"link:..."` to a file that contains these bytes ([prefixes](./index.md#binary-contents-and-links)). |

For a Python script (`.py`), the body starts with an "auto-imported" byte (0 or 1)
followed by the text: it is the body as the calculator stores it, with no transformation.

## Loading a `.nfs`

| Where | How |
|---|---|
| Web emulator | `.../emulator/?nfs=https://example.org/files.nfs` (CORS as for `?nwa=`); "Files" tab: import, export. |
| `nwasabi` server | `nwasabi --nwa game.nwa --nfs files.nfs`: the file is checked at startup. |
| `nwasabi-cli` | `run game.nwa --nfs files.nfs` loads before running, `--save-nfs output.nfs` saves afterwards. `fs --image buffer.bin export output.nfs` and `import input.nfs [--keep]` work on a raw image. |
| JSON session | `{"cmd":"fs_export"}` returns `{"nfs": ...}`; `{"cmd":"fs_import","nfs":...,"replace":true}` loads. |

## Loading rules

- The document is **entirely checked before** the first write: an error is reported with
  its location (`files[1] : nom invalide...`) and nothing is changed.
- By default (`replace`), the existing files are **all deleted** before loading; with
  "keep existing files", only those with the same name are replaced.
- If space runs out during loading, **the buffer is put back in its previous state**.
