---
title: "The EADK runtime"
description: "The object that Nwasabi builds in place of the official runtime: svc stubs, _start, C library support functions, the drawString trampoline and external data."
---

# The EADK runtime

::: tip In short
The runtime is the **starter kit** of every app: the `eadk_*` functions (which boil down to one `svc`) and `_start`, which prepares memory and then calls `main`.
:::


On the calculator, an app calls for example `eadk_display_push_rect`; this function does not exist in the `.nwa`: it comes from an object given to the linker, made of a few instructions (`svc #N` then return).
`link::runtime::build_runtime(extended)` **builds** this object as bytes (with `ObjectWriter`), instruction by instruction, checked with the GNU assembler for ARM.

## The EADK functions

Each EADK function is `svc #N ; bx lr` (`0xDF00 | N` then `0x4770`): the results are already in `r0`, `r1` or `s0` when the kernel gives control back. `EADK_SVC` gives the table (name → number, those of Epsilon's
kernel); `EADK_EXTENDED_SVC` adds `eadk_battery_is_charging` (3), `eadk_battery_level` (4), `eadk_battery_voltage` (5) and `eadk_usb_is_plugged` (52) if `extended_runtime` is true.

## In two pictures

An EADK call is only a **springboard** to the kernel:

```mermaid
sequenceDiagram
  participant A as App (C, C++, Rust)
  participant R as EADK runtime (stub)
  participant K as Simulated kernel
  A->>R: bl eadk_display_push_rect
  R->>K: svc #19
  K->>K: copies the pixels to the screen
  K-->>R: (result in r0 if needed)
  R-->>A: bx lr
```

And `_start` prepares memory before calling `main`:

```mermaid
flowchart TD
  A(["_start"]) --> B["push r4, lr"]
  B --> C{"r0 (RAM of .data) < r2 (end)?"}
  C -- yes --> D["copy one byte from flash to RAM"] --> C
  C -- no --> E{"r0 (start of .bss) < r2 (end)?"}
  E -- yes --> F["write one byte of zero"] --> E
  E -- no --> G["r0 = 0, r1 = 0<br/>(argc, argv)"]
  G --> H["bl main"]
  H --> I["pop {r4, pc}<br/>→ jumps to lr = end stub (svc #0x89)"]
```

## `_start`

```text
 0: push {r4, lr}
 2: ldr r0, =_data_section_start_ram          ; pool words at 0x30…0x40
 4: ldr r1, =_data_section_start_flash
 6: ldr r2, =_data_section_end_ram
 8: cmp r0, r2 ; bcs 0x16                     ; byte-by-byte copy loop
 c: ldrb r3, [r1], #1 ; strb r3, [r0], #1 ; b 0x8
16: ldr r0, =_bss_section_start_ram
18: ldr r2, =_bss_section_end_ram
1a: movs r3, #0
1c: cmp r0, r2 ; bcs 0x26                     ; zeroing loop
20: strb r3, [r0], #1 ; b 0x1c
26: movs r0, #0 ; movs r1, #0
2a: bl main                                   ; R_ARM_THM_CALL
2e: pop {r4, pc}
```

`_start` calls `main(0, NULL)`. On return, the `pop {r4, pc}` jumps to `lr`, which at launch holds the address of the **`svc #0x89 ; b .`** stub of the built userland (`EXIT_STUB_OFFSET`): the kernel sees the end of the app there, with the code returned by `main`.

## C library support

`_sbrk` (`svc #0x81`) and `_write` (`svc #0x82`) are private Nwasabi calls; `_read`, `_lseek`, `_fstat` return 0, `_isatty` returns 1, `_open` and `_close` return −1: enough to link `newlib` without an operating system.

## `eadk_display_draw_string`

The EADK calls the **userland**'s text drawing function. The official runtime reads it in the userland function table (the "trampoline", at `UserlandHeader + 0x38`):

```text
0: ldr.w ip, [pc, #8]    ; ip = _userland_trampoline_address (word at 0xc, ABS32 relocation)
4: ldr.w ip, [ip]        ; ip = userland function
8: bx ip
a: nop
```

The address that `ip` reads is that of the `svc #0x80 ; bx lr` stub that `device::fabric` places at `UserlandHeader + 0x40`. An app compiled for a given firmware therefore **links against the address of that firmware's table**: this is why `LayoutParams` depends on it.

## External data

`build_external_data(bytes)` builds the object of an app that uses `eadk_external_data` (KhiCAS): a `.rodata.eadk_external_data` section and two symbols (`_eadk_external_data_start`, and `_eadk_external_data_size`, absolute).
The runtime also defines two variables `eadk_external_data` and `eadk_external_data_size` (in `.data`, initialized by relocation) so that the app reads them as C variables. These bytes are **linked into the app**,
unlike the [auxiliary flash data](../../reference/flash-data.md), which are placed at addresses of the flash kept apart.

## In the code

| Where | What |
|---|---|
| [`build_runtime`](code:src/link/runtime.rs#build_runtime) | the runtime object |
| [`EADK_SVC`](code:src/link/runtime.rs#EADK_SVC), [`EADK_EXTENDED_SVC`](code:src/link/runtime.rs#EADK_EXTENDED_SVC) | the functions provided |
| [`START_CODE`](code:src/link/runtime.rs#START_CODE), [`START_POOL`](code:src/link/runtime.rs#START_POOL) | `_start` as bytes, with its constant pool |
| [`DRAW_STRING_CODE`](code:src/link/runtime.rs#DRAW_STRING_CODE) | the `drawString` springboard |
| [`build_external_data`](code:src/link/runtime.rs#build_external_data) | the external data object |
| [`SVC_DRAW_STRING`](code:src/link/runtime.rs#SVC_DRAW_STRING), [`SVC_SBRK`](code:src/link/runtime.rs#SVC_SBRK), [`SVC_WRITE`](code:src/link/runtime.rs#SVC_WRITE), [`SVC_EXIT`](code:src/link/runtime.rs#SVC_EXIT) | the private calls |
| [`EXIT_STUB_OFFSET`](code:src/device/fabric.rs#EXIT_STUB_OFFSET) | where the end stub is |
| [`ObjectWriter`](code:src/elf/writer.rs#ObjectWriter) | the object writer |

## Why hand-written bytes

The runtime must be **exactly** what the app expects, without depending on an assembler at run time (the browser has none). The half-words are therefore written in the code, with their disassembly in a comment, and were **checked once** with the GNU assembler. The constant words are **relocations** (`R_ARM_ABS32`) filled by the linker, as in the original.

## To modify

- **Add an EADK function**: one line in [`EADK_SVC`](code:src/link/runtime.rs#EADK_SVC) (the function is then `svc #N ; bx lr`), plus the kernel.
- **Change `_start`**: modify [`START_CODE`](code:src/link/runtime.rs#START_CODE), **recount** [`START_BL_OFFSET`](code:src/link/runtime.rs#START_BL_OFFSET) and the pool, then check with `arm-none-eabi-as` (the comment in the code gives the disassembly); the whole corpus changes addresses, so `link_images.tsv` too.
