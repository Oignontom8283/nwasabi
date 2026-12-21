---
title: "Auxiliary flash data"
description: "Place in external flash programs or data that the app expects at fixed addresses: where, how, limits and the .nfd file."
---

# Auxiliary flash data

An external app normally fits in its `.nwa` file. Some, too large or needing separately prepared data, read **auxiliary flash
data** instead: a program or files that were written into the calculator's flash, at **fixed addresses**, with a USB tool,
next to the app. The `.nwa` is then often just a launcher that goes to fetch this data.

Without it, the app finds nothing at the expected address and stops. Nwasabi reproduces it with an
[`.nfd`](./formats/nfd.md) file: a list of chunks of bytes, each with its address.

## What it looks like

On a real calculator, each chunk is flashed at its address:

```sh
dfu-util -i 0 -a 0 -s 0x90400000 -D program.tar
dfu-util -i 0 -a 0 -s 0x90260000 -D data.bin
```

With Nwasabi, you gather the same files and their addresses in an `.nfd`, then give it along with the app:

```sh
nwasabi-cli flash pack -o chunks.nfd 0x90400000=program.tar 0x90260000=data.bin
nwasabi-cli run launcher.nwa --flash chunks.nfd
```

Each file is a plain binary file: Nwasabi copies its bytes as they are. The `.nfd` format is described in
[`.nfd` files](./formats/nfd.md); it can also be loaded through the [server](../guide/server.md), the [web emulator](../guide/web-emulator.md) (`?flash=`)
and the [session protocol](./session-protocol.md).

## Example: KhiCAS

The [KhiCAS](../guide/khicas.md) launcher is installed like any app, in the apps area. It contains almost nothing: at startup, it reads
its read-only data at `0x90260000`, then the program at `0x90400000`, reads its
entry point and hands control to it. These two chunks are the auxiliary data.

<svg viewBox="0 0 800 430" role="img" aria-label="Flash map with KhiCAS: the launcher, in the apps area of slot A, reads the read-only data at 0x90260000 and the program at 0x90400000, in slot B." style="width:100%;max-width:800px;height:auto;display:block;margin:1.5rem auto;font-family:var(--vp-font-family-base);font-size:12px">
  <defs>
    <marker id="fleche" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">
      <path d="M0 0 L10 5 L0 10 z" fill="var(--vp-c-brand-1)"/>
    </marker>
  </defs>

  <!-- the slots: a brace to the left of the map, with its name -->
  <g fill="none" stroke-width="3" stroke-linecap="round" stroke-linejoin="round">
    <path d="M94 14 H84 V280 H94" stroke="var(--vp-c-indigo-1)"/>
    <path d="M94 284 H84 V414 H94" stroke="var(--vp-c-green-1)"/>
  </g>
  <g font-size="17" font-weight="700" text-anchor="start">
    <text x="6" y="153" fill="var(--vp-c-indigo-1)">Slot A</text>
    <text x="6" y="353" fill="var(--vp-c-green-1)">Slot B</text>
  </g>

  <!-- the addresses -->
  <g fill="var(--vp-c-text-2)" text-anchor="end">
    <text x="204" y="24">0x90000000</text>
    <text x="204" y="114">0x90170000</text>
    <text x="204" y="184">0x90260000</text>
    <text x="204" y="296">0x90400000</text>
    <text x="204" y="402">0x90795800</text>
    <text x="204" y="426">0x90800000</text>
  </g>

  <!-- the memory -->
  <g stroke="var(--vp-c-divider)" stroke-width="1.5">
    <rect x="216" y="14" width="200" height="86" fill="var(--vp-c-bg-soft)"/>
    <rect x="216" y="100" width="200" height="30" fill="var(--vp-c-brand-soft)" stroke="var(--vp-c-brand-1)"/>
    <rect x="216" y="130" width="200" height="40" fill="var(--vp-c-bg-soft)" stroke-dasharray="4 3"/>
    <rect x="216" y="170" width="200" height="62" fill="var(--vp-c-brand-soft)" stroke="var(--vp-c-brand-1)"/>
    <rect x="216" y="232" width="200" height="50" fill="var(--vp-c-bg-soft)" stroke-dasharray="4 3"/>
    <rect x="216" y="282" width="200" height="118" fill="var(--vp-c-brand-soft)" stroke="var(--vp-c-brand-1)"/>
    <rect x="216" y="400" width="200" height="14" fill="var(--vp-c-bg-soft)" stroke-dasharray="4 3"/>
  </g>
  <line x1="98" y1="282" x2="416" y2="282" stroke="var(--vp-c-text-2)" stroke-width="1.5"/>
  <g fill="var(--vp-c-text-1)" text-anchor="middle">
    <text x="316" y="52">Firmware (Epsilon)</text>
    <text x="316" y="70" fill="var(--vp-c-text-2)">slot A</text>
    <text x="316" y="119" font-weight="600">khicas.nwa launcher</text>
    <text x="316" y="154" fill="var(--vp-c-text-2)">apps area (free)</text>
    <text x="316" y="198" font-weight="600">Read-only data</text>
    <text x="316" y="215" fill="var(--vp-c-text-2)">khi110a</text>
    <text x="316" y="261" fill="var(--vp-c-text-2)">free</text>
    <text x="316" y="340" font-weight="600">KhiCAS program</text>
    <text x="316" y="357" fill="var(--vp-c-text-2)">khi110ab.tar</text>
    <text x="316" y="378" fill="var(--vp-c-text-2)">3.58 MiB</text>
  </g>

  <!-- what the launcher does -->
  <g fill="none" stroke="var(--vp-c-brand-1)" stroke-width="2">
    <path d="M418 108 C 476 108, 476 201, 420 201" marker-end="url(#fleche)"/>
    <path d="M418 118 C 520 118, 520 348, 420 348" marker-end="url(#fleche)"/>
  </g>
  <g fill="var(--vp-c-text-1)">
    <text x="506" y="196">reads the data</text>
    <text x="540" y="338">reads the entry point (0x90400200)</text>
    <text x="540" y="355">then hands control to it</text>
  </g>
  <text x="216" y="10" fill="var(--vp-c-text-2)" font-size="11">Not to scale</text>
</svg>

The launcher takes up a 64 KiB sector, like any app. The firmware is in slot A, which leaves slot B for the program.

## Where to place the data

The 8 MiB external flash is split into two **slots** of 4 MiB. The firmware, then the installed apps, occupy the
**active slot**; auxiliary data goes elsewhere, often in the other slot. A chunk cannot overlap the firmware or an
installed app: it is refused, with the offending address.

If the data must be in the slot the device runs by default, the `.nfd` can ask for the other one: this is the
`active_slot` field (`--active-slot a` with `flash pack`). The addresses of the slots and of the apps areas, by model, are in
[Models and memory](./models-and-memory.md#the-two-flash-slots).

## What the app can do

The data is flash like any other: readable, and **executable** at its address (a whole program can be there). An
app can also erase and reprogram flash that belongs neither to the firmware nor to the installed apps, for example
to keep scripts or a session: see the sector erase and write [system calls](./system-calls.md#epsilon-kernel-calls-used-by-khicas).
These writes are part of the device state, which an [`.nds`](./formats/nds.md) file records, but not of the `.nfd`.

## With data that changes

The server reads the `.nfd` again when it changes on disk and offers to reload. The app is restarted with the new
data, as for a new `.nwa`.
