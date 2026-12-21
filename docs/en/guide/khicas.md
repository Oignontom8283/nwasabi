---
title: "Running KhiCAS"
description: "Running the KhiCAS computer algebra system in Nwasabi with its launcher and its auxiliary flash data."
---

# Running KhiCAS

[KhiCAS](https://www-fourier.univ-grenoble-alpes.fr/~parisse/numworks/khicasnw.html) is Bernard Parisse's computer algebra
system (the Giac/Xcas engine) for NumWorks calculators. To our knowledge, it is the largest external app in existence: it
does not fit in a single `.nwa`, but in a launcher and [auxiliary flash data](../reference/flash-data.md). Nwasabi runs it
if given its pieces.

::: warning What Nwasabi does not provide
KhiCAS is a separate program, under its own license (GPL). Nwasabi ships none of its files: download them from its
author's page.
:::

## The files

| File | Role | Address in flash |
|---|---|---|
| `khicas.nwa` | the launcher | app area |
| `khi110ab.tar` or `khi120ab.tar` | the KhiCAS program (a tar archive: a 512-byte header, then the code) | `0x90400000` |
| `khi110a` or `khi120a` | KhiCAS's read-only data (a binary file, without extension) | `0x90260000` |

The `110` files are for the N0110 and N0115, the `120` ones for the N0120. Since the program takes slot B, the firmware
must be in slot A. For how it works in detail (entry point, heap, the launcher's system calls), see
[Auxiliary flash data](../reference/flash-data.md) and the author's manual.

## Running them

Gather both data files into an `.nfd`, which also asks for slot A:

```sh
nwasabi-cli flash pack -o khicas.nfd --active-slot a \
  0x90260000=khi110a \
  0x90400000=khi110ab.tar
```

Then, either:

```sh
# the server: the page opens with KhiCAS running
nwasabi --nwa khicas.nwa --flash khicas.nfd --model n0110

# the command line, without a browser
nwasabi-cli run khicas.nwa --model n0110 --flash khicas.nfd --screenshot screen.png
```

In the web emulator: `…/emulator/?nwa=…&flash=…&model=n0110` (reachable addresses, CORS), or drop `khicas.nwa` then
`khicas.nfd` onto the page after choosing the model.

## Going further

KhiCAS is an example of [auxiliary flash data](../reference/flash-data.md): that page explains the principle in general
(the flash map, the slots, what the app can do with the data) and gives the technical details not repeated here.
