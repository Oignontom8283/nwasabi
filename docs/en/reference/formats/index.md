---
title: "File formats"
description: "Nwasabi's JSON formats: .nmk, .nfs, .nfd, .nds and .nrp, their versioning and how to load them."
---

# Nwasabi file formats

Nwasabi defines a few file formats, all in **JSON** (binary contents are encoded in base64 inside them),
each with a mandatory version field. Invalid files are rejected, with the location of the error.

| Extension | Name | Contents |
|---|---|---|
| [`.nmk`](./nmk.md) | Nwasabi Mapping Key | bindings from the computer keyboard and touch gestures to the calculator keys |
| [`.nfs`](./nfs.md) | Nwasabi File System | the calculator's files (Python scripts, settings...) |
| [`.nfd`](./nfd.md) | Nwasabi Flash Data | the auxiliary flash data of an app, at addresses of the external flash |
| [`.nds`](./nds.md) | Nwasabi Dump State | the state of a paused emulation, to resume later |
| [`.nrp`](./nrp.md) | Nwasabi RePlay | the recording of a run (keys, time), to replay and check |

Each format can be loaded with a parameter of the web emulator's address (`?nmk=`, `?nfs=`, `?flash=`, `?nds=`),
or an option of the `nwasabi` server and of the `nwasabi-cli` tool, like `?nwa=` for the app (the `.nrp` is replayed with
`nwasabi-cli replay`).

## Binary contents and links

Wherever a format expects bytes (the `content` of a `.nfs` file or of a `.nfd` chunk, the `nwa` and
`data` of the `app` part of a `.nds`...), the value is a text, which can start with a prefix:

| Value | Meaning |
|---|---|
| `"cHJpbnQoMSk="` | the bytes in base64 (no prefix: this is the usual case) |
| `"base64:cHJpbnQoMSk="` | the same thing, said explicitly |
| `"link:main.py"` | a **link**: the bytes are those of the file `main.py`, as they are |

```json
{ "nfs": 1, "files": [ { "name": "main.py", "content": "link:main.py" } ] }
```

A `:` does not exist in base64: a link cannot be mistaken for bytes, and files without a prefix stay
valid. The same prefixes are used in the web emulator's address, where the habit is the other way round: without a prefix, the
value is an address (see [The web emulator](../../guide/web-emulator.md#address-parameters)).

The emulator core downloads nothing and reads no file: it is the **host** that follows the links and replaces
each one with the bytes in base64 before giving it the document. A link that reached it anyway is rejected
with a message that names it.

| Host | What a link is |
|---|---|
| Web emulator | an address, absolute or relative to the document's one (to the page for a document written in the URL or opened from the computer); another site must allow reading (CORS) |
| `nwasabi` server, `nwasabi-cli` | an `http://` or `https://` address, otherwise a path, relative to the folder of the JSON file |

The host follows any text of the document that starts with `link:`. The server follows the links of its files (`--nfs`,
`--flash`, `--nds`) before giving them to the page: a path on its disk would mean nothing to the browser.
It watches the JSON files themselves, not the ones they point to: changing a linked file reloads
nothing as long as the document does not change.

The files written by Nwasabi (export, saving a state) always contain the bytes themselves, with no
prefix.

## In the code

| Format | Reading and writing | Specification |
|---|---|---|
| `.nmk` | [`keymap/`](code:src/keymap/mod.rs) (Rust), [`keymap.ts`](code:packages/js/src/keymap.ts) (JavaScript) | [nmk](./nmk.md) |
| `.nfs` | [`formats/nfs.rs`](code:src/formats/nfs.rs) | [nfs](./nfs.md) |
| `.nfd` | [`formats/nfd.rs`](code:src/formats/nfd.rs) | [nfd](./nfd.md) |
| `.nds` | [`formats/nds.rs`](code:src/formats/nds.rs), [`kernel/state.rs`](code:src/kernel/state.rs) | [nds](./nds.md) |
| `.nrp` | [`formats/nrp.rs`](code:src/formats/nrp.rs) | [nrp](./nrp.md) |
| Prefixes `base64:`, `link:` | [`formats/links.rs`](code:src/formats/links.rs) (server, CLI), [`launch.ts`](code:web/src/launch.ts) (web) | [above](#binary-contents-and-links) |

The tests are in [`tests/formats.rs`](code:tests/formats.rs) and [`tests/fixtures.rs`](code:tests/fixtures.rs) (one file of each format, made by `nwasabi-cli`).

## Conventions of these formats

- everything is **JSON**, with a mandatory version field;
- an invalid file is **rejected**, with the location of the error (`keyboard.KeyW`, `touch.rules[1].gesture`); for `.nmk`, even an unknown field is (a typo must not pass silently).

**Changing a format**: change its version if the old file cannot be read back identically, adapt the writer **and** the reader in the same file, update the specification in this section, and add the example file to the `fixtures`.
