---
title: "The web emulator"
description: "Using Nwasabi's emulator in the browser: opening an app, address parameters, supported files, keys, speed, screenshots and GIFs."
---

# The web emulator

The emulator runs in the browser, at the site's `/emulator/` address, or served by `nwasabi` (the local server).

## Loading files

The extension of a file given to the page decides what is loaded:

| Extension | Contents | Format |
|---|---|---|
| `.nwa` | the app | — |
| `.nmk` | the keys (keyboard and gestures) | [`nmk`](../reference/formats/nmk.md) |
| `.nfs` | the calculator's files | [`nfs`](../reference/formats/nfs.md) |
| `.nfd` | [auxiliary flash data](../reference/flash-data.md); the app is restarted | [`nfd`](../reference/formats/nfd.md) |
| `.nds` | an emulation state to resume | [`nds`](../reference/formats/nds.md) |

## Address parameters

Everything can be given in the address. File addresses are absolute or relative to the page; another site must allow
reading them (CORS).

| Parameter | Role |
|---|---|
| `nwa=` | app to run |
| `data=` | the app's external data |
| `nmk=` | key mapping |
| `nfs=` | the calculator's files |
| `flash=` | the app's auxiliary flash data |
| `model=` | emulated model: `n0110`, `n0115` or `n0120` |
| `firmware=` | firmware layout: `24` (surveyed devices, default) or `26.4.0` (see [Models and memory](../reference/models-and-memory.md)) |
| `nds=` | state to resume (it contains its app: it replaces `nwa=`) |
| `lang=` | interface language: `fr` or `en` (otherwise the last choice, then the browser's language) |

Example: `…/emulator/?nwa=https://example.org/game.nwa&nmk=https://example.org/game.nmk&lang=en`.

Without a prefix, a value is an address. Two prefixes let you give the contents themselves, or say so explicitly:

| Value | Meaning | Parameters |
|---|---|---|
| `link:https://example.org/game.nwa` | an address (same effect as without a prefix) | all |
| `base64:f0VMRgEBAQ…` | the bytes themselves, in base64 | all (for a JSON format: the document encoded as UTF-8) |
| `{…}` | the JSON document itself | `nmk=`, `nfs=`, `flash=`, `nds=` |

The `base64:` prefix is needed, because a text such as `game` is both a relative address and valid base64. The "URL"
variant of base64 (`-` and `_` instead of `+` and `/`, without trailing `=`) is accepted and needs no encoding in an
address; with the usual variant, a `+` left as is arrives as a space, and is restored.

A JSON document written as is must be URL-encoded (`encodeURIComponent` in JavaScript): otherwise, a `&`, a `#` or a `+`
in the document would be misread. Example:
`…/emulator/?nwa=game.nwa&nmk=%7B%22nmk%22%3A1%2C%22keyboard%22%3A%7B%22Space%22%3A%22ok%22%7D%7D` (the mapping
`{"nmk":1,"keyboard":{"Space":"ok"}}`).

Some servers or browsers may refuse an address that is too long; for large contents (an app, an `.nds` state), a file
is still better.

In a JSON document (given by an address, written in the URL or opened from the computer), binary contents can be a
`"link:…"` link to a file rather than base64 bytes (see
[File formats](../reference/formats/index.md#binary-contents-and-links)). A relative link is read relative to the
document's address, or relative to the page for a document written in the URL or opened from the computer.

With the server: `nwasabi --nwa game.nwa --nmk game.nmk --nfs files.nfs --flash pieces.nfd --nds state.nds`.

### Server files that change

The server reads its files (`--nwa`, `--data`, `--nmk`, `--nfs`, `--flash`, `--nds`) again on every request and gives their
fingerprint on `/__nwasabi/version`. The page compares it once a second: when a file changes on disk, the page offers to
reload (shortcut **Ctrl + R**). A setting (off by default) reloads them without asking. A file that became invalid does not
stop the server: the page shows the error.

## Text specific to your installation

If you build the site yourself, you can add an information window to it without touching the repository's files, with
environment variables read at build time:

| Variable | Role |
|---|---|
| `NWASABI_INFO` | the text, in simple Markdown (bold, italics, links, lists; no tables or HTML) |
| `NWASABI_INFO_FILE` | or the path of a Markdown file |
| `NWASABI_INFO_TITLE` | the window title (default "Information") |

Example: `NWASABI_INFO_FILE=info.md cargo build --release --features serve`. Without text, the window does not exist.
