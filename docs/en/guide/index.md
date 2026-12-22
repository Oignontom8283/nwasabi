---
title: "Getting started"
description: "Choose how to use Nwasabi (web emulator, server, command line or JavaScript library), try an app in two minutes, and install or build the project."
---

# Getting started

Nwasabi runs the **external apps** of NumWorks calculators (`.nwa` files) on another device: an ARM Cortex-M7 processor is
emulated in Rust, and the calculator's system (screen, keyboard, time, files) is replaced by a simplified version. Nothing
is downloaded from NumWorks: all you need is your `.nwa`.

## Four ways to use it

| I want to… | I use | See |
|---|---|---|
| try an app in my browser, without installing anything | the **web emulator** (`/emulator/` on the site) | [The web emulator](./web-emulator.md) |
| try it locally, with automatic reload when I rebuild | the `nwasabi` **server** | [The server](./server.md) |
| run apps in scripts or tests, without a browser | the `nwasabi-cli` tool | [The command line](./cli.md) |
| embed the emulator in a page or a Node.js program | the `@nwasabi/js` library | [The JavaScript library](../reference/js-library.md) |

The first three share the same core; what they do is driven by the same commands
([the session protocol](../reference/session-protocol.md)).

## Try an app in two minutes

1. Open the emulator (`/emulator/`) with your `.nwa` file ([The web emulator](./web-emulator.md)).
2. Keys are bound by a [`.nmk`](../reference/formats/nmk.md) file.
3. Something wrong? See [Debugging in the emulator](./debug-in-emulator.md): breakpoints, watching, going back in time, GDB.

An app can also be opened from the address: `…/emulator/?nwa=https://example.org/game.nwa`.

## Apps that need more than a `.nwa`

Some apps read, at an address in flash, a program or data flashed separately: this is
[auxiliary flash data](../reference/flash-data.md). Example: [KhiCAS](./khicas.md).

## Installing the server and the command line

The simplest way: the **prebuilt binaries** attached to each [release](https://github.com/Oignontom8283/nwasabi/releases)
(Linux x86_64 and ARM64, Windows x86_64 and ARM64, macOS Intel and Apple Silicon). Each archive contains a single program,
`nwasabi` (the server, with the emulator) or `nwasabi-cli`, to put wherever you like. They are not signed with a Windows or
Apple certificate: the system may ask for confirmation on first launch.

Every file in a release has a **build provenance attestation**: a publicly recorded signature proving that it was built by
this repository's continuous integration, from that tag, and has not been modified since. To check it, with GitHub's `gh`
tool:

```sh
gh attestation verify nwasabi-<version>-linux-x86_64.tar.gz --repo Oignontom8283/nwasabi
```

With Cargo, from the published sources:

```sh
cargo install nwasabi      # installs the `nwasabi` command (the server, with the emulator)
nwasabi --nwa game.nwa
cargo install nwasabi --features cli   # adds `nwasabi-cli`
```

This build also builds the web interface: Node.js (with npm), network access (for its packages) and Rust's
`wasm32-unknown-unknown` target are required. `NWASABI_NO_WEB=1` avoids them, at the cost of an empty page instead of the
emulator.

## Building the project

You need Rust (2024 edition) and, for the web interface, Node.js. The `just` recipes do the rest:

```sh
just build-server     # the web server (with the emulator built in)
just build-cli        # the command-line tool
just build-wasm       # the WebAssembly module
just serve --nwa game.nwa --port 8080
```

These are the most useful ones: every project command (tests, documentation, npm packages…), with its explanation, is in
the [`justfile`](code:justfile) (`just --list` shows them).

## Understanding how it works

The [How it works](../internals/index.md) section describes Nwasabi's internals (processor, memory, simulated kernel,
linker, debugging) for readers who want to check or extend it.

## What to know before relying on it

The emulator reproduces **what an app sees**, not the whole calculator. It is useful to develop, test and debug; it does
not replace a test on the real device before publishing. [Compatibility and limits](../reference/compatibility.md) says
exactly what is reproduced and what is not.
