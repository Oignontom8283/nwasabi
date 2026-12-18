<div align="center">

<img src="assets/logo/logo-bordered.svg" alt="Nwasabi logo" width="128" height="128">

# Nwasabi

**NumWorks emulator for `.nwa` apps.**

[![crates.io](https://img.shields.io/crates/v/nwasabi?logo=rust&color=74AD3A)](https://crates.io/crates/nwasabi)
[![npm](https://img.shields.io/npm/v/%40nwasabi%2Fjs?logo=npm&label=%40nwasabi%2Fjs&color=74AD3A)](https://www.npmjs.com/package/@nwasabi/js)
[![Documentation](https://img.shields.io/badge/docs-nwasabi.org-74AD3A)](https://nwasabi.org/en/)
[![CI](https://github.com/Oignontom8283/nwasabi/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Oignontom8283/nwasabi/actions/workflows/ci.yml)
[![License: AGPL-3.0 with exception](https://img.shields.io/badge/license-AGPL--3.0%20%2B%20exception-74AD3A)](#license)

[🇫🇷 FR](README.fr.md) · **🇬🇧 EN**

[**Try the emulator**](https://nwasabi.org/emulator/?lang=en) · [**Documentation**](https://nwasabi.org/en/) · [Releases](https://github.com/Oignontom8283/nwasabi/releases) · [Contributing](.github/CONTRIBUTING.md)

---

</div>

Nwasabi is an **emulator** (web and desktop) for the external apps of NumWorks calculators.

It takes an app in the standard native `.nwa` format and runs it by **faithfully** emulating the calculator's hardware
architecture and operating system.

Just give the `.nwa` to the web page, along with its extra files if it needs any (see the
[file formats](https://nwasabi.org/en/reference/formats/)), and the app starts.

## Features

- [x] Any `.nwa`, as is
- [x] In the browser
- [x] On a computer, with no dependencies
- [x] Automatic reload when the app is rebuilt
- [x] Source-level debugging (C, C++, Rust…): breakpoints, variables, call stack
- [x] Debugging through **GDB**, including going back in time (`reverse-stepi`, `reverse-continue`)
- [x] CLI for automation and continuous integration: screenshots, recording and replay
- [x] Save and resume a paused emulation
- [x] JavaScript and Rust libraries to embed the emulator elsewhere, freely

## Under the hood

- Emulates an **ARM Cortex-M7** processor in Thumb-2, with the DSP extension and the **FPv5** floating-point unit,
  checked instruction by instruction against QEMU ([the processor](https://nwasabi.org/en/fonctionnement/processeur/),
  [floating point](https://nwasabi.org/en/fonctionnement/processeur/virgule-flottante),
  [verification](https://nwasabi.org/en/fonctionnement/verification/)).
- Follows the **official NumWorks ABI**: an app calls the same system functions (screen, keyboard, time, files…) as on
  the real calculator ([system calls](https://nwasabi.org/en/reference/appels-systeme),
  [the simulated kernel](https://nwasabi.org/en/fonctionnement/noyau/)).
- Emulates the **memory architecture** of each model, not just the system functions: apps that rely on "hacks" work
  normally ([models and memory](https://nwasabi.org/en/reference/modeles-memoire)).
- Links and places the `.nwa` (an **ELF** file) in memory like the official tool: the result is byte-for-byte identical
  to `arm-none-eabi-ld`'s, string merging aside ([linking](https://nwasabi.org/en/fonctionnement/edition-de-liens/)).
- Reads **DWARF** debug information, speaks the **GDB** Remote Serial Protocol and keeps an execution history to go back
  in time ([debugging](https://nwasabi.org/en/fonctionnement/debogage/)).
- Runs on a single **Rust** core, compiled natively and to **WebAssembly**: the same run gives exactly the same result
  everywhere ([hosts](https://nwasabi.org/en/fonctionnement/hotes/)).

What is not emulated is listed in [Compatibility and limits](https://nwasabi.org/en/reference/compatibilite).

```mermaid
flowchart LR
    nwa[".nwa"] --> core
    subgraph core ["Rust core"]
        cpu["Cortex-M7<br/>processor"]
        kernel["Simulated<br/>system"]
    end
    core --> wasm["WebAssembly<br/>@nwasabi/wasm"]
    wasm --> js["@nwasabi/js"]
    js --> web["Web emulator"]
    web --> server["nwasabi server<br/>(+ GDB)"]
    core --> cli["nwasabi-cli"]
```

## Install

### Prebuilt binaries

Each [release](https://github.com/Oignontom8283/nwasabi/releases) provides all the tools and resources for
**Windows** (x86_64, ARM64), **Linux** (x86_64, ARM64, statically linked) and **macOS** (x86_64, ARM64), or as
WebAssembly depending on the item.

Releases contain the following files:

| File | Contents |
| --- | --- |
| `nwasabi-<v>-<os>` | the server, with the web emulator built in |
| `nwasabi-cli-<v>-<os>` | the command-line tool |
| `nwasabi-<v>.wasm` | the core compiled to WebAssembly, on its own |
| `nwasabi-emulator-<v>.zip` | the web emulator, to host as is on any static file server |
| `nwasabi-docs-<v>.zip` | the full documentation site, with its emulator, to read offline |
| `nwasabi-js-<v>.tgz`, `nwasabi-wasm-<v>.tgz` | the npm packages as published |

Both sites (`emulator` and `docs`) must be served by a web server, even a local one: `python3 -m http.server` in the
unzipped folder is enough. Opened directly from the disk, they do not work.

> [!NOTE]
> The documentation in a release is the one **for that version**. The online site is updated as soon as a page is
> fixed, without waiting for the next release: at any given time, the two may differ.

#### Build provenance attestation

The binaries are not signed with a Windows or Apple certificate: the system may ask for confirmation on first launch.

Every file in a release does have a **build provenance attestation**, which proves it comes from this repository's
continuous integration, unmodified:

```sh
gh attestation verify nwasabi-<version>-linux-x86_64.tar.gz --repo Oignontom8283/nwasabi
```

### With Cargo

**Requirements:**

- Node.js and npm;
- network access;
- the `wasm32-unknown-unknown` Rust target.

> [!TIP]
> Install the Rust target with:
>
> ```sh
> rustup target add wasm32-unknown-unknown
> ```

**Install:**

```sh
cargo install nwasabi                  # the server, with the emulator
cargo install nwasabi --features cli   # the server and nwasabi-cli
```

This build also builds the web emulator: that is why Node.js and npm are needed.

### Web integration

```sh
npm install @nwasabi/js @nwasabi/wasm
```

**From JavaScript**, in a page:

```ts
import { Player } from "@nwasabi/js";
import { wasmUrl } from "@nwasabi/wasm";

const player = await Player.create(await fetch(wasmUrl));
player.attach(document.querySelector("canvas")!);
player.load(new Uint8Array(await file.arrayBuffer()), file.name);
```

## Usage

### Web emulator

Nothing to install: open [nwasabi.org/emulator](https://nwasabi.org/emulator/?lang=en) and give it your `.nwa`. An app
can also be opened directly from the page address:

```text
https://nwasabi.org/emulator/?nwa=https://example.org/game.nwa
```

### Local server

The server runs the emulator on your machine and reloads the page when the `.nwa` changes on disk: handy during
development.

```sh
nwasabi --nwa game.nwa --open
```

### Command line

`nwasabi-cli` runs an app without a browser, for scripts, tests and continuous integration:

```sh
nwasabi-cli run game.nwa --frames 300 --press right --screenshot screen.png --json
```

### GDB (debugging)

Nwasabi implements the GDB protocol to debug a running app, in C, C++ or Rust:

```sh
nwasabi --nwa game.nwa --gdb-headless 3333
gdb-multiarch game.elf -ex "target remote 127.0.0.1:3333"
```

`game.elf` is the linked app, produced by `nwasabi-cli link game.nwa --elf game.elf`. With `--gdb` instead of
`--gdb-headless`, GDB drives the emulation of the open page, once the page has accepted it.

## Documentation

The full documentation is on **[nwasabi.org](https://nwasabi.org/en/)**:

| To… | Page |
| --- | --- |
| choose how to use it and install it | [Getting started](https://nwasabi.org/en/guide/) |
| open an app in the browser | [The web emulator](https://nwasabi.org/en/guide/emulateur-web) |
| develop with automatic reload | [The server](https://nwasabi.org/en/guide/serveur) |
| write scripts and tests | [The command line](https://nwasabi.org/en/guide/cli) |
| debug C, C++ or Rust | [Source-level debugging](https://nwasabi.org/en/guide/deboguer-c-cpp-rust), [Debugging in the emulator](https://nwasabi.org/en/guide/deboguer-emulateur) |
| embed the emulator in a program | [The JavaScript library](https://nwasabi.org/en/reference/bibliotheque-js), [the session protocol](https://nwasabi.org/en/reference/protocole-session) |
| know Nwasabi's files | [File formats](https://nwasabi.org/en/reference/formats/) |
| know what is emulated, or not | [Compatibility and limits](https://nwasabi.org/en/reference/compatibilite) |
| understand the internals (processor, memory, system, linker) | [How it works](https://nwasabi.org/en/fonctionnement/) |

## Building from source

**Requirements:** Rust (2024 edition, version 1.88 or later) with the `wasm32-unknown-unknown` target, Node.js 22 and
[`just`](https://github.com/casey/just), which gathers all the project's commands.

```sh
just build-server                   # the server (with the emulator built in)
just build-cli                      # the command-line tool
just serve --nwa game.nwa           # runs the server on http://127.0.0.1:8080/
just emulator                       # the emulator on its own
just docs                           # the documentation site, locally
just ci                             # the checks to run before proposing a change
```

These are the most useful ones: every project command, with its explanation, is in the [`justfile`](justfile)
(`just --list` shows them).

## Contributing

Contributions are welcome: bug reports, ideas, fixes, documentation. The
[contributing guide](.github/CONTRIBUTING.md) explains how the project is organized, how to test it, and the rules for
code, commits and documentation. Discussions follow the [code of conduct](.github/CODE_OF_CONDUCT.md), and security
issues are reported as described in the [security policy](.github/SECURITY.md).

### AI in this project

Given its nature, the project uses AI for its development, under strict usage rules, described in the
[contributing guide](.github/CONTRIBUTING.md#ai-in-your-contributions).

## License

Nwasabi is licensed under the [GNU Affero General Public License version 3](LICENSE) (AGPL-3.0), with an additional
permission: the [linking exception](LINKING-EXCEPTION). As SPDX: `AGPL-3.0-only WITH AdditionRef-nwasabi-linking-exception`.

In short:

- You can **use Nwasabi as a library** and combine it with your own code, including by compiling everything into a single
  binary or WebAssembly module, as long as your code only uses its public interface. Your code can then be under any
  license.
- If you **modify the core itself** (including by adding code that extends or changes the emulation), your modifications
  stay open under the AGPL-3.0, including when the software is used over a network.
- Modified versions are asked to keep the additional permission, so that they remain usable by others under the same
  conditions.

In case of doubt, the texts of [`LICENSE`](LICENSE) and [`LINKING-EXCEPTION`](LINKING-EXCEPTION) prevail.

Some parts of the repository have a different license:

| Part | License |
| --- | --- |
| `@nwasabi/wasm`, the core compiled to WebAssembly | same as the core: AGPL-3.0 with the linking exception |
| `@nwasabi/js`, the JavaScript library (`packages/js/`) | MIT or Apache-2.0, at your option |
| the **Nwasabi Pixels** font (`tools/font/`, `src/kernel/font/`) | MIT or Apache-2.0, at your option |
| the GitHub icon (`assets/icons/github.svg`), from Octicons | MIT (see [`assets/README.md`](assets/README.md)) |

> [!NOTE]
> Nwasabi is a community-driven, independent project. It is not affiliated with, endorsed by, or sponsored by NumWorks
> or any of its partners. All product names and trademarks are the property of their respective owners and are used
> here for identification purposes only.
